//! The browser side of the web host (wasm32-unknown-emscripten only).
//!
//! The page (`static/app.js`) queues input as text lines and exposes a few
//! functions on `window.stavro`. A requestAnimationFrame loop drains the
//! queue in order, runs the fade while it is animating and draws the chart
//! when a `Reply` asked for it. When nothing is pending the loop pauses; the
//! page resumes it on the next input. The page is reached through the
//! safe `emscripten-functions` wrappers.
//!
//! The only unsafe calls are the three of `GlSurface::new_current`, which needs
//! its own context current whenever the surface or its images are used or
//! dropped. Each area has its own context. The loop calls `stavro.use(id)`,
//! which makes the area's context current, before it opens, runs, warms up or
//! closes that area, and the area keeps its surface and its images to itself.
//! After a lost context `abandon` comes first. Nothing else calls GL while an
//! area is drawn.
//!
//! Two renderers draw the same view through the same `SkiaPainter`:
//!
//! - **WebGL 2** (preferred): the page creates a WebGL 2 context on the
//!   canvas and makes it current; a `GlSurface` (Skia Ganesh) draws into its
//!   default framebuffer, sized to the canvas backing store, and the browser
//!   presents it when the frame callback returns. No pixels come back.
//! - **CPU** (fallback, and `?renderer=cpu`): the area's own raster frame
//!   (`render_rgba`), of which the page copies the pixels that were
//!   repainted to a 2D canvas with `putImageData`.
//!
//! M5: before each draw the board's page caches are refreshed (usually a
//! no-op, and only while the board is in view). Under WebGL 2 they are
//! render targets on the same context (`GlSurface::offscreen`), drawn back
//! as textures with no readback; on the CPU path they are raster surfaces
//! from an `OffscreenPool`.

use std::collections::BTreeMap;
use std::time::Instant;

use crate::sdk_check::SdkCheck;
use emscripten_functions::emscripten::{
    get_now, pause_main_loop, run_script, run_script_string, set_main_loop,
};
use stavro_application::View;
use stavro_graphics::{Damage, WorkMeter};
use stavro_graphics_chart::area::ChartArea;
use stavro_graphics_chart::chart::FixtureChart;
use stavro_graphics_chart::perf_check::{
    self, work_json, Loss, Memory, PerfHost, PerfRun, Progress, Target,
};
use stavro_graphics_skia::{
    fonts::bundled, FontBook, GlSurface, OffscreenPool, OffscreenStats, PaintError, PixelRect,
    Pixels, RasterSurface,
};
use stavro_graphics_web::host::{access_json, catalog_json, pixel_size, Host, BACKGROUND};
use stavro_graphics_web::warm::{first_shapes, Cards, REST, SLICES};

/// Canvas colour outside the page (the native apps use the same).
/// Skia's GPU resource cache cap on the web (its default is about 256 MB).
/// Page images are CPU rasters uploaded as textures; without a cap Skia
/// keeps every uploaded page past the document's own 64 MiB page cache.
const GPU_CACHE_LIMIT: usize = 96 << 20;
/// The page asks for `stencil: true`, which WebGL 2 gives as 8 bits.
const STENCIL_BITS: usize = 8;

fn fail(message: &str) {
    let quoted = serde_json::to_string(message).unwrap_or_else(|_| "\"?\"".into());
    run_script(format!("stavro.fail({quoted})"));
}

/// The counters of the frame just drawn, for the page, which start again.
fn work_script((frame, caches): &(WorkMeter, WorkMeter)) -> String {
    let [frame, caches] = [frame, caches].map(|m| work_json(&m.take()));
    serde_json::json!({ "frame": frame, "caches": caches }).to_string()
}

fn check(errors: Vec<PaintError>) -> Result<(), String> {
    if errors.is_empty() {
        return Ok(());
    }
    let text: Vec<String> = errors.iter().map(|e| e.to_string()).collect();
    Err(text.join("; "))
}

enum Renderer {
    /// WebGL 2 through Skia Ganesh.
    Gl(GlSurface),
    /// CPU raster copied with putImageData.
    Cpu(Cpu),
}

/// The CPU renderer. The page's frames come from its area, which keeps the
/// pixels and says what each frame repainted; the M10 suite draws its own
/// chart whole into `suite`.
#[derive(Default)]
struct Cpu {
    /// The number of the page frame the canvas shows, 0 for none.
    shown: u64,
    suite: Option<RasterSurface>,
    /// The suite's offscreen surfaces.
    pool: OffscreenPool,
}

impl Renderer {
    fn offscreen_stats(&self) -> OffscreenStats {
        match self {
            Renderer::Gl(s) => s.offscreen_stats(),
            Renderer::Cpu(cpu) => cpu.pool.stats(),
        }
    }
}

/// Bring the chart's caches up to date on WebGL 2. The M10 document's page
/// images are rasterised on the CPU (`pages`) and composited by the GPU:
/// each page is uploaded once per render and then drawn, scaled and curled
/// as a texture. Rasterising a text- and path-heavy page through Ganesh
/// took over a second per page on SwiftShader (path masks are drawn on the
/// CPU and uploaded one by one), where the CPU raster takes tens of ms.
/// Everything else (the M5 board, M6 desk, M7 book) keeps GPU offscreens.
/// What `refresh_gl` needs of the thing that owns the chart: the M10 suite
/// refreshes a [FixtureChart] directly, the page's own area through
/// [ChartArea::refresh_caches].
trait Caches {
    fn chart(&self) -> &FixtureChart;
    fn refresh(&mut self, offscreen: &mut dyn stavro_graphics::Offscreen) -> Result<(), String>;
}

struct Direct<'a>(&'a mut FixtureChart, f64);

impl Caches for Direct<'_> {
    fn chart(&self) -> &FixtureChart {
        self.0
    }
    fn refresh(&mut self, o: &mut dyn stavro_graphics::Offscreen) -> Result<(), String> {
        self.0
            .refresh_caches(o, self.1)
            .map(|_| ())
            .map_err(|e| format!("offscreen: {e}"))
    }
}

impl Caches for ChartArea {
    fn chart(&self) -> &FixtureChart {
        ChartArea::chart(self)
    }
    fn refresh(&mut self, o: &mut dyn stavro_graphics::Offscreen) -> Result<(), String> {
        self.refresh_caches(o)
    }
}

