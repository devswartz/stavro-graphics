//! The browser side of the web host (wasm32-unknown-emscripten only).
//!
//! The page (`static/app.js`) queues input as text lines and exposes a few
//! functions on `window.stavro`. A requestAnimationFrame loop drains the
//! queue in order, runs the fade while it is animating and draws the chart
//! when a `Reply` asked for it. When nothing is pending the loop pauses; the
//! page resumes it on the next input. All of it is safe Rust through the
//! `emscripten-functions` wrappers.
//!
//! Two renderers draw the same view through the same `SkiaPainter`:
//!
//! - **WebGL 2** (preferred): the page creates a WebGL 2 context on the
//!   canvas and makes it current; a `GlSurface` (Skia Ganesh) draws into its
//!   default framebuffer, sized to the canvas backing store, and the browser
//!   presents it when the frame callback returns. No pixels come back.
//! - **CPU** (fallback, and `?renderer=cpu`): a `RasterSurface` whose RGBA
//!   pixels the page copies to a 2D canvas with `putImageData`.

use emscripten_functions::emscripten::{
    get_now, pause_main_loop, run_script, run_script_string, set_main_loop,
};
use stavro_graphics::View;
use stavro_graphics_skia::{GlSurface, PaintError, Pixels, RasterSurface};
use stavro_graphics_web::host::Host;

/// Canvas colour outside the page (the native apps use the same).
const BACKGROUND: [u8; 4] = [226, 224, 220, 255];
/// The page asks for `stencil: true`, which WebGL 2 gives as 8 bits.
const STENCIL_BITS: usize = 8;

fn fail(message: &str) {
    let quoted = serde_json::to_string(message).unwrap_or_else(|_| "\"?\"".into());
    run_script(format!("stavro.fail({quoted})"));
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
    /// CPU raster copied with putImageData. `None` until the first frame.
    Cpu(Option<RasterSurface>),
}

struct Loop {
    host: Host,
    renderer: Renderer,
    dirty: bool,
    /// The page asked for this frame's pixels (parity test only).
    capture: bool,
    /// Last ink state sent to the page's toolbar.
    ink_state: String,
}

impl Loop {
    fn tick(&mut self) {
        let lines = run_script_string("stavro.take()").unwrap_or_default();
        for line in lines.lines().filter(|l| !l.is_empty()) {
            if line == "ink-summary" {
                // Test hook: the committed ink, as every target compares it.
                let v = stavro_graphics_demo::replay::ink_summary(&self.host.chart);
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "capture" {
                // Test hook: redraw and hand the pixels to the page.
                self.capture = true;
                self.dirty = true;
                continue;
            }
            if line == "motion-summary" {
                // Test hook (M2): the motion tile, its home and the view
                // transform, so a test can find the tile in client pixels.
                let chart = &self.host.chart;
                let m = chart.motion();
                let t = chart.transform();
                let v = serde_json::json!({
                    "motion": stavro_graphics_demo::replay::motion_summary(m),
                    "home": [m.home().0, m.home().1],
                    "size": stavro_graphics_demo::motion::SIZE,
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
                let chart = &self.host.chart;
                let mut v = stavro_graphics_demo::replay::viewport_summary(chart);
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
                let v = match stavro_graphics_demo::paths_check::run(&self.host.book) {
                    Ok(v) => v,
                    Err(e) => serde_json::json!({ "pass": false, "error": e }),
                };
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            if line == "viewport-check" {
                // Test hook (M3): the shared headless acceptance suite, run
                // inside this wasm build on the controlled clock.
                let v = match stavro_graphics_demo::viewport_check::run(&self.host.book) {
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
        let state = self.host.ink_state();
        if state != self.ink_state {
            run_script(format!("stavro.ink({state})"));
            self.ink_state = state;
        }
        if self.host.chart.animating() {
            self.dirty |= self.host.frame(get_now()).redraw;
        }
        if self.dirty {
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
        if !self.host.chart.animating() {
            // Idle until the page queues more input (stavro.push resumes).
            pause_main_loop();
            run_script("stavro.paused(() => MainLoop.resume())");
        }
    }

    fn draw(&mut self) -> Result<(), String> {
        let (w, h) = self.host.pixel_size();
        let dpr = self.host.dpr;
        let page_width = self.host.chart.page_size().0;
        let capture = std::mem::take(&mut self.capture);
        match &mut self.renderer {
            Renderer::Gl(surface) => {
                if (w, h) != (surface.width(), surface.height()) {
                    // Size the drawing buffer before drawing (this clears it).
                    run_script(format!("stavro.sizeCanvas({w}, {h})"));
                }
                surface.resize(w, h, dpr).map_err(|e| e.to_string())?;
                surface.clear(BACKGROUND);
                self.host
                    .chart
                    .render(&mut surface.painter(&self.host.book));
                check(surface.take_errors())?;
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
                run_script(format!(
                    "stavro.presented({page_width}, {})",
                    surface.gpu_resource_bytes()
                ));
            }
            Renderer::Cpu(slot) => {
                if !matches!(slot, Some(s) if s.width() == w && s.height() == h) {
                    *slot = None;
                    *slot = Some(
                        RasterSurface::new(w, h, dpr)
                            .ok_or_else(|| format!("cannot allocate a {w} x {h} surface"))?,
                    );
                }
                let surface = slot.as_mut().expect("surface was just created");
                surface.clear(BACKGROUND);
                self.host
                    .chart
                    .render(&mut surface.painter(&self.host.book));
                check(surface.take_errors())?;
                let pixels = surface.pixels();
                if capture {
                    send_capture(&pixels);
                }
                // The page copies the bytes out of wasm memory before this returns.
                let address = pixels.data.as_ptr() as usize;
                run_script(format!(
                    "stavro.blit(HEAPU8, {address}, {}, {}, {page_width})",
                    pixels.width, pixels.height
                ));
            }
        }
        Ok(())
    }
}

/// Hand a test capture to the page, which copies it before this returns.
fn send_capture(pixels: &Pixels) {
    let address = pixels.data.as_ptr() as usize;
    run_script(format!(
        "stavro.captured(HEAPU8, {address}, {}, {})",
        pixels.width, pixels.height
    ));
}

pub fn run() {
    let size = run_script_string("stavro.size()").unwrap_or_default();
    let v: Vec<f64> = size
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    let host = match v.as_slice() {
        [w, h, dpr] => Host::new(*w, *h, *dpr),
        _ => Err(format!("bad canvas size {size:?}")),
    };
    let host = match host {
        Ok(host) => host,
        Err(e) => return fail(&e),
    };
    // The page picks the renderer: it creates and makes current a WebGL 2
    // context unless WebGL 2 is missing or the URL says ?renderer=cpu.
    let renderer = match run_script_string("stavro.startRenderer()").as_deref() {
        Some("gl") => {
            let (w, h) = host.pixel_size();
            run_script(format!("stavro.sizeCanvas({w}, {h})"));
            match GlSurface::new_current(w, h, STENCIL_BITS, host.dpr) {
                Ok(surface) => Renderer::Gl(surface),
                Err(e) => {
                    // The canvas now holds a WebGL context and cannot give a
                    // 2D one: the page reloads itself with ?renderer=cpu.
                    let quoted = serde_json::to_string(&e.to_string()).unwrap_or_default();
                    return run_script(format!("stavro.glFailed({quoted})"));
                }
            }
        }
        _ => Renderer::Cpu(None),
    };
    let page = host.chart.page_size();
    run_script(format!("stavro.ready({}, {})", page.0, page.1));
    let mut state = Loop {
        host,
        renderer,
        dirty: true,
        capture: false,
        ink_state: String::new(),
    };
    set_main_loop(move || state.tick(), 0, true);
}