fn refresh_gl(
    chart: &mut dyn Caches,
    surface: &mut GlSurface,
    pages: &mut OffscreenPool,
    book: &FontBook,
    warmed: &mut bool,
) -> Result<(), String> {
    if chart.chart().document().is_some() {
        let rendered = pages.stats().renders;
        chart.refresh(&mut pages.raster(book))?;
        if pages.stats().renders != rendered {
            // New page images: the scratch of the frames before them was
            // sized for other content.
            surface.release_scratch();
        }
    } else {
        chart.refresh(&mut surface.offscreen(book))?;
    }
    if let Some(doc) = chart.chart().document().filter(|_| !*warmed) {
        // Compile the document's shader programs now, once per context,
        // not in the first frame of a pinch or a drag (DocView::warm_up).
        // The caller clears and draws the real frame over this.
        doc.warm_up(&mut surface.painter(book));
        check(surface.take_errors())?;
        if !surface.finish() {
            return Err("Skia could not finish the warm-up on WebGL".into());
        }
        *warmed = true;
    }
    Ok(())
}

/// Both pools' counters, summed.
fn add_stats(a: OffscreenStats, b: OffscreenStats) -> OffscreenStats {
    OffscreenStats {
        renders: a.renders + b.renders,
        surfaces_created: a.surfaces_created + b.surfaces_created,
        surfaces_reused: a.surfaces_reused + b.surfaces_reused,
        live_surfaces: a.live_surfaces + b.live_surfaces,
    }
}

/// One drawing area's engine and surface (M11 lets a page hold several).
struct Instance {
    host: Host,
    renderer: Renderer,
    /// CPU page images of the M10 document under WebGL 2 ([refresh_gl]).
    pages: OffscreenPool,
    /// The document's shader programs are compiled on this GL context.
    warmed: bool,
    /// Slices of [Cards] whose programs are compiled on this context.
    cards_warmed: usize,
    dirty: bool,
    /// What a page frame cost, and what the area's cached images did in it.
    work: (WorkMeter, WorkMeter),
    /// The page asked for this frame's pixels (parity test only).
    capture: bool,
    /// Repaint only the damage under WebGL too. Off: a whole frame of what is
    /// retained costs less (`GlSurface::paint`). The browser tests turn it on
    /// to check it.
    partial_gl: bool,
    /// The page turned the damage off (browser test only).
    ignore_damage: bool,
    /// The SDK's fixtures, waiting for a new context (browser test only).
    sdk_check: Option<SdkCheck>,
    /// Last ink state sent to the page's toolbar.
    ink_state: String,
    /// Last accessibility tree sent to the page's ARIA mirror.
    access: String,
    /// The M10 suite, while it waits for the WebGL context to come back.
    perf: Option<Perf>,
    /// The browser took the WebGL context away: nothing is drawn until it
    /// gives it back ([Instance::gl_restored]).
    gl_lost: bool,
}

/// The M10 suite between ticks and the size it has set the canvas to.
struct Perf {
    run: PerfRun,
    size: (f64, f64),
    /// Per WebGL frame (ms): cache refresh, render, Skia's flush and sync,
    /// the one-pixel wait. Diagnostic, reported as `host_phases`.
    phases: Vec<[f64; 4]>,
}

/// The M10 suite's host on this page: the page's own renderer (WebGL 2 or
/// CPU) drawing the suite's chart into the canvas. The canvas backing
/// store follows the suite's sizes; its CSS box stays where the page put it.
struct WebPerfHost<'a> {
    renderer: &'a mut Renderer,
    pages: &'a mut OffscreenPool,
    warmed: &'a mut bool,
    book: &'a FontBook,
    dpr: f64,
    size: &'a mut (f64, f64),
    phases: &'a mut Vec<[f64; 4]>,
}

/// Median and p95 of each frame phase (ms), for the report.
fn phase_summary(phases: &[[f64; 4]]) -> serde_json::Value {
    let names = ["refresh", "render", "flush_sync", "pixel_wait"];
    let mut out = serde_json::Map::new();
    out.insert("frames".into(), phases.len().into());
    for (k, name) in names.iter().enumerate() {
        let mut v: Vec<f64> = phases.iter().map(|p| p[k]).collect();
        v.sort_by(f64::total_cmp);
        let at = |q: f64| {
            v.get(((v.len() as f64 - 1.) * q).round() as usize)
                .map_or(0., |x| (x * 100.).round() / 100.)
        };
        out.insert(
            (*name).into(),
            serde_json::json!({"median": at(0.5), "p95": at(0.95), "sum": (v.iter().sum::<f64>()).round()}),
        );
    }
    out.into()
}

impl WebPerfHost<'_> {
    fn px(&self) -> (u32, u32) {
        (
            ((self.size.0 * self.dpr).round() as u32).max(1),
            ((self.size.1 * self.dpr).round() as u32).max(1),
        )
    }

    fn draw(&mut self, chart: &mut FixtureChart) -> Result<(), String> {
        let (w, h) = self.px();
        let dpr = self.dpr;
        match &mut *self.renderer {
            Renderer::Gl(surface) => {
                if (w, h) != (surface.width(), surface.height()) {
                    run_script(format!("stavro.sizeCanvas({w}, {h})"));
                }
                surface.resize(w, h, dpr).map_err(|e| e.to_string())?;
                let t0 = std::time::Instant::now();
                refresh_gl(
                    &mut Direct(chart, dpr),
                    surface,
                    self.pages,
                    self.book,
                    self.warmed,
                )?;
                let t1 = std::time::Instant::now();
                surface.clear(BACKGROUND);
                chart.render(&mut surface.painter(self.book));
                check(surface.take_errors())?;
                let t2 = std::time::Instant::now();
                // Flush and wait for the GPU, so its work is in the frame.
                if !surface.finish() {
                    return Err("Skia could not finish the frame on WebGL".into());
                }
                let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
                let [sync, wait] = surface.last_finish();
                self.phases
                    .push([ms(t1 - t0), ms(t2 - t1), ms(sync), ms(wait)]);
            }
            Renderer::Cpu(cpu) => {
                let Cpu { shown, suite, pool } = cpu;
                *shown = 0; // the canvas shows the suite's frame now
                chart
                    .refresh_caches(&mut pool.raster(self.book), dpr)
                    .map_err(|e| format!("offscreen: {e}"))?;
                if !matches!(suite, Some(s) if s.width() == w && s.height() == h) {
                    *suite = None;
                    *suite = Some(
                        RasterSurface::new(w, h, dpr)
                            .ok_or_else(|| format!("cannot allocate a {w} x {h} surface"))?,
                    );
                }
                let surface = suite.as_mut().ok_or("no surface")?;
                surface.clear(BACKGROUND);
                chart.render(&mut surface.painter(self.book));
                check(surface.take_errors())?;
                let pixels = surface.pixels();
                let address = pixels.data.as_ptr() as usize;
                run_script(format!(
                    "stavro.perfBlit(HEAPU8, {address}, {}, {})",
                    pixels.width, pixels.height
                ));
            }
        }
        Ok(())
    }
}

impl PerfHost for WebPerfHost<'_> {
    fn target(&self) -> Option<Target> {
        Some(match self.renderer {
            Renderer::Gl(_) => Target::WebGl,
            Renderer::Cpu(..) => Target::WebCpu,
        })
    }
    fn description(&self) -> String {
        match self.renderer {
            Renderer::Gl(_) => "web (wasm32-emscripten), Skia Ganesh on WebGL 2".into(),
            Renderer::Cpu(..) => "web (wasm32-emscripten), Skia CPU raster, putImageData".into(),
        }
    }
    fn device_scale(&self) -> f64 {
        self.dpr
    }
    fn resize(&mut self, w: f64, h: f64) -> Result<(), String> {
        *self.size = (w, h);
        Ok(())
    }
    fn present(&mut self, chart: &mut FixtureChart) -> Result<(), String> {
        self.draw(chart)
    }
    fn capture(&mut self, chart: &mut FixtureChart) -> Result<Pixels, String> {
        self.draw(chart)?;
        match &mut *self.renderer {
            Renderer::Gl(surface) => surface
                .pixels()
                .ok_or_else(|| "cannot read the WebGL framebuffer back".into()),
            Renderer::Cpu(cpu) => Ok(cpu.suite.as_mut().ok_or("no surface")?.pixels()),
        }
    }
    fn lose(&mut self) -> Result<Loss, String> {
        match &mut *self.renderer {
            Renderer::Gl(_) => {
                // WEBGL_lose_context: the page restores the context and
                // queues `perf-resume` when the browser says it is back.
                match run_script_string("stavro.loseContext()").as_deref() {
                    Some("ok") => Ok(Loss::Pending),
                    other => Err(format!("cannot lose the WebGL context: {other:?}")),
                }
            }
            Renderer::Cpu(cpu) => {
                *cpu = Cpu::default();
                Ok(Loss::Recovered)
            }
        }
    }
    fn recover(&mut self) -> Result<(), String> {
        let (w, h) = self.px();
        if let Renderer::Gl(surface) = &mut *self.renderer {
            // Every GPU object of the old context is gone: drop them without
            // GL calls and build Skia's context again on the restored one.
            surface.abandon();
            run_script(format!("stavro.sizeCanvas({w}, {h})"));
            // SAFETY: the area's restored context is current, and the old
            // surface is abandoned. The rest is at the top of this file.
            #[allow(unsafe_code)]
            let made = unsafe { GlSurface::new_current(w, h, STENCIL_BITS, self.dpr) };
            *surface = made.map_err(|e| format!("WebGL after the restore: {e}"))?;
            surface.set_resource_cache_limit(GPU_CACHE_LIMIT);
            *self.warmed = false;
        }
        Ok(())
    }
    fn memory(&mut self) -> Memory {
        let heap = run_script_string("String(HEAPU8.buffer.byteLength)")
            .and_then(|s| s.parse::<f64>().ok())
            .map(|b| b / 1_048_576.);
        let (gpu_bytes, gpu_count) = match self.renderer {
            Renderer::Gl(s) => (Some(s.gpu_resource_bytes()), Some(s.gpu_resource_count())),
            Renderer::Cpu(..) => (None, None),
        };
        Memory {
            process_mb: heap,
            gpu_bytes,
            gpu_count,
        }
    }
    fn offscreen_stats(&self) -> OffscreenStats {
        add_stats(self.renderer.offscreen_stats(), self.pages.stats())
    }
    fn phases(&self) -> serde_json::Value {
        if self.phases.is_empty() {
            serde_json::Value::Null
        } else {
            phase_summary(&self.phases[..])
        }
    }
    fn machine(&self) -> serde_json::Value {
        run_script_string("stavro.machine()")
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(serde_json::Value::Null)
    }
}

impl Instance {
    /// The surface's pool and the area's own (the CPU renderer's), summed.
    fn offscreen_stats(&self) -> OffscreenStats {
        add_stats(
            self.renderer.offscreen_stats(),
            self.host.area.offscreen_stats(),
        )
    }

    /// Apply this area's input lines and draw if needed; true while it
    /// still animates (the loop keeps running).
    fn tick(&mut self, lines: &str) -> bool {
        for line in lines.lines().filter(|l| !l.is_empty()) {
            if line == "ink-summary" {
                // Test hook: the committed ink, as every target compares it.
                let v = stavro_graphics_chart::replay::ink_summary(self.host.chart());
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "access-summary" {
                // Test hook (M11): the accessibility tree, as the page gets it.
                run_script(format!("stavro.summary({})", access_json(&self.host.area)));
                continue;
            }
            if line == "capture" {
                // Test hook: redraw and hand the pixels to the page.
                self.capture = true;
                self.dirty = true;
                continue;
            }
            if line == "damage-off" || line == "damage-on" {
                // Test hook: while off, WebGL frames repaint nothing and show
                // the frame the surface kept, right or stale.
                self.ignore_damage = line == "damage-off";
                continue;
            }
            if line == "partial-on" || line == "partial-off" {
                self.partial_gl = line == "partial-on";
                continue;
            }
            if line == "sdk-check" || line == "sdk-check-lost" {
                self.sdk_check(line == "sdk-check");
                continue;
            }
            if line == "gl-lost" {
                self.gl_lost();
                continue;
            }
            if line == "gl-restored" {
                if let Err(e) = self.gl_restored() {
                    // Reloading on the CPU renderer would lose the ink:
                    // say so and let the person choose.
                    fail(&format!(
                        "WebGL did not come back ({e}); open the page with ?renderer=cpu"
                    ));
                }
                continue;
            }
            if line == "motion-summary" {
                // Test hook (M2): the motion tile, its home and the view
                // transform, so a test can find the tile in client pixels.
                let chart = self.host.chart();
                let m = chart.motion();
                let t = chart.transform();
                let v = serde_json::json!({
                    "motion": stavro_graphics_chart::replay::motion_summary(m),
                    "home": [m.home().0, m.home().1],
                    "size": stavro_graphics_chart::motion::SIZE,
                    "transform": [t.offset.0, t.offset.1, t.scale],
                    "animating": chart.animating(),
                });
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "viewport-summary" {
                // Test hook (M3): the displayed and target transforms, the
                // selection and the navigation counters. The displayed
                // transform is reported unrounded (the fixture summary rounds
                // it), so the browser checks can test exactness.
                let chart = self.host.chart();
                let mut v = stavro_graphics_chart::replay::viewport_summary(chart);
                let t = chart.viewport().transform();
                v["scale"] = serde_json::json!(t.scale);
                v["offset"] = serde_json::json!([t.offset.0, t.offset.1]);
                v["animating"] = serde_json::json!(chart.animating());
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "paths-check" {
                // Test hook (M4): the shared vector path suite (joins, holes,
                // nested restore, scaling, M0 glyphs, reference capture),
                // run inside this wasm build with its CPU raster.
                let v = match stavro_graphics_chart::paths_check::run(&self.host.book) {
                    Ok(v) => v,
                    Err(e) => serde_json::json!({ "pass": false, "error": e }),
                };
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "images-check" {
                // Test hook (M5): the shared image and offscreen suite
                // (cached vs direct, moving, edit, zoom, layers, reference),
                // run inside this wasm build with its CPU raster.
                let v = match stavro_graphics_chart::images_check::run(&self.host.book) {
                    Ok(v) => v,
                    Err(e) => serde_json::json!({ "pass": false, "error": e }),
                };
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "images-summary" {
                // Test hook (M5): the board's drawing counters and this
                // renderer's offscreen counters, so a browser test can show
                // that moving the cached page repeats no layout or painting
                // and (WebGL) reads nothing back.
                let chart = self.host.chart();
                let board = chart.board().map(|b| {
                    let c = b.counters();
                    serde_json::json!({
                        "layouts": c.layouts,
                        "page_renders": c.page_renders,
                        "annotation_renders": c.annotation_renders,
                        "cached_draws": c.cached_draws,
                        "direct_draws": c.direct_draws,
                        "page_refreshes": c.page_refreshes,
                        "annotation_refreshes": c.annotation_refreshes,
                        "cache_scale": b.cache_scale(),
                        "cached": b.caches().0.is_some() && b.caches().1.is_some(),
                        "slide": b.slide(),
                        "page_rect": [b.page_rect().0, b.page_rect().1, b.page_rect().2, b.page_rect().3],
                    })
                });
                let o = self.offscreen_stats();
                let (readbacks, gpu_resources) = match &self.renderer {
                    Renderer::Gl(s) => (s.readbacks(), s.gpu_resource_count()),
                    Renderer::Cpu(..) => (0, 0),
                };
                let t = chart.viewport().transform();
                let v = serde_json::json!({
                    "renderer": if matches!(self.renderer, Renderer::Gl(_)) { "gl" } else { "cpu" },
                    "board": board,
                    "board_shown": chart.board_shown(),
                    "offscreen": {
                        "renders": o.renders,
                        "surfaces_created": o.surfaces_created,
                        "surfaces_reused": o.surfaces_reused,
                        "live_surfaces": o.live_surfaces,
                    },
                    "readbacks": readbacks,
                    "gpu_resources": gpu_resources,
                    "transform": [t.offset.0, t.offset.1, t.scale],
                    "animating": chart.animating(),
                });
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "nested-check" {
                // Test hook (M6): the shared nested-view suite (parent move,
                // clips, routing, capture, cache reuse, agreement, idle,
                // reference), run inside this wasm build with its CPU raster.
                let v = match stavro_graphics_chart::nested_check::run(&self.host.book) {
                    Ok(v) => v,
                    Err(e) => serde_json::json!({ "pass": false, "error": e }),
                };
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "nested-summary" {
                // Test hook (M6): the desk's counters, focus and captures,
                // where its children are on the canvas (CSS px) for real
                // browser input, and this renderer's offscreen counters.
                use stavro_graphics_chart::desk::Kid;
                let chart = self.host.chart();
                let desk = chart.desk().map(|d| {
                    let c = d.counters();
                    let at = |k: Kid, x: f64, y: f64| {
                        let p = chart.desk_to_view().apply(
                            d.placement_in_card(k)
                                .to_parent
                                .apply(stavro_graphics::Point(x, y)),
                        );
                        [p.0, p.1]
                    };
                    let pane = d.kids.chart.viewport().target();
                    serde_json::json!({
                        "renders": c.renders,
                        "refreshes": c.refreshes,
                        "versions": c.versions,
                        "cached_draws": c.cached_draws,
                        "direct_draws": c.direct_draws,
                        "layouts": c.layouts,
                        "focus": d.focus().map(Kid::name),
                        "captures": d.captures().iter().map(|(_, k)| k.name()).collect::<Vec<_>>(),
                        "slide": d.slide(),
                        "pad_strokes": d.kids.pad.strokes().len(),
                        "pad_open": d.kids.pad.open().is_some(),
                        "pad_cancelled": d.kids.pad.cancelled(),
                        "pane": [pane.offset.0, pane.offset.1, pane.scale],
                        "note_at": [d.note_at().0, d.note_at().1],
                        "note_taps": d.kids.note.taps(),
                        "points": {
                            "chart": at(Kid::Chart, 150., 150.),
                            "pad": at(Kid::Pad, 40., 60.),
                            "pad_edge": at(Kid::Pad, 20., 150.),
                            "preview": at(Kid::Preview, 120., 129.),
                            "note": at(Kid::Note, 70., 36.),
                        },
                        "unit": chart.desk_placement().1 * chart.viewport().transform().scale,
                    })
                });
                let o = self.offscreen_stats();
                let readbacks = match &self.renderer {
                    Renderer::Gl(s) => s.readbacks(),
                    Renderer::Cpu(..) => 0,
                };
                let t = chart.viewport().transform();
                let v = serde_json::json!({
                    "renderer": if matches!(self.renderer, Renderer::Gl(_)) { "gl" } else { "cpu" },
                    "desk": desk,
                    "desk_shown": chart.desk_shown(),
                    "offscreen": {
                        "renders": o.renders,
                        "surfaces_created": o.surfaces_created,
                        "surfaces_reused": o.surfaces_reused,
                        "live_surfaces": o.live_surfaces,
                    },
                    "readbacks": readbacks,
                    "transform": [t.offset.0, t.offset.1, t.scale],
                    "animating": chart.animating(),
                });
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "perf-check" || line == "perf-resume" {
                // Test hook (M10): the shared performance suite on this
                // page's renderer. Under WebGL 2 each run loses the context
                // (WEBGL_lose_context) and the suite resumes when the page
                // reports it restored.
                self.perf_step(line == "perf-check");
                continue;
            }
            if line == "integration-check" {
                // Test hook (M11): the shared integration check (the area's
                // lifecycle loop, commands, focus routing, accessibility,
                // display change), run inside this wasm build with its CPU
                // raster. Memory is the wasm heap.
                let mut heap = || {
                    run_script_string("String(HEAPU8.buffer.byteLength)")
                        .and_then(|s| s.parse::<u64>().ok())
                };
                let v = stavro_graphics_chart::integration_check::run(&self.host.book, &mut heap);
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "curl-check" {
                // Test hook (M7): the shared page curl suite (follow, pause,
                // reversal, release, re-grab, orientation, order, shadows,
                // ink at several scales, reuse, idle, reference), run inside
                // this wasm build with its CPU raster.
                let v = match stavro_graphics_chart::curl_check::run(&self.host.book) {
                    Ok(v) => v,
                    Err(e) => serde_json::json!({ "pass": false, "error": e }),
                };
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "curl-summary" {
                // Test hook (M7): the book's page, turn and counters, where
                // the grab points and the turning page's grabbed point are
                // on the canvas (CSS px) for real browser input, and this
                // renderer's offscreen counters.
                use stavro_graphics_chart::board::PAGE;
                use stavro_graphics_chart::book::{mirror, Rest};
                let chart = self.host.chart();
                let book = chart.book().map(|card| {
                    let c = card.counters();
                    let to_view = card.placement().to_parent.then(chart.book_to_view());
                    let at = |p: stavro_graphics::Point| {
                        let v = to_view.apply(p);
                        [v.0, v.1]
                    };
                    let grab = stavro_graphics::Point(PAGE.0 - 6., PAGE.1 * 0.72);
                    let turn = card.book.turn().map(|t| {
                        serde_json::json!({
                            "page": t.page,
                            "pointer": at(t.pointer.value()),
                            "heading": t.heading().map(|r| match r {
                                Rest::Flat => "flat",
                                Rest::Turned => "turned",
                            }),
                        })
                    });
                    serde_json::json!({
                        "current": card.book.current(),
                        "turn": turn,
                        "animating": card.animating(),
                        "captures": card.captures().len(),
                        "renders": c.renders,
                        "refreshes": c.refreshes,
                        "cached_draws": c.cached_draws,
                        "mesh_draws": c.mesh_draws,
                        "direct_draws": c.direct_draws,
                        "grabs": c.grabs,
                        "regrabs": c.regrabs,
                        "completed": c.completed,
                        "cancelled": c.cancelled,
                        "points": {
                            "grab": at(grab),
                            "grab_left": at(mirror(grab)),
                            "spine": at(stavro_graphics::Point(0., PAGE.1 * 0.6)),
                        },
                        "unit": to_view.determinant().abs().sqrt(),
                    })
                });
                let o = self.offscreen_stats();
                let readbacks = match &self.renderer {
                    Renderer::Gl(s) => s.readbacks(),
                    Renderer::Cpu(..) => 0,
                };
                let t = chart.viewport().transform();
                let v = serde_json::json!({
                    "renderer": if matches!(self.renderer, Renderer::Gl(_)) { "gl" } else { "cpu" },
                    "book": book,
                    "book_shown": chart.book_shown(),
                    "offscreen": {
                        "renders": o.renders,
                        "surfaces_created": o.surfaces_created,
                        "surfaces_reused": o.surfaces_reused,
                        "live_surfaces": o.live_surfaces,
                    },
                    "readbacks": readbacks,
                    "transform": [t.offset.0, t.offset.1, t.scale],
                    "animating": chart.animating(),
                });
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "text-check" {
                // Test hook (M8): the shared rich text suite (layout, caret
                // round trip, affinity, motion, selection, graphemes, zoom
                // and device scale, chords, editing, idle, reference), run
                // inside this wasm build with its CPU raster.
                let v = match stavro_graphics_chart::text_check::run(&self.host.book) {
                    Ok(v) => v,
                    Err(e) => serde_json::json!({ "pass": false, "error": e }),
                };
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "text-geometry" {
                // Test hook (M8): the full paragraph geometry (lines, glyphs,
                // graphemes, carets, chords) for the exact cross-target diff.
                // Sent as the exact text (a JSON string) so the saved file
                // is byte-identical to the native targets' m8-geometry.json.
                let v = match stavro_graphics_chart::text_check::geometry_text(&self.host.book) {
                    Ok(text) => serde_json::Value::String(text),
                    Err(e) => serde_json::json!({ "pass": false, "error": e }),
                };
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "text-summary" {
                // Test hook (M8): the text card's focus, caret, selection,
                // text and boxes on the canvas, and the probe points (CSS
                // px) for real browser input.
                let mut v = stavro_graphics_chart::text_check::summary(self.host.chart());
                v["renderer"] = serde_json::json!(if matches!(self.renderer, Renderer::Gl(_)) {
                    "gl"
                } else {
                    "cpu"
                });
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "print-check" {
                // Test hook (M9): the shared print suite (the annotated page
                // to PDF and PNG on Letter and A4, the PDFs reopened, the
                // 100 mm rule, the preview capture and flow, idle), run
                // inside this wasm build with its CPU raster and SkPDF.
                // Every file goes to the page first, then the report.
                let v = match stavro_graphics_chart::print_check::exports(&self.host.book) {
                    Ok(ex) => {
                        for (name, bytes) in &ex.files {
                            send_file(name, bytes);
                        }
                        match stavro_graphics_chart::print_check::run(&self.host.book, &ex) {
                            Ok(v) => v,
                            Err(e) => serde_json::json!({ "pass": false, "error": e }),
                        }
                    }
                    Err(e) => serde_json::json!({ "pass": false, "error": e }),
                };
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if let Some(what) = line.strip_prefix("print-export ") {
                // M9: the page as PDF or 300 dpi PNG, in the paper the
                // print preview shows (the toolbar's Page PDF / Page PNG).
                match self.export_page(what) {
                    Ok((name, bytes)) => {
                        send_file(&name, &bytes);
                        run_script(format!(
                            "stavro.exported({})",
                            serde_json::Value::String(name)
                        ));
                    }
                    Err(e) => fail(&e),
                }
                continue;
            }
            if line == "viewport-check" {
                // Test hook (M3): the shared headless acceptance suite, run
                // inside this wasm build on the controlled clock.
                let v = match stavro_graphics_chart::viewport_check::run(&self.host.book) {
                    Ok(v) => v,
                    Err(e) => serde_json::json!({ "pass": false, "error": e }),
                };
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            match self.host.input(line) {
                Ok(reply) => self.dirty |= reply.redraw,
                Err(e) => fail(&e),
            }
        }
        if self.host.area.wants_frame() {
            self.dirty |= self.host.frame(get_now()).redraw;
        }
        // Published after this tick's frame step, so the page never sees
        // state one tick old (the end of an eased zoom, a focus change).
        let state = self.host.ink_state();
        if state != self.ink_state {
            run_script(format!("stavro.ink({state})"));
            self.ink_state = state;
        }
        let tree = access_json(&self.host.area);
        if tree != self.access {
            run_script(format!("stavro.access({tree})"));
            self.access = tree;
        }
        if self.dirty && self.perf.is_none() && !self.gl_lost {
            // (While the suite waits for a restored WebGL context the page
            // draws nothing: the old context is gone. The same holds after
            // a loss nobody asked for.)
            self.dirty = false;
            if let Err(e) = self.draw() {
                fail(&e);
            }
        } else if !lines.is_empty() {
            // The input changed nothing on screen (a touch-down that only
            // starts a gesture, a test hook): it has no frame, so it must
            // not be timed to whatever frame a later input causes.
            run_script("stavro.noFrame()");
        }
        self.host.area.wants_frame()
    }

    /// The WebGL context is gone. Drop Skia's objects without GL calls and
    /// every cached image, which the next context could not draw. The page,
    /// the ink, the zoom and the open document stay.
    fn gl_lost(&mut self) {
        if let Renderer::Gl(surface) = &mut self.renderer {
            surface.abandon();
            self.host.area.chart_mut().drop_caches();
            self.gl_lost = true;
        }
    }

    /// The browser gave the context back, empty: build Skia's context on it
    /// again and draw the area as it is now.
    fn gl_restored(&mut self) -> Result<(), String> {
        let (w, h) = self.host.pixel_size();
        let Renderer::Gl(surface) = &mut self.renderer else {
            return Ok(());
        };
        run_script(format!("stavro.sizeCanvas({w}, {h})"));
        // SAFETY: the area's restored context is current, and `gl_lost`
        // abandoned the old surface. The rest is at the top of this file.
        #[allow(unsafe_code)]
        let made = unsafe { GlSurface::new_current(w, h, STENCIL_BITS, self.host.dpr) };
        *surface = made.map_err(|e| e.to_string())?;
        surface.set_resource_cache_limit(GPU_CACHE_LIMIT);
        // Its shader programs went with the old context.
        self.warmed = false;
        self.cards_warmed = 0;
        self.gl_lost = false;
        self.dirty = true;
        run_script("stavro.glRecovered()");
        Ok(())
    }

    /// Test hook: the SDK's caret, recording and tiles fixtures on this
    /// canvas's context. The first half ends where the page takes the context
    /// away; the second runs on the new one. A failed check panics, which the
    /// page reports.
    fn sdk_check(&mut self, start: bool) {
        let Renderer::Gl(surface) = &mut self.renderer else {
            return fail("the SDK check needs WebGL");
        };
        let v = if start {
            let (check, v) = SdkCheck::start(surface);
            self.sdk_check = Some(check);
            v
        } else {
            match self.sdk_check.take() {
                Some(check) => check.finish(surface),
                None => return fail("the SDK check was not started"),
            }
        };
        // The fixtures drew over the page and sized the canvas.
        self.dirty = true;
        run_script(format!("stavro.summary({v})"));
    }

    fn perf_step(&mut self, start: bool) {
        let reply = |v: serde_json::Value| run_script(format!("stavro.summary({v})"));
        if start {
            if self.perf.is_some() {
                return reply(
                    serde_json::json!({"pass": false, "error": "a perf check is running"}),
                );
            }
            match PerfRun::new(&self.host.book, perf_check::RUNS) {
                Ok(run) => {
                    self.perf = Some(Perf {
                        run,
                        size: perf_check::VIEW,
                        phases: Vec::new(),
                    })
                }
                Err(e) => return reply(serde_json::json!({"pass": false, "error": e})),
            }
        }
        let Some(mut perf) = self.perf.take() else {
            return; // a stray restore
        };
        let mut host = WebPerfHost {
            renderer: &mut self.renderer,
            pages: &mut self.pages,
            warmed: &mut self.warmed,
            book: &self.host.book,
            dpr: self.host.dpr,
            size: &mut perf.size,
            phases: &mut perf.phases,
        };
        let done = match perf.run.advance(&mut host) {
            Ok(Progress::Pending) => {
                self.perf = Some(perf);
                return;
            }
            Ok(Progress::Done(v)) => v,
            Err(e) => serde_json::json!({"pass": false, "error": e}),
        };
        // The page's own chart may hold images of a lost context: start it
        // again, and draw it at the canvas's own size.
        if matches!(self.renderer, Renderer::Gl(_)) {
            match new_host() {
                Ok(h) => self.host = h,
                Err(e) => fail(&e),
            }
        }
        // The suite lost the context on purpose, and the programs with it.
        self.cards_warmed = 0;
        self.dirty = true;
        reply(done);
    }

    /// True while a card's shader programs are still to compile and the
    /// area is at rest, so a warm-up slice delays no frame.
    fn needs_warm_up(&self) -> bool {
        matches!(self.renderer, Renderer::Gl(_))
            && self.cards_warmed < SLICES
            && !self.dirty
            && self.perf.is_none()
            && !self.gl_lost
            && !self.host.area.wants_frame()
            // An open document or preview covers the cards: later, then.
            && self.host.chart().document().is_none()
            && self.host.chart().preview().is_none()
    }

    /// Draw the next slice of a card so Skia compiles its programs now, then this
    /// area's own view over it in the same callback, so the canvas shows
    /// what it showed before. Not a page frame: the page records its time
    /// apart (`metrics().warmUpMs`).
    fn warm_up(&mut self, cards: &mut Option<Cards>) -> Result<(), String> {
        let Renderer::Gl(surface) = &mut self.renderer else {
            return Ok(());
        };
        let size = (self.host.css.0, self.host.css.1);
        if cards.as_ref().is_none_or(|c| c.size() != size) {
            let width = self.host.chart().page_size().0;
            *cards = Some(Cards::new(width, size, &self.host.book).map_err(|e| e.to_string())?);
        }
        let cards = cards.as_mut().expect("the scratch chart was just made");
        cards.render(self.cards_warmed, &mut surface.painter(&self.host.book));
        self.cards_warmed += 1;
        check(surface.take_errors())?;
        if !surface.flush() {
            return Err("Skia could not flush the warm-up to WebGL".into());
        }
        surface.clear(BACKGROUND);
        self.host.area.render(&mut surface.painter(&self.host.book));
        check(surface.take_errors())?;
        if !surface.flush() {
            return Err("Skia could not flush the frame to WebGL".into());
        }
        run_script("stavro.warmedUp()");
        Ok(())
    }

    fn draw(&mut self) -> Result<(), String> {
        let (w, h) = self.host.pixel_size();
        let dpr = self.host.dpr;
        let page_width = self.host.chart().page_size().0;
        let capture = std::mem::take(&mut self.capture);
        let meter = Some(self.work.0.clone());
        let caches = Some(self.work.1.clone());
        match &mut self.renderer {
            Renderer::Gl(surface) => {
                if (w, h) != (surface.width(), surface.height()) {
                    // Size the drawing buffer before drawing (this clears it).
                    run_script(format!("stavro.sizeCanvas({w}, {h})"));
                }
                surface.resize(w, h, dpr).map_err(|e| e.to_string())?;
                surface.set_meter(meter);
                surface.set_offscreen_meter(caches.clone());
                self.pages.set_meter(caches);
                let renders = |s: &GlSurface, pages: &OffscreenPool| {
                    s.offscreen_stats().renders + pages.stats().renders
                };
                let cached = renders(surface, &self.pages);
                let area = &mut self.host.area;
                refresh_gl(
                    area,
                    surface,
                    &mut self.pages,
                    &self.host.book,
                    &mut self.warmed,
                )?;
                // The browser may clear the drawing buffer between frames, so
                // the frame is whole unless the page asked for partial ones,
                // for which the surface keeps its own copy. The damage is taken
                // once the caches are fresh; if the frame then fails, that copy
                // goes and the next one is drawn whole.
                let mut damage = area.take_damage();
                if !self.partial_gl || renders(surface, &self.pages) != cached {
                    damage = Damage::All;
                }
                if self.ignore_damage {
                    damage = Damage::NONE;
                }
                surface
                    .paint(BACKGROUND, &self.host.book, damage, |p| area.render(p))
                    .map_err(|e| format!("paint errors: {e:?}"))?;
                if !surface.flush() {
                    return Err("Skia could not flush the frame to WebGL".into());
                }
                if capture {
                    let pixels = surface
                        .pixels()
                        .ok_or("cannot read the WebGL framebuffer back")?;
                    send_capture(&pixels);
                }
                // The browser composites the drawing buffer when this frame
                // callback returns; nothing is copied.
                self.work.0.record(|n| {
                    n.presented_pixels += u64::from(w) * u64::from(h);
                });
                let work = work_script(&self.work);
                run_script(format!(
                    "stavro.presented({page_width}, {}, {work})",
                    surface.gpu_resource_bytes()
                ));
            }
            Renderer::Cpu(cpu) => {
                self.host.area.set_meter(meter);
                self.host.area.set_offscreen_meter(caches);
                let frame = self.host.area.render_rgba()?;
                let (w, h) = (frame.width, frame.height);
                if capture {
                    send_capture(&Pixels {
                        width: w,
                        height: h,
                        data: frame.data.to_vec(),
                    });
                }
                // The canvas keeps its pixels: copy only what this frame
                // repainted, if it follows the one shown.
                let areas = if cpu.shown != 0 && cpu.shown + 1 == frame.serial {
                    frame.painted.to_vec()
                } else {
                    vec![PixelRect::full(w, h)]
                };
                cpu.shown = frame.serial;
                let presented = areas.iter().map(|r| r.area()).sum::<u64>();
                self.work.0.record(|n| n.presented_pixels += presented);
                let work = work_script(&self.work);
                let areas: Vec<_> = areas
                    .iter()
                    .filter(|r| !r.is_empty())
                    .map(|r| [r.x, r.y, r.w, r.h])
                    .collect();
                // The page copies the bytes out of wasm memory before this returns.
                let address = frame.data.as_ptr() as usize;
                run_script(format!(
                    "stavro.blit(HEAPU8, {address}, {w}, {h}, {areas:?}, {page_width}, {work})"
                ));
            }
        }
        Ok(())
    }
}

impl Instance {
    /// The annotated page in the preview's paper as `pdf` or `png`
    /// (300 dpi): the file name and its bytes.
    fn export_page(&self, what: &str) -> Result<(String, Vec<u8>), String> {
        use stavro_graphics_chart::print_check;
        let paper = self
            .host
            .chart()
            .page()
            .map_or(stavro_graphics_chart::page::Paper::Letter, |p| p.paper());
        let page = print_check::page(paper, &self.host.book)?;
        let stem = format!("Stavro-Graphics-M9-{}-web", paper.name());
        match what {
            "pdf" => Ok((
                format!("{stem}.pdf"),
                print_check::page_pdf(&page, &self.host.book)?.bytes,
            )),
            "png" => Ok((
                format!("{stem}-300dpi.png"),
                print_check::page_png(&page, 300., &self.host.book)?.bytes,
            )),
            _ => Err(format!("unknown export {what:?} (pdf or png)")),
        }
    }
}

/// Hand an exported file to the page, which copies it before this returns.
fn send_file(name: &str, bytes: &[u8]) {
    let address = bytes.as_ptr() as usize;
    let name = serde_json::Value::String(name.to_owned());
    run_script(format!(
        "stavro.printFile({name}, HEAPU8, {address}, {})",
        bytes.len()
    ));
}

/// Hand a test capture to the page, which copies it before this returns.
fn send_capture(pixels: &Pixels) {
    let address = pixels.data.as_ptr() as usize;
    run_script(format!(
        "stavro.captured(HEAPU8, {address}, {}, {})",
        pixels.width, pixels.height
    ));
}

/// The canvas's current CSS width and height and its density.
fn canvas_size() -> Result<(f64, f64, f64), String> {
    let size = run_script_string("stavro.size()").unwrap_or_default();
    let v: Vec<f64> = size
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    match v.as_slice() {
        [w, h, dpr] => Ok((*w, *h, *dpr)),
        _ => Err(format!("bad canvas size {size:?}")),
    }
}

/// The page's host at the canvas's current CSS size and density.
fn new_host() -> Result<Host, String> {
    let (w, h, dpr) = canvas_size()?;
    Host::new(w, h, dpr)
}

/// Draw the page's basic shapes on a new context and send them to the GPU,
/// without waiting: the driver compiles their programs while the engine lays
/// the page out. The first frame clears this before anything is presented.
fn start_programs(surface: &mut GlSurface, book: &FontBook) -> Result<(), String> {
    first_shapes(&mut surface.painter(book));
    check(surface.take_errors())?;
    if !surface.flush() {
        return Err("Skia could not flush the first programs to WebGL".into());
    }
    run_script("stavro.submitGpu()");
    Ok(())
}

impl Instance {
    /// The engine and surface for the area the page selected with
    /// `stavro.use(id)`.
    ///
    /// The renderer starts before the engine. A new context compiles its
    /// programs on the GPU's side when they are first drawn with, and closing
    /// an area has to wait for whatever its context still has queued, so that
    /// work starts first and runs beside the page's layout.
    fn create() -> Result<Instance, String> {
        let (css_w, css_h, dpr) = canvas_size()?;
        let (w, h, dpr) = pixel_size(css_w, css_h, dpr)?;
        // The page picks the renderer: it creates and makes current a WebGL 2
        // context unless WebGL 2 is missing or the URL says ?renderer=cpu.
        let renderer = match run_script_string("stavro.startRenderer()").as_deref() {
            Some("gl") => {
                run_script(format!("stavro.sizeCanvas({w}, {h})"));
                // SAFETY: `startRenderer` made the area's own new context
                // current. The rest is at the top of this file.
                #[allow(unsafe_code)]
                let made = unsafe { GlSurface::new_current(w, h, STENCIL_BITS, dpr) };
                match made {
                    Ok(mut surface) => {
                        surface.set_resource_cache_limit(GPU_CACHE_LIMIT);
                        let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
                        start_programs(&mut surface, &book)?;
                        Renderer::Gl(surface)
                    }
                    Err(e) => {
                        // The canvas now holds a WebGL context and cannot give
                        // a 2D one: the page reloads itself with ?renderer=cpu.
                        let quoted = serde_json::to_string(&e.to_string()).unwrap_or_default();
                        run_script(format!("stavro.glFailed({quoted})"));
                        return Err(format!("WebGL: {e}"));
                    }
                }
            }
            _ => Renderer::Cpu(Cpu::default()),
        };
        let host = Host::new(css_w, css_h, dpr)?;
        let page = host.chart().page_size();
        run_script(format!("stavro.ready({}, {})", page.0, page.1));
        Ok(Instance {
            host,
            renderer,
            pages: OffscreenPool::new(),
            warmed: false,
            cards_warmed: 0,
            dirty: true,
            work: Default::default(),
            capture: false,
            partial_gl: false,
            ignore_damage: false,
            sdk_check: None,
            ink_state: String::new(),
            access: String::new(),
            perf: None,
            gl_lost: false,
        })
    }
}

/// Every drawing area on the page, keyed by the page's area id. The page
/// prefixes each input line with `@id` and announces `@new id` / `@close id`.
struct Loop {
    areas: BTreeMap<u32, Instance>,
    /// The scratch chart the shader warm-up draws, shared by the areas.
    cards: Option<Cards>,
    /// When an area last opened or closed after the first one.
    changed: Option<Instant>,
}

impl Loop {
    fn tick(&mut self) {
        let text = run_script_string("stavro.take()").unwrap_or_default();
        let mut per: BTreeMap<u32, String> = BTreeMap::new();
        for line in text.lines().filter(|l| !l.is_empty()) {
            if let Some(id) = line.strip_prefix("@new ") {
                if let Ok(id) = id.trim().parse::<u32>() {
                    self.open(id);
                }
            } else if let Some(id) = line.strip_prefix("@close ") {
                if let Ok(id) = id.trim().parse::<u32>() {
                    self.close(id);
                }
            } else if let Some(rest) = line.strip_prefix('@') {
                let Some((id, line)) = rest.split_once(' ') else {
                    continue;
                };
                let Ok(id) = id.parse::<u32>() else { continue };
                let buf = per.entry(id).or_default();
                buf.push_str(line);
                buf.push('\n');
            }
        }
        let mut animating = false;
        let mut worked = false;
        let ids: Vec<u32> = self.areas.keys().copied().collect();
        for id in ids {
            let lines = per.remove(&id).unwrap_or_default();
            let busy = self
                .areas
                .get(&id)
                .is_some_and(|a| a.dirty || a.host.area.wants_frame() || a.perf.is_some());
            if lines.is_empty() && !busy {
                continue;
            }
            worked = true;
            run_script(format!("stavro.use({id})"));
            if let Some(area) = self.areas.get_mut(&id) {
                animating |= area.tick(&lines);
            }
        }
        if !animating && self.warm_up(!worked) {
            return; // more cards to warm: come back next tick
        }
        if !animating {
            // Idle until the page queues more input (stavro.push resumes).
            pause_main_loop();
            run_script("stavro.paused(() => MainLoop.resume())");
        }
    }

    /// Compile the shader programs of the cards below the page while
    /// nothing else happens: one slice of one area per tick, each only when
    /// the GPU has finished the one before, so input waits for one slice at
    /// most. Areas opening and closing go first ([REST]). `idle` is false in
    /// a tick that handled input or drew. True while there is more to do.
    fn warm_up(&mut self, idle: bool) -> bool {
        let next = self.areas.iter().find(|(_, a)| a.needs_warm_up());
        let Some(id) = next.map(|(id, _)| *id) else {
            return false;
        };
        if idle && self.changed.is_none_or(|t| t.elapsed() >= REST) {
            run_script(format!("stavro.use({id})"));
            if run_script_string("stavro.gpuIdle()").as_deref() != Some("1") {
                return true;
            }
            if let Some(Err(e)) = self.areas.get_mut(&id).map(|a| a.warm_up(&mut self.cards)) {
                fail(&e);
                return false;
            }
        }
        true
    }

    fn open(&mut self, id: u32) {
        run_script(format!("stavro.use({id})"));
        match Instance::create() {
            Ok(inst) => {
                self.areas.insert(id, inst);
            }
            Err(e) => fail(&e),
        }
        self.changed = Some(Instant::now());
    }

    /// Drop the area's engine and surface with its GL context current (the
    /// surface releases its GPU objects on drop), then tell the page, which
    /// loses the context and removes the canvas.
    fn close(&mut self, id: u32) {
        if id == 0 {
            return;
        }
        run_script(format!("stavro.use({id})"));
        if let Some(inst) = self.areas.remove(&id) {
            drop(inst);
            // Skia's process-wide font, glyph and image caches keep what the
            // area drew; a closed area gives that back to the allocator.
            stavro_graphics_skia::purge_caches();
        }
        run_script("stavro.disposed()");
        self.changed = Some(Instant::now());
    }
}

pub fn run() {
    run_script(format!("stavro.setCatalog({})", catalog_json()));
    run_script("stavro.use(0)");
    let first = match Instance::create() {
        Ok(i) => i,
        Err(e) => return fail(&e),
    };
    let mut areas = BTreeMap::new();
    areas.insert(0, first);
    let mut state = Loop {
        areas,
        cards: None,
        changed: None,
    };
    set_main_loop(move || state.tick(), 0, true);
}
