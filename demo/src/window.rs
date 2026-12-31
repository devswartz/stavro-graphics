//! The desktop window host: a thin winit shell around the same
//! `FixtureChart` the tests and the PDF use. It creates the window, turns OS
//! input into portable events, draws and asks the OS for another frame only
//! while the view says it needs one.
//!
//! Renderers (docs/DESKTOP-GPU.md): on Windows and Linux the window draws
//! with Skia Ganesh over OpenGL (`GlWindow`: glutin context, `GlSurface`,
//! offscreen caches as GPU render targets, nothing read back). The CPU path
//! (Skia raster + softbuffer) is the fallback: `--renderer=cpu`, any GPU
//! initialisation failure under the default `--renderer=auto`, and macOS.
//! `--renderer=gpu` fails instead of falling back. The smoke output names the
//! active renderer and why.
//!
//! `--smoke` replays a fixed input sequence through the same handlers, then
//! the bundled ink fixtures (`assets/replay/`) through the same pointer
//! path the OS input takes, then waits two idle seconds and prints frame
//! time, input-to-present latency, memory and the number of frames the app
//! requested while idle. It is the host's own acceptance run and works under
//! a virtual display in CI.
//!
//! Pointer input (M1): the mouse is pointer 0; each touch is pointer
//! `1 + winit's touch id`. winit 0.30 reports a pen as a touch: on Windows
//! (Windows Ink, WM_POINTER) the pen's pressure arrives as
//! `Force::Normalized`, and a contact that goes down with a force is treated
//! as a pen. Tilt is not reported by winit on any platform. X11 and Wayland
//! report no touch force, and a tablet pen arrives as the mouse there, so
//! Linux ink takes the no-pressure path. winit grabs the mouse while a
//! button is held (SetCapture on Windows, the implicit grab on X11, Wayland
//! and macOS), so a captured stroke keeps receiving moves outside the
//! window; [PointerRouter] then forwards them to the view. Focus loss
//! cancels every captured contact.

use crate::chart::{ChartConfig, FixtureChart, Word, PRINT_LYRIC_SIZE};
use crate::export::PRINT_WORD;
use crate::host::Session;
use crate::ime::WindowIme;
use crate::ink::Control;
use crate::perf_check::work_json;
use crate::pointers::PointerRouter;
use crate::present::{Contents, Part, Presenter};
use crate::replay::{self, Line, OwnedEdit};
use crate::toolbar::{self, Toolbar};
use stavro_application::{
    Event, Modifiers, PointerId, PointerKind, PointerPhase, PointerSample, View,
};
use stavro_graphics::{Affine, Damage, Painter, Point, Rect, Transform, WorkMeter};
use stavro_graphics_skia::{
    fonts::bundled, FontBook, OffscreenPool, OffscreenStats, RetainedFrame,
};
#[cfg(any(windows, target_os = "linux"))]
use stavro_graphics_skia::{GlShare, GlWindow};
#[cfg(any(windows, target_os = "linux"))]
use stavro_graphics_skia::{Pixels, RasterSurface};
use std::io::Write;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, Force, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

#[cfg(any(windows, target_os = "linux"))]
mod neighbours;
#[cfg(any(windows, target_os = "linux"))]
mod recovery;
#[cfg(any(windows, target_os = "linux"))]
mod shares;

/// Title of the demo window.
pub const TITLE: &str = "Stavro Graphics M0";
/// Reference lyric size (the chart's own reference).
const LYRIC_SIZE: f64 = 16.;
/// The page sits at this offset inside the window (the view's own origin).
const PAGE_ORIGIN: f64 = 24.;
const MIN_PAGE_WIDTH: f64 = 320.;
const BACKDROP: [u8; 4] = [200, 200, 200, 255];
const IDLE_SECONDS: u64 = 2;
/// Ctrl + wheel zoom: one wheel step multiplies the scale by this.
const WHEEL_ZOOM_STEP: f64 = 1.1;
const WHEEL_PAN_LINE: f64 = 24.;
const FRAME_PERIOD: Duration = Duration::from_millis(16);

/// Which renderer the window should use (`--renderer=auto|gpu|cpu`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    /// GPU where this build has it, else (or if it fails) the CPU.
    #[default]
    Auto,
    /// GPU or fail: no fallback (CI uses it to prove the GPU path ran).
    Gpu,
    /// The CPU raster + softbuffer path.
    Cpu,
}

impl Renderer {
    /// Parse the value of `--renderer=`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "gpu" => Some(Self::Gpu),
            "cpu" => Some(Self::Cpu),
            _ => None,
        }
    }
}

/// Open the window and run until it closes (or, in smoke mode, until the
/// scripted run ends). Returns the process exit status.
pub fn run(smoke: bool, record: Option<std::path::PathBuf>) -> Result<i32, String> {
    run_with(smoke, record, Renderer::Auto)
}

/// [run] with an explicit renderer choice.
pub fn run_with(
    smoke: bool,
    record: Option<std::path::PathBuf>,
    renderer: Renderer,
) -> Result<i32, String> {
    let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
    let event_loop = EventLoop::new().map_err(|e| format!("event loop: {e}"))?;
    let mut host = Host::new(book, smoke)?;
    host.renderer = renderer;
    if let Some(path) = record {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        host.record = Some(std::io::BufWriter::new(file));
    }
    event_loop
        .run_app(&mut host)
        .map_err(|e| format!("event loop: {e}"))?;
    host.error.map_or(Ok(host.status), Err)
}

struct Gfx {
    window: Rc<Window>,
    target: Target,
}

/// Where frames go. Each variant keeps its own `Rc` of the window, so the
/// window outlives it whichever field drops first.
enum Target {
    /// Skia Ganesh over OpenGL (boxed: it holds the GL context and Skia's
    /// GPU state).
    #[cfg(any(windows, target_os = "linux"))]
    Gpu(Box<GlWindow>),
    /// Skia CPU raster, copied into a softbuffer buffer.
    Cpu(Box<CpuWindow>),
}

/// The CPU renderer's window: only what changed is drawn and copied.
struct CpuWindow {
    presenter: Presenter,
    frame: RetainedFrame,
}

/// What the presented frames cost, and what the view's cached images did.
#[derive(Default)]
struct Meters {
    frame: WorkMeter,
    caches: WorkMeter,
}

enum Phase {
    Interactive,
    /// Smoke mode, after the script: counting idle time.
    Idle {
        until: Instant,
        requested: u64,
        drawn: u64,
    },
}

struct Host {
    book: FontBook,
    session: Session,
    gfx: Option<Gfx>,
    start: Instant,
    /// Pointer position in window logical units.
    cursor: Point,
    /// The left button went down on the page and is still down.
    mouse_down: bool,
    mods: ModifiersState,
    ime: WindowIme,
    router: PointerRouter,
    toolbar: Toolbar,
    /// The toolbar as last drawn.
    toolbar_look: Vec<(bool, bool)>,
    work: Meters,
    /// Device of each touch contact, fixed when it went down.
    touches: Vec<(u64, PointerKind)>,
    record: Option<std::io::BufWriter<std::fs::File>>,
    /// Smoke mode: per-fixture input-to-present latency of coalesced pointer
    /// bursts, and ink draw times.
    ink_latency_us: Vec<u64>,
    replays: Vec<String>,
    /// The M2 animation segment's JSON line.
    animation: Option<String>,
    /// The M3 navigation segment's JSON line.
    navigation: Option<String>,
    /// The M5 images segment's JSON line.
    images: Option<String>,
    /// The M6 nested-views segment's JSON line.
    nested: Option<String>,
    /// The M7 page curl segment's JSON line.
    curl: Option<String>,
    /// The M8 text segment's JSON line.
    text: Option<String>,
    /// The M9 print segment's JSON line.
    print: Option<String>,
    /// Offscreen surfaces for the view's caches on the CPU path (the GPU
    /// path uses the `GlSurface`'s own pool of render targets).
    offscreen: OffscreenPool,
    /// The renderer asked for, the one running, and why (fallback reason).
    renderer: Renderer,
    active: &'static str,
    renderer_why: Option<String>,
    /// The window's GL context: kept apart from the window so a lost one
    /// can be made again for it.
    #[cfg(any(windows, target_os = "linux"))]
    share: GlShare,
    /// Repaint only the damage on the GPU too. Off: a whole frame of what is
    /// retained costs less (`GlSurface::paint`). The smoke run turns it on to
    /// check it.
    #[cfg(any(windows, target_os = "linux"))]
    partial_gpu: bool,
    /// The last paint found the GL context lost; the event handler that
    /// asked for it recovers ([Host::recover]).
    lost: bool,
    /// GPU details for the smoke report (platform, API, version).
    gpu_info: Option<String>,
    /// Smoke mode, GPU path: GPU-to-CPU readbacks before the test-only
    /// renderer comparison (must be 0), and that comparison's JSON line.
    interactive_readbacks: Option<u64>,
    /// Readbacks made to check the kept frame ([Host::check_kept_frame]).
    #[cfg(any(windows, target_os = "linux"))]
    test_readbacks: u64,
    renderer_parity: Option<String>,
    /// Smoke mode: resident memory (MB) of the window's own session, taken
    /// before the recovery walks open more of them.
    rss_mb: Option<f64>,
    phase: Phase,
    smoke: bool,
    /// Smoke mode: microseconds from an injected input event to its frame
    /// being presented (handler, redraw decision, CPU raster, present call).
    latency_us: Vec<u64>,
    /// The `now` the last injected event was given.
    injected_at: Duration,
    status: i32,
    error: Option<String>,
}

fn config(page_width: f64) -> ChartConfig<'static> {
    ChartConfig::bundled(page_width, LYRIC_SIZE)
}

impl Host {
    fn new(book: FontBook, smoke: bool) -> Result<Self, String> {
        let session = Session::new(&config(1000. - 2. * PAGE_ORIGIN), &book)
            .map_err(|e| format!("chart: {e}"))?;
        let toolbar =
            Toolbar::new(&book, &bundled::TEXT_FALLBACK).map_err(|e| format!("toolbar: {e}"))?;
        let mut session = session;
        session.set_text_measure(Rc::new(book.clone()));
        Ok(Self {
            book,
            session,
            gfx: None,
            start: Instant::now(),
            cursor: Point(0., 0.),
            mouse_down: false,
            mods: ModifiersState::empty(),
            ime: WindowIme::default(),
            router: PointerRouter::new(Rect(0., 0., 1000., 700. - toolbar::HEIGHT)),
            toolbar,
            toolbar_look: Vec::new(),
            work: Meters::default(),
            touches: Vec::new(),
            record: None,
            ink_latency_us: Vec::new(),
            replays: Vec::new(),
            animation: None,
            navigation: None,
            images: None,
            nested: None,
            curl: None,
            text: None,
            print: None,
            offscreen: OffscreenPool::new(),
            renderer: Renderer::Auto,
            active: "none",
            renderer_why: None,
            #[cfg(any(windows, target_os = "linux"))]
            share: GlShare::new(),
            #[cfg(any(windows, target_os = "linux"))]
            partial_gpu: false,
            lost: false,
            gpu_info: None,
            interactive_readbacks: None,
            #[cfg(any(windows, target_os = "linux"))]
            test_readbacks: 0,
            renderer_parity: None,
            rss_mb: None,
            phase: Phase::Interactive,
            smoke,
            latency_us: Vec::new(),
            injected_at: Duration::ZERO,
            status: 0,
            error: None,
        })
    }

    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn scale(&self) -> f64 {
        self.gfx.as_ref().map_or(1., |g| g.window.scale_factor())
    }

    fn page_width_for(&self, logical_width: f64) -> f64 {
        (logical_width - 2. * PAGE_ORIGIN).max(MIN_PAGE_WIDTH)
    }

    /// Draw the view at the window's density and present, on the GPU or
    /// through the CPU raster.
    fn paint(&mut self) {
        let Some(gfx) = self.gfx.as_mut() else { return };
        let size = gfx.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        let began = Instant::now();
        let scale = gfx.window.scale_factor();
        let scene = Scene {
            book: &self.book,
            bounds: self.router.bounds(),
            toolbar: &self.toolbar,
            width: f64::from(size.width) / scale,
        };
        let damage = self.session.take_damage();
        let look = &mut self.toolbar_look;
        let meter = Some(self.work.frame.clone());
        let caches = Some(self.work.caches.clone());
        let presented = match &mut gfx.target {
            #[cfg(any(windows, target_os = "linux"))]
            Target::Gpu(gl) => {
                let surface = gl.surface();
                surface.set_meter(meter);
                surface.set_offscreen_meter(caches);
                let damage = match self.partial_gpu {
                    true => damage,
                    false => Damage::All,
                };
                paint_gpu(gl, &scene, &mut self.session, scale, damage, look)
                    .and_then(|()| gl.present())
                    .map(|()| u64::from(size.width) * u64::from(size.height))
            }
            Target::Cpu(cpu) => {
                cpu.frame.set_meter(meter);
                self.offscreen.set_meter(caches);
                paint_cpu(
                    cpu,
                    &scene,
                    &mut self.session,
                    &mut self.offscreen,
                    (w, h),
                    scale,
                    damage,
                    look,
                )
            }
        };
        match &presented {
            Ok(n) => self.work.frame.record(|w| w.presented_pixels += n),
            // The damage is taken: the next frame repaints everything.
            Err(_) => self.session.invalidate(),
        }
        if let Err(e) = presented {
            #[cfg(any(windows, target_os = "linux"))]
            if matches!(&mut gfx.target, Target::Gpu(gl) if gl.is_lost()) {
                self.lost = true;
                return;
            }
            return self.fail(e);
        }
        self.session.drew(began.elapsed());
    }

    /// The offscreen pool the active renderer uses.
    fn offscreen_stats(&self) -> OffscreenStats {
        match self.gfx.as_ref().map(|g| &g.target) {
            #[cfg(any(windows, target_os = "linux"))]
            Some(Target::Gpu(gl)) => gl.surface_ref().offscreen_stats(),
            _ => OffscreenPool::stats(&self.offscreen),
        }
    }

    fn fail(&mut self, message: String) {
        self.error.get_or_insert(message);
        self.status = 1;
    }

    fn ms(&self) -> f64 {
        (self.now().as_secs_f64() * 1e6).round() / 1e3
    }

    /// Apply one input (as a replay line, so it can be recorded) and
    /// schedule whatever the reply asks for.
    fn send_line(&mut self, line: Line) {
        if let Some(w) = &mut self.record {
            if writeln!(w, "{line}").and_then(|()| w.flush()).is_err() {
                self.record = None;
                self.fail("could not write the recording".into());
            }
        }
        let router = &mut self.router;
        self.session
            .apply(|chart| replay::apply(chart, router, &line));
        if self.session.take_redraw() {
            self.request_redraw();
        }
        self.sync_ime();
    }

    /// Turn the input method on while text has focus and keep its candidate
    /// window beside the caret.
    fn sync_ime(&mut self) {
        if let Some(g) = &self.gfx {
            let target = self.session.chart().text_target();
            let origin = Point(0., toolbar::HEIGHT);
            self.ime.sync(&g.window, target.as_ref(), origin);
        }
    }

    /// Dispatch one portable event and schedule whatever the reply asks for.
    fn send(&mut self, event: Event<'_>) {
        let ms = self.ms();
        let line = match event {
            Event::Click(at) => Line::Click(at, ms),
            Event::Key(k) => Line::Key(k.to_owned(), ms),
            Event::ModifiedKey { key, modifiers } => {
                Line::ModifiedKey(key.to_owned(), modifiers, ms)
            }
            Event::Zoom { anchor, factor } => Line::Zoom(anchor, factor, ms),
            Event::Pan { delta } => Line::Pan(delta, ms),
            Event::Scroll { delta } => Line::Scroll(delta, ms),
            Event::PanEnd { velocity } => Line::PanEnd(velocity, ms),
            _ => return,
        };
        self.send_line(line);
    }

    fn pointer(&mut self, sample: PointerSample) {
        let ms = self.ms();
        self.send_line(Line::Pointer(sample, ms));
    }

    fn control(&mut self, c: Control) {
        let ms = self.ms();
        self.send_line(Line::Control(c, ms));
    }

    /// Window logical point to the chart's view point (below the toolbar).
    fn view_point(&self, p: Point) -> Point {
        Point(p.0, p.1 - toolbar::HEIGHT)
    }

    fn set_view_bounds(&mut self) {
        let Some(g) = &self.gfx else { return };
        let size = g
            .window
            .inner_size()
            .to_logical::<f64>(g.window.scale_factor());
        let view = Rect(0., 0., size.width, (size.height - toolbar::HEIGHT).max(0.));
        self.router.set_bounds(view);
        self.session.set_view(view);
    }

    /// Keyboard shortcuts for the ink controls. Returns true if used.
    fn ink_key(&mut self, key: &str, ctrl: bool, shift: bool) -> bool {
        match crate::ink::shortcut(self.session.chart().ink(), key, ctrl, shift) {
            Some(c) => {
                self.control(c);
                true
            }
            None => false,
        }
    }

    /// The portable modifiers held now. The command key is Cmd on macOS
    /// and Ctrl elsewhere.
    fn modifiers(&self) -> Modifiers {
        Modifiers {
            shift: self.mods.shift_key(),
            alt: self.mods.alt_key(),
            command: if cfg!(target_os = "macos") {
                self.mods.super_key()
            } else {
                self.mods.control_key()
            },
        }
    }

    /// A key while the text card has focus. Named editing keys (and a
    /// space) are sent by name and repeat while held; a character is sent
    /// as typed (Shift already chose it); any held modifier other than
    /// Shift on a character, or any on a named key, makes it a
    /// [Event::ModifiedKey]. Typed characters come from the logical key, so
    /// keyboard layouts apply; composed text comes as [WindowEvent::Ime].
    fn text_key(&mut self, key: &Key, repeat: bool) {
        let m = self.modifiers();
        let name = match key {
            Key::Named(named) => match named {
                NamedKey::ArrowUp => "ArrowUp",
                NamedKey::ArrowDown => "ArrowDown",
                NamedKey::ArrowLeft => "ArrowLeft",
                NamedKey::ArrowRight => "ArrowRight",
                NamedKey::Home => "Home",
                NamedKey::End => "End",
                NamedKey::Backspace => "Backspace",
                NamedKey::Delete => "Delete",
                NamedKey::Enter => "Enter",
                NamedKey::Escape => "Escape",
                NamedKey::Space => " ",
                _ => return,
            },
            Key::Character(c) => {
                if repeat && !(m.command || m.alt) {
                    // A held letter types once (no auto-repeat of text).
                    return;
                }
                let m = Modifiers { shift: false, ..m };
                if m.any() {
                    let key = c.to_lowercase();
                    let modifiers = Modifiers {
                        shift: self.mods.shift_key(),
                        ..m
                    };
                    if !repeat {
                        self.send(Event::ModifiedKey {
                            key: &key,
                            modifiers,
                        });
                    }
                } else {
                    self.send(Event::Key(c.as_str()));
                }
                return;
            }
            _ => return,
        };
        if repeat && matches!(name, "Enter" | "Escape") {
            return;
        }
        if m.any() && name != " " {
            self.send(Event::ModifiedKey {
                key: name,
                modifiers: m,
            });
        } else {
            self.send(Event::Key(name));
        }
    }

    fn request_redraw(&self) {
        if let Some(g) = &self.gfx {
            g.window.request_redraw();
        }
    }

    fn logical(&self, p: PhysicalPosition<f64>) -> Point {
        let s = self.scale();
        Point(p.x / s, p.y / s)
    }

    fn resize_page(&mut self) {
        self.set_view_bounds();
        let Some(g) = &self.gfx else { return };
        let size = g
            .window
            .inner_size()
            .to_logical::<f64>(g.window.scale_factor());
        let width = self.page_width_for(size.width);
        if (width - self.session.chart().page_size().0).abs() > 0.5 {
            if let Err(e) = self.session.resize(&config(width), &self.book) {
                self.fail(format!("re-layout: {e}"));
            }
        }
    }

    // ---- smoke mode -----------------------------------------------------

    fn word(&self, text: &str) -> Option<Word> {
        self.session
            .chart()
            .words()
            .iter()
            .find(|w| w.text == text)
            .cloned()
    }

    fn word_view_point(&self, text: &str) -> Option<Point> {
        let r = self.word(text)?.rects.first().copied()?;
        Some(
            self.session
                .chart()
                .transform()
                .to_view(Point(r.0 + r.2 / 2., r.1 + r.3 / 2.)),
        )
    }

    /// Run frames at about 60 Hz until the view stops asking for them.
    fn run_frames(&mut self) -> Result<Duration, String> {
        let began = self.now();
        let mut guard = 0;
        while self.session.wants_frame() {
            std::thread::sleep(FRAME_PERIOD);
            let now = self.now();
            self.session.frame(now);
            self.session.take_redraw();
            self.paint();
            guard += 1;
            if guard > 300 {
                return Err("the fade never settled".into());
            }
        }
        Ok(self.now() - began)
    }

    fn click_word(&mut self, text: &str) -> Result<(), String> {
        let at = self
            .word_view_point(text)
            .ok_or_else(|| format!("word {text:?} not in the chart"))?;
        let reply = self.inject(Event::Click(at));
        if !reply.handled {
            return Err(format!("click on {text:?} was not handled"));
        }
        Ok(())
    }

    /// Dispatch one scripted event through the host's handlers and present
    /// the frame it asks for, recording the time from the injected event to
    /// the presented frame.
    fn inject(&mut self, event: Event<'_>) -> stavro_application::Reply {
        let began = Instant::now();
        let now = self.now();
        self.injected_at = now;
        let reply = self.session.input(event, now);
        self.session.take_redraw();
        self.paint();
        self.latency_us.push(began.elapsed().as_micros() as u64);
        reply
    }

    /// The recorded input sequence: select, zoom by key, deselect at the
    /// new position, pinch-style zoom with a fractional factor.
    fn script(&mut self) -> Result<(), String> {
        self.paint();
        self.click_word(PRINT_WORD)?;
        // The fade's own clock starts at the click's timestamp (`inject`
        // stamps `now` before the click's paint, which can be slow on a
        // cold renderer). Measure from that same instant, not from when
        // `run_frames` begins, or the cold first paint is left out.
        let clicked_at = self.injected_at;
        self.run_frames()?;
        let fade = self.now() - clicked_at;
        if fade < Duration::from_millis(190) {
            return Err(format!("selection fade ended after {fade:?}"));
        }
        if self.session.chart().selected_word().is_none() {
            return Err("the word is not selected after the fade".into());
        }
        self.inject(Event::Key("Z"));
        if self.session.chart().transform().scale != 1.25 {
            return Err("Z did not zoom to 125%".into());
        }
        self.click_word(PRINT_WORD)?;
        self.run_frames()?;
        if self.session.chart().selected_word().is_some() {
            return Err("the second click did not deselect".into());
        }
        let anchor = Point(252., 148.);
        let page = self.session.chart().transform().to_page(anchor);
        self.inject(Event::Zoom {
            anchor,
            factor: 1.125,
        });
        // The zoom eases over 200 ms (M3) about its own anchor.
        self.run_frames()?;
        let t = self.session.chart().transform();
        if (t.scale - 1.40625).abs() > 1e-9 {
            return Err(format!("pinch zoom ended at {}", t.scale));
        }
        let drift = t.to_view(page);
        if (drift.0 - anchor.0).hypot(drift.1 - anchor.1) > 1e-9 {
            return Err(format!("pinch zoom moved its anchor to {drift:?}"));
        }
        self.replay_fixtures()?;
        self.animate()?;
        self.navigate()?;
        self.images()?;
        self.nested()?;
        self.curl()?;
        self.text()?;
        self.print()?;
        self.renderer_parity()
    }

    /// One pointer sample through the host's capture rule, timed and
    /// presented like [Host::inject].
    fn route(&mut self, s: PointerSample) -> stavro_application::Reply {
        let began = Instant::now();
        let now = self.now();
        self.injected_at = now;
        let router = &mut self.router;
        let reply = self.session.apply(|c| router.route(c, s, now));
        self.session.take_redraw();
        self.paint();
        self.latency_us.push(began.elapsed().as_micros() as u64);
        reply
    }

    /// M8 on the real clock: 8 eases to the text card; a click between
    /// two characters places the caret there; arrows and Shift+Down move
    /// and extend it; a mouse drag selects across the wrapped lines of the
    /// right-to-left block; a typed letter re-lays out the paragraph and
    /// Cmd/Ctrl+Z restores it; Escape leaves the text. Each input is
    /// presented. Records frame times, input latency (first and steady)
    /// and memory. The card stays on screen for the idle seconds.
    fn text(&mut self) -> Result<(), String> {
        let check = |ok: bool, what: String| if ok { Ok(()) } else { Err(what) };
        self.inject(Event::Key("8"));
        self.run_frames()?;
        self.paint();
        let lat_from = self.latency_us.len();
        let mut frames: Vec<u64> = Vec::new();
        let chart = self.session.chart();
        check(chart.text_shown(), "8 did not show the text card".into())?;
        let probes = crate::text_check::probes(chart)?;
        let (target, click) = probes.click;
        let ((from, drag0), (to, drag1)) = (probes.drag_from, probes.drag_to);
        let card = chart.text().ok_or("no text card")?;
        let original = card.blocks[0].doc.text.clone();
        let mut timed =
            |h: &mut Self, f: &mut dyn FnMut(&mut Self) -> stavro_application::Reply| {
                let t = Instant::now();
                let r = f(h);
                frames.push(t.elapsed().as_micros() as u64);
                r
            };
        let mouse_at = |phase, p| mouse(phase, p).with_modifiers(Modifiers::NONE);
        // Click between two characters.
        timed(self, &mut |h| h.route(mouse_at(PointerPhase::Down, click)));
        timed(self, &mut |h| h.route(mouse_at(PointerPhase::Up, click)));
        let card = self.session.chart().text().ok_or("no text card")?;
        check(
            card.focus == Some(0)
                && card.caret.offset == target.offset
                && card.selection().is_empty(),
            format!(
                "the click placed {:?} in block {:?}, not {target:?}",
                card.caret, card.focus
            ),
        )?;
        for _ in 0..3 {
            timed(self, &mut |h| h.inject(Event::Key("ArrowRight")));
        }
        timed(self, &mut |h| {
            h.inject(Event::ModifiedKey {
                key: "ArrowDown",
                modifiers: Modifiers::SHIFT,
            })
        });
        let card = self.session.chart().text().ok_or("no text card")?;
        check(
            card.caret.offset > target.offset && !card.selection().is_empty(),
            "Shift+ArrowDown did not extend the selection".into(),
        )?;
        // Drag across the right-to-left block's wrapped lines, ~60 Hz.
        timed(self, &mut |h| h.route(mouse_at(PointerPhase::Down, drag0)));
        let steps = 12;
        for i in 1..=steps {
            std::thread::sleep(FRAME_PERIOD);
            let f = i as f64 / steps as f64;
            let p = Point(
                drag0.0 + f * (drag1.0 - drag0.0),
                drag0.1 + f * (drag1.1 - drag0.1),
            );
            let phase = if i == steps {
                PointerPhase::Up
            } else {
                PointerPhase::Move
            };
            timed(self, &mut |h| h.route(mouse_at(phase, p)));
        }
        let card = self.session.chart().text().ok_or("no text card")?;
        let sel = card.selection();
        let rows = {
            let mut tops: Vec<i64> = card
                .selection_boxes()
                .iter()
                .map(|r| (r.1 * 64.).round() as i64)
                .collect();
            tops.dedup();
            tops.len()
        };
        check(
            card.focus == Some(1)
                && sel == (from.offset.min(to.offset)..from.offset.max(to.offset))
                && rows >= 3,
            format!("the drag selected {sel:?} on {rows} row(s), not {from:?}..{to:?}"),
        )?;
        // Type into block 0, then undo.
        timed(self, &mut |h| h.route(mouse_at(PointerPhase::Down, click)));
        timed(self, &mut |h| h.route(mouse_at(PointerPhase::Up, click)));
        let layouts = self.session.chart().text().ok_or("no text card")?.layouts;
        timed(self, &mut |h| h.inject(Event::Key("x")));
        let card = self.session.chart().text().ok_or("no text card")?;
        check(
            card.blocks[0].doc.text.len() == original.len() + 1 && card.layouts == layouts + 1,
            "typing x did not insert and re-lay out once".into(),
        )?;
        timed(self, &mut |h| {
            h.inject(Event::ModifiedKey {
                key: "z",
                modifiers: Modifiers {
                    shift: false,
                    alt: false,
                    command: true,
                },
            })
        });
        let card = self.session.chart().text().ok_or("no text card")?;
        check(
            card.blocks[0].doc.text == original,
            "undo did not restore the text".into(),
        )?;
        timed(self, &mut |h| h.inject(Event::Key("Escape")));
        check(
            !self.session.chart().text_focused(),
            "Escape did not leave the text".into(),
        )?;
        frames.extend(self.frames_until_rest("the text segment")?);
        frames.sort_unstable();
        let ms = |v: &[u64], i: usize| v.get(i).map_or(0., |&u| u as f64 / 1000.);
        let n = frames.len();
        let first = ms(&self.latency_us, lat_from);
        let mut steady = self
            .latency_us
            .get(lat_from + 1..)
            .unwrap_or_default()
            .to_vec();
        steady.sort_unstable();
        let m = steady.len();
        let rss = memory_stats::memory_stats().map(|m| m.physical_mem as f64 / 1_048_576.);
        self.text = Some(format!(
            "{{\"text\": {{\"click_caret\": {}, \"drag_selection\": [{}, {}], \"drag_rows\": {rows}, \"typed_and_undone\": true, \"frame_ms\": {{\"frames\": {n}, \"min\": {:.2}, \"median\": {:.2}, \"p95\": {:.2}, \"max\": {:.2}}}, \"input_latency_ms\": {{\"first\": {first:.2}, \"steady\": {{\"samples\": {m}, \"min\": {:.2}, \"median\": {:.2}, \"max\": {:.2}}}}}, \"rss_mb\": {}}}}}",
            target.offset,
            sel.start,
            sel.end,
            ms(&frames, 0),
            ms(&frames, n / 2),
            ms(&frames, n.saturating_sub(1) * 95 / 100),
            ms(&frames, n.saturating_sub(1)),
            ms(&steady, 0),
            ms(&steady, m / 2),
            ms(&steady, m.saturating_sub(1)),
            rss.map_or("null".into(), |m| format!("{m:.1}")),
        ));
        Ok(())
    }

    /// M9 on the real clock: 9 eases to the page card; Ctrl/Cmd+P opens
    /// the print preview at actual size; + and - zoom about the centre, a
    /// fractional pinch keeps its anchor, a pan moves the sheet, 0 resets;
    /// P is the preview's (no ink tool change); A switches to A4 and back;
    /// Escape closes; Ctrl/Cmd+P twice opens and closes. Each input is
    /// presented. Then the page is exported in this process (Letter PDF and
    /// 300 dpi PNG). Records frame times, input latency (first and steady),
    /// export times and memory. The page card stays for the idle seconds.
    fn print(&mut self) -> Result<(), String> {
        let check = |ok: bool, what: &str| if ok { Ok(()) } else { Err(what.to_owned()) };
        let cmd_p = Event::ModifiedKey {
            key: "p",
            modifiers: Modifiers {
                shift: false,
                alt: false,
                command: true,
            },
        };
        self.inject(Event::Key("9"));
        self.run_frames()?;
        self.paint();
        check(
            self.session.chart().page_shown(),
            "9 did not show the page card",
        )?;
        let lat_from = self.latency_us.len();
        let mut frames: Vec<u64> = Vec::new();
        let mut timed = |h: &mut Self, e: Event<'_>| {
            let t = Instant::now();
            let r = h.inject(e);
            frames.push(t.elapsed().as_micros() as u64);
            r
        };
        timed(self, cmd_p);
        let zoom = |h: &Self| h.session.chart().preview().map(|p| p.zoom);
        check(
            zoom(self) == Some(1.),
            "Ctrl/Cmd+P did not open the preview at actual size",
        )?;
        timed(self, Event::Key("+"));
        check(
            zoom(self) == Some(crate::page::PREVIEW_STEP),
            "+ did not zoom the preview",
        )?;
        timed(self, Event::Key("-"));
        let anchor = Point(420., 360.);
        timed(
            self,
            Event::Zoom {
                anchor,
                factor: 1.0625,
            },
        );
        timed(
            self,
            Event::Pan {
                delta: Point(-30., -45.),
            },
        );
        timed(self, Event::Key("0"));
        check(zoom(self) == Some(1.), "0 did not reset the preview")?;
        let tool = self.session.chart().ink().tool;
        timed(self, Event::Key("p"));
        check(
            self.session.chart().ink().tool == tool,
            "P in the preview changed the ink tool",
        )?;
        let paper = |h: &Self| h.session.chart().page().map(|p| p.paper());
        timed(self, Event::Key("a"));
        check(
            paper(self) == Some(crate::page::Paper::A4),
            "A did not switch the preview to A4",
        )?;
        timed(self, Event::Key("a"));
        timed(self, Event::Key("Escape"));
        check(
            self.session.chart().preview().is_none(),
            "Escape did not close the preview",
        )?;
        timed(self, cmd_p);
        timed(self, cmd_p);
        check(
            self.session.chart().preview().is_none()
                && paper(self) == Some(crate::page::Paper::Letter),
            "Ctrl/Cmd+P twice did not leave the preview closed on Letter",
        )?;
        frames.extend(self.frames_until_rest("the print segment")?);
        // Export in this process, as the window's own exports would.
        let page = crate::print_check::page(crate::page::Paper::Letter, &self.book)?;
        let t = Instant::now();
        let pdf = crate::print_check::page_pdf(&page, &self.book)?;
        let pdf_ms = t.elapsed().as_secs_f64() * 1000.;
        let t = Instant::now();
        let png = crate::print_check::page_png(&page, 300., &self.book)?;
        let png_ms = t.elapsed().as_secs_f64() * 1000.;
        frames.sort_unstable();
        let ms = |v: &[u64], i: usize| v.get(i).map_or(0., |&u| u as f64 / 1000.);
        let n = frames.len();
        let first = ms(&self.latency_us, lat_from);
        let mut steady = self
            .latency_us
            .get(lat_from + 1..)
            .unwrap_or_default()
            .to_vec();
        steady.sort_unstable();
        let m = steady.len();
        let rss = memory_stats::memory_stats().map(|m| m.physical_mem as f64 / 1_048_576.);
        self.print = Some(format!(
            "{{\"print\": {{\"preview\": \"opened at 100%, + - pinch pan 0, A4 and back, Escape, Cmd/Ctrl+P twice\", \"export_ms\": {{\"letter_pdf\": {pdf_ms:.1}, \"letter_png_300dpi\": {png_ms:.1}}}, \"export_bytes\": {{\"letter_pdf\": {}, \"letter_png_300dpi\": {}}}, \"frame_ms\": {{\"frames\": {n}, \"min\": {:.2}, \"median\": {:.2}, \"p95\": {:.2}, \"max\": {:.2}}}, \"input_latency_ms\": {{\"first\": {first:.2}, \"steady\": {{\"samples\": {m}, \"min\": {:.2}, \"median\": {:.2}, \"max\": {:.2}}}}}, \"rss_mb\": {}}}}}",
            pdf.bytes.len(),
            png.bytes.len(),
            ms(&frames, 0),
            ms(&frames, n / 2),
            ms(&frames, n.saturating_sub(1) * 95 / 100),
            ms(&frames, n.saturating_sub(1)),
            ms(&steady, 0),
            ms(&steady, m / 2),
            ms(&steady, m.saturating_sub(1)),
            rss.map_or("null".into(), |m| format!("{m:.1}")),
        ));
        Ok(())
    }

    /// Frames until the session rests, at about 60 Hz on the real clock;
    /// returns each frame's time (handler, raster, present) in us.
    fn frames_until_rest(&mut self, what: &str) -> Result<Vec<u64>, String> {
        let mut frames = Vec::new();
        while self.session.wants_frame() {
            std::thread::sleep(FRAME_PERIOD);
            let now = self.now();
            let t = Instant::now();
            self.session.frame(now);
            self.session.take_redraw();
            self.paint();
            frames.push(t.elapsed().as_micros() as u64);
            if frames.len() > 300 {
                return Err(format!("{what} never settled"));
            }
        }
        Ok(frames)
    }

    /// M7 on the real clock: K eases to the book; the right page is
    /// grabbed at its edge and dragged over the spine at about 60 Hz, each
    /// sample presented, and released; the turn completes. A turns it back
    /// as an animation. No page is re-rendered and no surface allocated
    /// during either turn. Records frame times and the segment's input
    /// latency (first and steady). The book stays on screen for the idle
    /// seconds that follow (0 frames may be asked for).
    fn curl(&mut self) -> Result<(), String> {
        use crate::board::PAGE;
        let check = |ok: bool, what: String| if ok { Ok(()) } else { Err(what) };
        self.inject(Event::Key("k"));
        self.run_frames()?;
        // Warm the caches at rest before the measured turn.
        self.paint();
        let lat_from = self.latency_us.len();
        let chart = self.session.chart();
        check(chart.book_shown(), "K did not show the book".into())?;
        let card = chart.book().ok_or("no book")?;
        let to_view = card.placement().to_parent.then(chart.book_to_view());
        let before = card.counters();
        let pool = self.offscreen.stats();
        let ptr = |id: u64, phase: PointerPhase, p: Point| {
            PointerSample::new(PointerId(id), PointerKind::Mouse, phase, to_view.apply(p))
        };
        let grab = Point(PAGE.0 - 8., PAGE.1 * 0.7);
        let r = self.inject(Event::Pointer(ptr(71, PointerPhase::Down, grab)));
        check(r.capture, "the page edge did not grab".into())?;
        let mut frames: Vec<u64> = Vec::new();
        let steps = 24;
        for i in 1..=steps {
            std::thread::sleep(FRAME_PERIOD);
            let f = i as f64 / steps as f64;
            let p = Point(grab.0 - f * 1.5 * PAGE.0, grab.1 - f * 40.);
            let phase = if i == steps {
                PointerPhase::Up
            } else {
                PointerPhase::Move
            };
            let t = Instant::now();
            self.inject(Event::Pointer(ptr(71, phase, p)));
            frames.push(t.elapsed().as_micros() as u64);
        }
        frames.extend(self.frames_until_rest("the page turn")?);
        let card = self.session.chart().book().ok_or("no book")?;
        let turned = card.counters();
        check(
            card.book.current() == 1 && turned.completed == before.completed + 1,
            format!(
                "the drag did not turn the page (page {})",
                card.book.current()
            ),
        )?;
        if !self.inject(Event::Key("a")).handled {
            return Err("the book ignored A".into());
        }
        frames.extend(self.frames_until_rest("the turn back")?);
        let card = self.session.chart().book().ok_or("no book")?;
        let back = card.counters();
        let moved = self.offscreen.stats();
        check(
            card.book.current() == 0 && back.completed == before.completed + 2,
            "A did not turn the page back".into(),
        )?;
        check(
            back.renders == before.renders
                && back.refreshes == before.refreshes
                && moved.renders == pool.renders
                && moved.surfaces_created == pool.surfaces_created,
            format!("the turns re-rendered pages: {before:?} -> {back:?}"),
        )?;
        let meshes = back.mesh_draws - before.mesh_draws;
        check(meshes > 0, "no meshes drawn".into())?;
        frames.sort_unstable();
        let ms = |v: &[u64], i: usize| v.get(i).map_or(0., |&u| u as f64 / 1000.);
        let n = frames.len();
        let first = ms(&self.latency_us, lat_from);
        let mut steady = self
            .latency_us
            .get(lat_from + 1..)
            .unwrap_or_default()
            .to_vec();
        steady.sort_unstable();
        let m = steady.len();
        let rss = memory_stats::memory_stats().map(|m| m.physical_mem as f64 / 1_048_576.);
        self.curl = Some(format!(
            "{{\"curl\": {{\"turns\": 2, \"page_after\": 0, \"mesh_draws\": {meshes}, \"page_renders_while_turning\": 0, \"offscreen_renders_while_turning\": 0, \"surfaces_created_while_turning\": 0, \"frame_ms\": {{\"frames\": {n}, \"min\": {:.2}, \"median\": {:.2}, \"p95\": {:.2}, \"max\": {:.2}}}, \"input_latency_ms\": {{\"first\": {first:.2}, \"steady\": {{\"samples\": {m}, \"min\": {:.2}, \"median\": {:.2}, \"max\": {:.2}}}}}, \"rss_mb\": {}}}}}",
            ms(&frames, 0),
            ms(&frames, n / 2),
            ms(&frames, n.saturating_sub(1) * 95 / 100),
            ms(&frames, n.saturating_sub(1)),
            ms(&steady, 0),
            ms(&steady, m / 2),
            ms(&steady, m.saturating_sub(1)),
            rss.map_or("null".into(), |m| format!("{m:.1}")),
        ));
        Ok(())
    }

    /// M6 on the real clock: D eases to the desk of nested views; a stroke
    /// on the drawing (pointer Down, moves, Up, each presented) refreshes
    /// only the drawing's cache; F slides the page 48 units over 400 ms
    /// with frames at about 60 Hz, re-rendering no child and allocating no
    /// surface; a drag captured by the drawing that leaves it reaches no
    /// other child and ends cleanly when cancelled. Records frame times and
    /// the segment's input latency (first and steady). The desk stays on
    /// screen for the idle seconds that follow.
    fn nested(&mut self) -> Result<(), String> {
        use crate::desk::{Kid, SLIDE};
        let check = |ok: bool, what: String| if ok { Ok(()) } else { Err(what) };
        let lat_from = self.latency_us.len();
        self.inject(Event::Key("d"));
        self.run_frames()?;
        let chart = self.session.chart();
        let desk = chart.desk().ok_or("no desk")?;
        check(chart.desk_shown(), "D did not show the desk".into())?;
        // A point of a child in view units.
        let at = |c: &FixtureChart, k: Kid, p: Point| -> Point {
            let d = c.desk().expect("desk");
            c.desk_to_view()
                .apply(d.placement_in_card(k).to_parent.apply(p))
        };
        let start = at(chart, Kid::Pad, Point(40., 60.));
        let unit = chart.desk_placement().1 * chart.viewport().transform().scale;
        let before = desk.counters();
        let pool = self.offscreen.stats();
        let ptr = |id: u64, phase: PointerPhase, p: Point| {
            PointerSample::new(PointerId(id), PointerKind::Mouse, phase, p)
        };
        self.inject(Event::Pointer(ptr(61, PointerPhase::Down, start)));
        let mut p = start;
        for _ in 0..6 {
            p = Point(p.0 + 12. * unit, p.1 + 9. * unit);
            self.inject(Event::Pointer(ptr(61, PointerPhase::Move, p)));
        }
        self.inject(Event::Pointer(ptr(61, PointerPhase::Up, p)));
        let desk = self.session.chart().desk().ok_or("no desk")?;
        let stroked = desk.counters();
        let d = |a: [u64; 3], b: [u64; 3]| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let stroke_refreshes = d(before.refreshes, stroked.refreshes);
        check(
            desk.kids.pad.strokes().len() == 1
                && stroke_refreshes[0] == 0
                && stroke_refreshes[1] >= 1
                && stroke_refreshes[2] == 0
                && self.offscreen.stats().surfaces_created == pool.surfaces_created,
            format!("the stroke refreshed {stroke_refreshes:?} (chart, drawing, preview)"),
        )?;
        let pool = self.offscreen.stats();
        let mut frames: Vec<u64> = Vec::new();
        if !self.inject(Event::Key("f")).handled {
            return Err("the desk ignored F".into());
        }
        let mut guard = 0;
        while self.session.wants_frame() {
            std::thread::sleep(FRAME_PERIOD);
            let now = self.now();
            let t = Instant::now();
            self.session.frame(now);
            self.session.take_redraw();
            self.paint();
            frames.push(t.elapsed().as_micros() as u64);
            guard += 1;
            if guard > 300 {
                return Err("the desk slide never settled".into());
            }
        }
        let desk = self.session.chart().desk().ok_or("no desk")?;
        let slid = desk.counters();
        let moved = self.offscreen.stats();
        check(
            desk.slide() == SLIDE,
            format!("the desk slid to {}", desk.slide()),
        )?;
        check(
            slid.refreshes == stroked.refreshes
                && slid.layouts == stroked.layouts
                && moved.renders == pool.renders
                && moved.surfaces_created == pool.surfaces_created,
            format!("the slide repainted cached children: {stroked:?} -> {slid:?}"),
        )?;
        let cached_draws = slid.cached_draws - stroked.cached_draws;
        // A drag the drawing captures, carried over the chart, cancelled.
        let chart = self.session.chart();
        let from = at(chart, Kid::Pad, Point(20., 150.));
        let over = at(chart, Kid::Chart, Point(150., 150.));
        let pane = chart
            .desk()
            .ok_or("no desk")?
            .kids
            .chart
            .viewport()
            .target();
        self.inject(Event::Pointer(ptr(62, PointerPhase::Down, from)));
        self.inject(Event::Pointer(ptr(62, PointerPhase::Move, over)));
        let held = self
            .session
            .chart()
            .desk()
            .ok_or("no desk")?
            .captures()
            .to_vec();
        self.inject(Event::Pointer(ptr(62, PointerPhase::Cancel, over)));
        let desk = self.session.chart().desk().ok_or("no desk")?;
        check(
            held.len() == 1 && held[0].1 == Kid::Pad,
            format!("the drag was held by {held:?}"),
        )?;
        check(
            desk.captures().is_empty()
                && desk.kids.pad.open().is_none()
                && desk.kids.pad.strokes().len() == 1
                && desk.kids.chart.viewport().target() == pane,
            "the cancelled drag did not end cleanly".into(),
        )?;
        frames.sort_unstable();
        let ms = |v: &[u64], i: usize| v.get(i).map_or(0., |&u| u as f64 / 1000.);
        let n = frames.len();
        let first = ms(&self.latency_us, lat_from);
        let mut steady = self
            .latency_us
            .get(lat_from + 1..)
            .unwrap_or_default()
            .to_vec();
        steady.sort_unstable();
        let m = steady.len();
        self.nested = Some(format!(
            "{{\"nested\": {{\"stroke_refreshed\": {{\"chart\": {}, \"pad\": {}, \"preview\": {}}}, \"slide_frames\": {n}, \"cached_draws\": {cached_draws}, \"refreshes_while_moving\": 0, \"offscreen_renders_while_moving\": {}, \"surfaces_created_while_moving\": {}, \"capture\": {{\"held_by\": \"pad\", \"captures_after_cancel\": 0}}, \"frame_ms\": {{\"frames\": {n}, \"min\": {:.2}, \"median\": {:.2}, \"p95\": {:.2}, \"max\": {:.2}}}, \"input_latency_ms\": {{\"first\": {first:.2}, \"steady\": {{\"samples\": {m}, \"min\": {:.2}, \"median\": {:.2}, \"max\": {:.2}}}}}}}}}",
            stroke_refreshes[0],
            stroke_refreshes[1],
            stroke_refreshes[2],
            moved.renders - pool.renders,
            moved.surfaces_created - pool.surfaces_created,
            ms(&frames, 0),
            ms(&frames, n / 2),
            ms(&frames, n.saturating_sub(1) * 95 / 100),
            ms(&frames, n.saturating_sub(1)),
            ms(&steady, 0),
            ms(&steady, m / 2),
            ms(&steady, m.saturating_sub(1)),
        ));
        Ok(())
    }

    /// M5 on the real clock: G then J ease to the image board; Y slides the
    /// cached page 168 units over 400 ms with frames at about 60 Hz while
    /// the view asks; W edits the annotation. Checks that the slide ran no
    /// text layout, rendered no page or annotation and allocated no
    /// surface, that the edit refreshed only the annotation into its own
    /// recycled surface; records frame times. The board stays on screen for
    /// the idle seconds that follow.
    fn images(&mut self) -> Result<(), String> {
        let check = |ok: bool, what: String| if ok { Ok(()) } else { Err(what) };
        self.inject(Event::Key("g"));
        self.run_frames()?;
        self.inject(Event::Key("j"));
        self.run_frames()?;
        let board = self.session.chart().board().ok_or("no image board")?;
        let before = board.counters();
        let pool = self.offscreen_stats();
        check(
            board.caches().0.is_some() && board.caches().1.is_some(),
            "the board's caches were not rendered".into(),
        )?;
        let mut frames: Vec<u64> = Vec::new();
        if !self.inject(Event::Key("y")).handled {
            return Err("the board ignored Y".into());
        }
        let mut guard = 0;
        while self.session.wants_frame() {
            std::thread::sleep(FRAME_PERIOD);
            let now = self.now();
            let t = Instant::now();
            self.session.frame(now);
            self.session.take_redraw();
            self.paint();
            frames.push(t.elapsed().as_micros() as u64);
            guard += 1;
            if guard > 300 {
                return Err("the slide never settled".into());
            }
        }
        let board = self.session.chart().board().ok_or("no image board")?;
        let after = board.counters();
        let moved = self.offscreen_stats();
        check(
            board.slide() == crate::board::SLIDE,
            format!("the page slid to {}", board.slide()),
        )?;
        check(
            after.layouts == before.layouts
                && after.page_renders == before.page_renders
                && after.annotation_renders == before.annotation_renders
                && moved.renders == pool.renders
                && moved.surfaces_created == pool.surfaces_created,
            format!("the slide repainted cached content: {before:?} -> {after:?}, {pool:?} -> {moved:?}"),
        )?;
        let cached_draws = after.cached_draws - before.cached_draws;
        check(
            cached_draws as usize > frames.len(),
            format!("{cached_draws} cached draws for {} frames", frames.len()),
        )?;
        self.inject(Event::Key("w"));
        self.run_frames()?;
        let edited = self
            .session
            .chart()
            .board()
            .ok_or("no image board")?
            .counters();
        let pool_edit = self.offscreen_stats();
        check(
            edited.annotation_refreshes == after.annotation_refreshes + 1
                && edited.page_refreshes == after.page_refreshes
                && pool_edit.surfaces_created == moved.surfaces_created
                && pool_edit.surfaces_reused == moved.surfaces_reused + 1,
            format!("the edit refreshed {after:?} -> {edited:?}, {moved:?} -> {pool_edit:?}"),
        )?;
        frames.sort_unstable();
        let ms = |i: usize| frames.get(i).map_or(0., |&u| u as f64 / 1000.);
        let n = frames.len();
        self.images = Some(format!(
            "{{\"images\": {{\"slide_frames\": {n}, \"cached_draws\": {cached_draws}, \"layouts_while_moving\": {}, \"page_renders_while_moving\": {}, \"offscreen_renders_while_moving\": {}, \"surfaces_created_while_moving\": {}, \"edit_refreshed\": {{\"page\": false, \"annotation\": true}}, \"offscreen\": {{\"renders\": {}, \"surfaces_created\": {}, \"surfaces_reused\": {}, \"live_surfaces\": {}}}, \"cache_scale\": {}, \"frame_ms\": {{\"frames\": {n}, \"min\": {:.2}, \"median\": {:.2}, \"p95\": {:.2}, \"max\": {:.2}}}}}}}",
            after.layouts - before.layouts,
            after.page_renders - before.page_renders,
            moved.renders - pool.renders,
            moved.surfaces_created - pool.surfaces_created,
            pool_edit.renders,
            pool_edit.surfaces_created,
            pool_edit.surfaces_reused,
            pool_edit.live_surfaces,
            self.session.chart().board().map_or(0., |b| b.cache_scale()),
            ms(0),
            ms(n / 2),
            ms(n.saturating_sub(1) * 95 / 100),
            ms(n.saturating_sub(1)),
        ));
        Ok(())
    }

    /// M3 on the real clock: back home with `0`, then five 10% zoom samples
    /// 50 ms apart about one cursor, then three arrow-key scrolls, each
    /// eased over 200 ms, with frames at about 60 Hz only while the view
    /// asks. Checks the exact 1.1^5 product, that the document point under
    /// the cursor stays put, that the view settles on the first frame at or
    /// after 200 ms past the last sample, and the scroll distance; records
    /// per-frame times and input latency.
    fn navigate(&mut self) -> Result<(), String> {
        let check = |ok: bool, what: String| if ok { Ok(()) } else { Err(what) };
        self.inject(Event::Key("0"));
        self.run_frames()?;
        let home = self.session.chart().transform();
        check(
            home.scale == 1. && home.offset == crate::interact::ORIGIN,
            format!("0 did not return home: {home:?}"),
        )?;
        let cursor = self.word_view_point(PRINT_WORD).ok_or("no print word")?;
        let page = home.to_page(cursor);
        let mut frames: Vec<u64> = Vec::new();
        let mut intervals: Vec<u64> = Vec::new();
        let mut worst_drift: f64 = 0.;
        let mut last_frame: Option<Duration> = None;
        let mut before_settle = Duration::ZERO;
        let mut last_sample = Duration::ZERO;
        let began = self.now();
        let mut samples = 0u32;
        let mut keys = 0u32;
        let mut zoomed: Option<Duration> = None;
        let mut zoom_rested: Option<Duration> = None;
        loop {
            while samples < 5 && self.now() - began >= Duration::from_millis(50) * samples {
                self.inject(Event::Zoom {
                    anchor: cursor,
                    factor: 1.1,
                });
                last_sample = self.injected_at;
                samples += 1;
            }
            if samples == 5 && zoomed.is_none() && !self.session.wants_frame() {
                let settled_at = last_frame.ok_or("no zoom frames")?;
                let due = last_sample + crate::interact::EASE;
                check(
                    settled_at >= due && before_settle < due,
                    format!(
                        "zoom settled at {settled_at:?}, not the first frame at or after {due:?}"
                    ),
                )?;
                // The rest time is the last step's completion: exactly
                // 200 ms after the last sample's own time.
                let rested = self.session.chart().nav_counts().rested_at;
                check(
                    rested == Some(due),
                    format!("zoom came to rest at {rested:?}, not exactly {due:?}"),
                )?;
                zoomed = Some(settled_at - last_sample);
                zoom_rested = rested.map(|r| r - last_sample);
                let t = self.session.chart().transform();
                check(
                    t.scale == 1.1 * 1.1 * 1.1 * 1.1 * 1.1,
                    format!("five 10% zooms ended at {}", t.scale),
                )?;
                // Then three arrow-key scrolls 30 ms apart.
                for _ in 0..3 {
                    self.inject(Event::Key("ArrowDown"));
                    keys += 1;
                    std::thread::sleep(Duration::from_millis(30));
                }
                last_sample = self.now();
            }
            if keys == 3 && !self.session.wants_frame() {
                break;
            }
            if frames.len() > 600 {
                return Err("the viewport never settled".into());
            }
            std::thread::sleep(FRAME_PERIOD);
            if !self.session.wants_frame() {
                continue;
            }
            let now = self.now();
            if let Some(prev) = last_frame {
                intervals.push((now - prev).as_micros() as u64);
                before_settle = prev;
            }
            last_frame = Some(now);
            let t = Instant::now();
            self.session.frame(now);
            self.session.take_redraw();
            self.paint();
            frames.push(t.elapsed().as_micros() as u64);
            if keys == 0 {
                let v = self.session.chart().transform().to_view(page);
                worst_drift = worst_drift.max((v.0 - cursor.0).hypot(v.1 - cursor.1));
            }
        }
        let t = self.session.chart().transform();
        let scale = 1.1 * 1.1 * 1.1 * 1.1 * 1.1;
        check(
            t.scale == scale,
            format!("scrolling changed the scale to {}", t.scale),
        )?;
        let below = t.to_view(page);
        let scrolled = cursor.1 - below.1;
        check(
            (scrolled - 3. * crate::interact::SCROLL_STEP).abs() < 1e-9
                && (below.0 - cursor.0).abs() < 1e-9,
            format!("three arrow scrolls moved the page by {scrolled}, not 120"),
        )?;
        check(
            worst_drift < 1e-9,
            format!("the cursor's document point drifted {worst_drift} during the zoom"),
        )?;
        let stats = |v: &mut Vec<u64>| {
            v.sort_unstable();
            let ms = |i: usize| v.get(i).map_or(0., |&u| u as f64 / 1000.);
            let n = v.len();
            format!(
                "{{\"frames\": {n}, \"min\": {:.2}, \"median\": {:.2}, \"p95\": {:.2}, \"max\": {:.2}}}",
                ms(0),
                ms(n / 2),
                ms(n.saturating_sub(1) * 95 / 100),
                ms(n.saturating_sub(1))
            )
        };
        self.navigation = Some(format!(
            "{{\"navigation\": {{\"zoom_samples\": 5, \"scale\": {}, \"anchor_drift\": {worst_drift:e}, \"zoom_rest_after_last_ms\": {:.3}, \"zoom_visible_after_last_ms\": {:.1}, \"scrolls\": 3, \"scrolled\": {scrolled}, \"frame_ms\": {}, \"frame_interval_ms\": {}}}}}",
            t.scale,
            zoom_rested.unwrap_or_default().as_secs_f64() * 1000.,
            zoomed.unwrap_or_default().as_secs_f64() * 1000.,
            stats(&mut frames),
            stats(&mut intervals),
        ));
        Ok(())
    }

    /// M2 on the real clock: five +100 moves of the motion tile (M) 50 ms
    /// apart, each 200 ms, with frames at about 60 Hz only while the view
    /// asks. Checks the exact +500 sum, that the tile settles on the first
    /// frame at or after the last finish time, that finished contributions
    /// were folded and freed and completion fired five times; records the
    /// per-frame times.
    fn animate(&mut self) -> Result<(), String> {
        let motion = self.session.chart().motion();
        let start = motion.settled_position().0;
        let done = motion.completions().finished;
        let began = self.now();
        let mut presses = 0u32;
        let mut frames: Vec<u64> = Vec::new();
        let mut intervals: Vec<u64> = Vec::new();
        let mut last_frame: Option<Duration> = None;
        let mut before_settle = Duration::ZERO;
        loop {
            while presses < 5 && self.now() - began >= Duration::from_millis(50) * presses {
                if !self.inject(Event::Key("m")).handled {
                    return Err("the motion tile ignored M".into());
                }
                presses += 1;
            }
            if presses == 5 && !self.session.wants_frame() {
                break;
            }
            if frames.len() > 600 {
                return Err("the motion tile never settled".into());
            }
            std::thread::sleep(FRAME_PERIOD);
            if !self.session.wants_frame() {
                continue;
            }
            let now = self.now();
            if let Some(prev) = last_frame {
                intervals.push((now - prev).as_micros() as u64);
                before_settle = prev;
            }
            last_frame = Some(now);
            let t = Instant::now();
            self.session.frame(now);
            self.session.take_redraw();
            self.paint();
            frames.push(t.elapsed().as_micros() as u64);
        }
        let motion = self.session.chart().motion();
        let moved = motion.position().0 - start;
        let end = motion.last_end().ok_or("no motion finish time")?;
        let settled_at = last_frame.ok_or("no animation frames")?;
        let check = |ok: bool, what: String| if ok { Ok(()) } else { Err(what) };
        check(
            moved == 500.,
            format!("five +100 moves summed to {moved}, not 500"),
        )?;
        check(
            motion.settled_position().0 == motion.position().0,
            "the presented position is not the settled one".into(),
        )?;
        check(
            settled_at >= end && before_settle < end,
            format!("settled at {settled_at:?}, not the first frame at or after {end:?}"),
        )?;
        check(
            motion.active() == 0 && motion.capacity() == 0,
            format!(
                "{} contributions left, capacity {}",
                motion.active(),
                motion.capacity()
            ),
        )?;
        let fired = motion.completions().finished - done;
        check(fired == 5, format!("{fired} completions, expected 5"))?;
        let stats = |v: &mut Vec<u64>| {
            v.sort_unstable();
            let ms = |i: usize| v.get(i).map_or(0., |&u| u as f64 / 1000.);
            let n = v.len();
            format!(
                "{{\"frames\": {n}, \"min\": {:.2}, \"median\": {:.2}, \"p95\": {:.2}, \"max\": {:.2}}}",
                ms(0),
                ms(n / 2),
                ms(n.saturating_sub(1) * 95 / 100),
                ms(n.saturating_sub(1))
            )
        };
        self.animation = Some(format!(
            "{{\"animation\": {{\"moves\": 5, \"sum\": {moved}, \"settle_ms\": {:.1}, \"finish_ms\": {:.1}, \"completions\": {fired}, \"frame_ms\": {}, \"frame_interval_ms\": {}}}}}",
            (settled_at - began).as_secs_f64() * 1000.,
            (end.saturating_sub(began)).as_secs_f64() * 1000.,
            stats(&mut frames),
            stats(&mut intervals),
        ));
        Ok(())
    }

    /// Replay every bundled ink fixture through this host's own pointer
    /// path (router, view, paint, present) on a fresh chart laid out as the
    /// fixtures expect, one present per 16 ms frame of samples. Records the
    /// time from a frame's first sample to its presented frame, and checks
    /// the ink against the fixture's expected file.
    fn replay_fixtures(&mut self) -> Result<(), String> {
        let saved = (self.router.clone(), self.mouse_down);
        self.repaint_in_part(true)?;
        let m0 = Session::new(&config(replay::PAGE_WIDTH), &self.book)
            .map_err(|e| format!("chart: {e}"))?;
        let m0 = std::mem::replace(&mut self.session, m0);
        for (name, script, expected) in replay::FIXTURES {
            self.session = Session::new(&config(replay::PAGE_WIDTH), &self.book)
                .map_err(|e| format!("chart: {e}"))?;
            let view = Rect(0., 0., replay::VIEW.0, replay::VIEW.1);
            self.session.set_view(view);
            self.router = PointerRouter::new(view);
            let lines = replay::parse_script(script).map_err(|e| format!("{name}: {e}"))?;
            let mut i = 0;
            while i < lines.len() {
                let frame = lines[i].ms().map_or(0., |ms| (ms / 16.).floor());
                let began = Instant::now();
                while i < lines.len() && lines[i].ms().map_or(0., |ms| (ms / 16.).floor()) == frame
                {
                    let router = &mut self.router;
                    let line = &lines[i];
                    self.session
                        .apply(|chart| replay::apply(chart, router, line));
                    i += 1;
                }
                if self.session.take_redraw() {
                    self.paint();
                    self.ink_latency_us.push(began.elapsed().as_micros() as u64);
                }
                // Frames come only from the script's own `frame` lines, on
                // its clock: a wall-clock frame here would jump any running
                // animation to the end and change what the fixture compares.
            }
            #[cfg(any(windows, target_os = "linux"))]
            self.check_kept_frame(name)?;
            let got = replay::ink_summary(self.session.chart());
            let want: serde_json::Value =
                serde_json::from_str(expected).map_err(|e| format!("{name}.ink.json: {e}"))?;
            replay::compare(&want, &got, 1e-3).map_err(|e| format!("replay {name}: {e}"))?;
            self.replays.push(format!(
                "{{\"name\": {name:?}, \"strokes\": {}, \"match\": true}}",
                got["strokes"].as_array().map_or(0, Vec::len)
            ));
        }
        (self.router, self.mouse_down) = saved;
        self.session = m0;
        // The window shows the fixtures' chart.
        self.session.invalidate();
        self.set_view_bounds();
        self.repaint_in_part(false)?;
        // Repaint the M0 chart so the idle period starts from its frame.
        self.paint();
        Ok(())
    }

    /// Test only: turn partial GPU frames on or off. While they were off no
    /// frame may have been kept, which its copies would show; while they were
    /// on some must have been.
    fn repaint_in_part(&mut self, on: bool) -> Result<(), String> {
        #[cfg(any(windows, target_os = "linux"))]
        if matches!(self.gfx.as_ref().map(|g| &g.target), Some(Target::Gpu(_))) {
            let copied = self.work.frame.work().copied_pixels;
            if (copied == 0) != on {
                return Err(format!(
                    "{copied} pixels copied with partial GPU frames {}",
                    if on { "off" } else { "on" }
                ));
            }
            self.partial_gpu = on;
        }
        let _ = on;
        Ok(())
    }

    fn finish_smoke(&mut self, requested: u64, drawn: u64) {
        let idle_frames = self.session.stats.frames_requested - requested;
        let idle_draws = self.session.stats.frames_drawn - drawn;
        let (min, median, max) = self.session.stats.draw_ms().unwrap_or_default();
        let size = self
            .gfx
            .as_ref()
            .map(|g| g.window.inner_size())
            .unwrap_or_default();
        // The first input may pay one-off costs; the rest are steady.
        let first = self.latency_us.first().map_or(0., |&u| u as f64 / 1000.);
        let mut steady = self.latency_us.get(1..).unwrap_or_default().to_vec();
        steady.sort_unstable();
        let sms = |i: usize| steady.get(i).map_or(0., |&u| u as f64 / 1000.);
        let (smin, smed, smax) = (
            sms(0),
            sms(steady.len() / 2),
            sms(steady.len().saturating_sub(1)),
        );
        let mut lat = self.latency_us.clone();
        lat.sort_unstable();
        let lms = |i: usize| lat.get(i).map_or(0., |&u| u as f64 / 1000.);
        let (lmin, lmed, lmax) = (lms(0), lms(lat.len() / 2), lms(lat.len().saturating_sub(1)));
        let rss = self.rss_mb.or_else(resident_mb);
        let mut ink = self.ink_latency_us.clone();
        ink.sort_unstable();
        let ims = |i: usize| ink.get(i).map_or(0., |&u| u as f64 / 1000.);
        let p95 = ink.len().saturating_sub(1) * 95 / 100;
        println!(
            "{{\"ink_replay\": [{}], \"ink_frame_latency_ms\": {{\"frames\": {}, \"min\": {:.2}, \"median\": {:.2}, \"p95\": {:.2}, \"max\": {:.2}}}}}",
            self.replays.join(", "),
            ink.len(),
            ims(0),
            ims(ink.len() / 2),
            ims(p95),
            ims(ink.len().saturating_sub(1)),
        );
        if let Some(line) = &self.animation {
            println!("{line}");
        }
        if let Some(line) = &self.navigation {
            println!("{line}");
        }
        if let Some(line) = &self.images {
            println!("{line}");
        }
        if let Some(line) = &self.nested {
            println!("{line}");
        }
        if let Some(line) = &self.curl {
            println!("{line}");
        }
        if let Some(line) = &self.text {
            println!("{line}");
        }
        if let Some(line) = &self.print {
            println!("{line}");
        }
        if let Some(line) = &self.renderer_parity {
            println!("{line}");
        }
        let (host, gpu_mb) = match self.gfx.as_ref().map(|g| &g.target) {
            #[cfg(any(windows, target_os = "linux"))]
            Some(Target::Gpu(gl)) => (
                "winit+glutin",
                format!(
                    "{:.1}",
                    gl.surface_ref().gpu_resource_bytes() as f64 / 1_048_576.
                ),
            ),
            _ => ("winit+softbuffer", "null".to_string()),
        };
        println!(
            "{{\"renderer\": {:?}, \"renderer_requested\": {:?}, \"renderer_why\": {}, \"gpu\": {}, \"readbacks_interactive\": {}, \"gpu_resource_mb\": {gpu_mb}}}",
            self.active,
            format!("{:?}", self.renderer).to_lowercase(),
            self.renderer_why
                .as_ref()
                .map_or("null".to_string(), |w| format!("{w:?}")),
            self.gpu_info.as_deref().unwrap_or("null"),
            self.interactive_readbacks
                .map_or("null".to_string(), |n| n.to_string()),
        );
        println!(
            "{{\"host\": \"{host}\", \"renderer\": \"{}\", \"os\": {:?}, \"window_px\": [{}, {}], \"scale_factor\": {}, \
             \"inputs\": {}, \"draws\": {}, \"draw_ms\": {{\"min\": {min:.2}, \"median\": {median:.2}, \"max\": {max:.2}}}, \
             \"input_latency_ms\": {{\"samples\": {}, \"min\": {lmin:.2}, \"median\": {lmed:.2}, \"max\": {lmax:.2}, \"first\": {first:.2}, \"steady\": {{\"min\": {smin:.2}, \"median\": {smed:.2}, \"max\": {smax:.2}}}}}, \"rss_mb\": {}, \"idle_seconds\": {IDLE_SECONDS}, \"idle_frames_requested\": {idle_frames}, \"idle_draws\": {idle_draws}}}",
            self.active,
            std::env::consts::OS,
            size.width,
            size.height,
            self.scale(),
            self.session.stats.inputs,
            self.session.stats.frames_drawn,
            lat.len(),
            rss.map_or("null".into(), |m| format!("{m:.1}")),
        );
        println!(
            "{{\"work\": {{\"frames\": {}, \"caches\": {}}}}}",
            work_json(&self.work.frame.work()),
            work_json(&self.work.caches.work()),
        );
        if idle_frames != 0 {
            self.fail(format!(
                "the app requested {idle_frames} frame(s) during {IDLE_SECONDS} idle seconds"
            ));
        }
    }
}

impl Host {
    /// Make the window and its frame target: the GPU (`GlWindow`) unless the
    /// CPU was asked for, else (or when GPU set-up fails under `auto`) a
    /// window drawn through softbuffer. Records the active renderer and why.
    fn create_target(
        &mut self,
        event_loop: &ActiveEventLoop,
        attrs: winit::window::WindowAttributes,
    ) -> Result<(), String> {
        let why = match self.renderer {
            Renderer::Cpu => "--renderer=cpu".to_string(),
            Renderer::Auto | Renderer::Gpu => match self.create_gpu(event_loop, attrs.clone()) {
                Ok(()) => return Ok(()),
                Err(e) if self.renderer == Renderer::Gpu => {
                    return Err(format!("GPU renderer (--renderer=gpu): {e}"));
                }
                Err(e) => {
                    eprintln!("stavro-graphics-demo: GPU renderer unavailable ({e}); using the CPU renderer");
                    format!("GPU unavailable: {e}")
                }
            },
        };
        self.create_cpu(event_loop, attrs, why)
    }

    /// A window drawn on the CPU through softbuffer, for the reason `why`.
    fn create_cpu(
        &mut self,
        event_loop: &ActiveEventLoop,
        attrs: winit::window::WindowAttributes,
        why: String,
    ) -> Result<(), String> {
        let window = Rc::new(
            event_loop
                .create_window(attrs)
                .map_err(|e| format!("create window: {e}"))?,
        );
        let cpu = CpuWindow {
            presenter: Presenter::new(&window)?,
            frame: RetainedFrame::default(),
        };
        self.gfx = Some(Gfx {
            window,
            target: Target::Cpu(Box::new(cpu)),
        });
        self.active = "cpu";
        self.renderer_why = Some(why);
        Ok(())
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn create_gpu(
        &mut self,
        event_loop: &ActiveEventLoop,
        attrs: winit::window::WindowAttributes,
    ) -> Result<(), String> {
        // The smoke run swaps without waiting for vertical sync, so its
        // timings measure drawing rather than the display's refresh.
        let gl = self.share.window(event_loop, attrs, !self.smoke)?;
        self.adopt(gl);
        Ok(())
    }

    /// Draw through `gl` from now on.
    #[cfg(any(windows, target_os = "linux"))]
    fn adopt(&mut self, gl: GlWindow) {
        let i = gl.info();
        let reset_check = gl.reset_check().unwrap_or_else(|why| why);
        self.gpu_info = Some(format!(
            "{{\"backend\": \"Skia Ganesh GL\", \"platform\": {:?}, \"api\": {:?}, \"version\": {:?}, \"samples\": {}, \"stencil_bits\": {}, \"vsync\": {}, \"reset_check\": {:?}}}",
            i.platform, i.api, i.version, i.samples, i.stencil_bits, i.vsync, reset_check
        ));
        self.gfx = Some(Gfx {
            window: gl.window().clone(),
            target: Target::Gpu(Box::new(gl)),
        });
        self.active = "gpu";
    }

    /// The GL context was lost: draw this window with a new one, or, when
    /// there is none to be had, carry on in a fresh window on the CPU. (A
    /// window GL has drawn in is not reliable for software frames: on
    /// Windows its pixel format is fixed for good.) The page, the ink, the
    /// zoom and the text stay; only the cached images are drawn again.
    #[cfg(any(windows, target_os = "linux"))]
    fn recover(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        self.session.chart_mut().drop_caches();
        self.reattach(event_loop)
    }

    /// The part of [Host::recover] after the cached images are gone.
    #[cfg(any(windows, target_os = "linux"))]
    fn reattach(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        self.lost = false;
        let window = match self.gfx.take() {
            // The old context goes with its last window.
            Some(gfx) => gfx.window,
            None => return Ok(()),
        };
        match self.share.attach(event_loop, window.clone(), !self.smoke) {
            Ok(gl) => self.adopt(gl),
            Err(e) => self.replace_with_cpu(event_loop, &window, &e)?,
        }
        self.repaint_all();
        if std::mem::take(&mut self.lost) {
            // A driver that is still down: do not try a third context.
            self.session.chart_mut().drop_caches();
            self.gfx = None;
            self.replace_with_cpu(event_loop, &window, "the new GL context was lost at once")?;
            self.repaint_all();
        }
        Ok(())
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn repaint_all(&mut self) {
        self.resize_page();
        self.session.invalidate();
        self.session.take_redraw();
        self.paint();
    }

    /// Carry on in a fresh window on the CPU in place of `window`, because
    /// of `e`; with --renderer=gpu, fail with it.
    #[cfg(any(windows, target_os = "linux"))]
    fn replace_with_cpu(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: &Window,
        e: &str,
    ) -> Result<(), String> {
        if self.renderer == Renderer::Gpu {
            return Err(format!("GPU renderer lost (--renderer=gpu): {e}"));
        }
        eprintln!("stavro-graphics-demo: GPU renderer lost ({e}); using the CPU renderer");
        let mut attrs = Window::default_attributes()
            .with_title(TITLE)
            .with_inner_size(window.inner_size());
        if let Ok(at) = window.outer_position() {
            attrs = attrs.with_position(at);
        }
        self.create_cpu(event_loop, attrs, format!("GPU lost: {e}"))?;
        self.gpu_info = None;
        self.ime = WindowIme::default();
        Ok(())
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    fn recover(&mut self, _: &ActiveEventLoop) -> Result<(), String> {
        Ok(())
    }

    /// Smoke mode, GPU path only: lose the GL context (simulated,
    /// [GlShare::lose]) and check that the same window comes back on a new
    /// one with the same pixels.
    #[cfg(any(windows, target_os = "linux"))]
    fn context_loss(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        if self.active != "gpu" {
            return Ok(());
        }
        if let Some(gfx) = self.gfx.as_mut() {
            if let Target::Gpu(gl) = &mut gfx.target {
                neighbours::check(gl.surface(), &self.book, gfx.window.scale_factor())?;
                println!("{{\"shapes_alone\": true}}");
            }
        }
        let before = self.gpu_capture()?;
        let made = self.share.contexts_made();
        self.share.lose();
        self.paint();
        if !std::mem::take(&mut self.lost) {
            return Err("a paint on a lost GL context did not report it".into());
        }
        self.recover(event_loop)?;
        let after = self.gpu_capture()?;
        if self.active != "gpu" || self.share.contexts_made() != made + 1 {
            return Err("the window did not return on one new GL context".into());
        }
        if before.data != after.data {
            return Err("the recovered window's pixels differ".into());
        }
        println!("{{\"context_loss\": {{\"new_contexts\": 1, \"pixels_identical\": true}}}}");
        Ok(())
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    fn create_gpu(
        &mut self,
        _: &ActiveEventLoop,
        _: winit::window::WindowAttributes,
    ) -> Result<(), String> {
        Err("this build has no GPU window renderer (macOS: Metal is a later step)".into())
    }

    /// Smoke mode, GPU path only: draw the same states on the GPU and on
    /// the CPU raster and compare the frames (the web's renderer parity
    /// tolerances), and check the GPU's cached board against its direct
    /// render. The frames are read back here and only here; the
    /// interactive path before it must have made no readback.
    #[cfg(any(windows, target_os = "linux"))]
    fn renderer_parity(&mut self) -> Result<(), String> {
        let readbacks = match self.gfx.as_ref().map(|g| &g.target) {
            Some(Target::Gpu(gl)) => gl.surface_ref().readbacks() - self.test_readbacks,
            _ => return Ok(()),
        };
        self.interactive_readbacks = Some(readbacks);
        if readbacks != 0 {
            return Err(format!(
                "{readbacks} GPU readback(s) on the interactive path"
            ));
        }
        // Back to the M5 board (the later segments moved away; G then J as
        // in the M5 segment), its caches on (GPU textures).
        self.inject(Event::Key("g"));
        self.run_frames()?;
        self.inject(Event::Key("j"));
        self.run_frames()?;
        let cached = self.gpu_capture()?;
        // U: the board draws its page directly; the CPU raster can draw
        // that state too (it has no GPU textures to sample).
        self.inject(Event::Key("u"));
        self.run_frames()?;
        let board_gpu = self.gpu_capture()?;
        let board_cpu = self.cpu_capture()?;
        self.inject(Event::Key("u"));
        self.run_frames()?;
        // The M0 page at 100%.
        self.inject(Event::Key("0"));
        self.run_frames()?;
        let page_gpu = self.gpu_capture()?;
        let page_cpu = self.cpu_capture()?;
        let page = compare_frames(&page_gpu, &page_cpu, EDGE_OFF_MAX);
        let board = compare_frames(&board_gpu, &board_cpu, EDGE_OFF_MAX_BOARD);
        let cache = compare_frames(&cached, &board_gpu, EDGE_OFF_MAX_BOARD);
        let readbacks = match self.gfx.as_ref().map(|g| &g.target) {
            Some(Target::Gpu(gl)) => gl.surface_ref().readbacks(),
            _ => 0,
        };
        self.renderer_parity = Some(format!(
            "{{\"renderer_parity\": {{\"page_gpu_vs_cpu\": {}, \"board_gpu_vs_cpu\": {}, \"board_cached_vs_direct_gpu\": {}, \"test_readbacks\": {readbacks}}}}}",
            page.json(),
            board.json(),
            cache.json()
        ));
        for (name, r) in [("page", &page), ("board", &board), ("board cache", &cache)] {
            if !r.pass {
                return Err(format!("renderer parity: {name}: {}", r.json()));
            }
        }
        Ok(())
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    fn renderer_parity(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// Test only: draw the current state on the GPU, read it back, present.
    #[cfg(any(windows, target_os = "linux"))]
    fn gpu_capture(&mut self) -> Result<Pixels, String> {
        self.gpu_frame(Damage::All)
    }

    /// [Host::gpu_capture] of a frame that repaints `damage`.
    #[cfg(any(windows, target_os = "linux"))]
    fn gpu_frame(&mut self, damage: Damage) -> Result<Pixels, String> {
        let Some(gfx) = self.gfx.as_mut() else {
            return Err("no window".into());
        };
        let Target::Gpu(gl) = &mut gfx.target else {
            return Err("not on the GPU".into());
        };
        let size = gfx.window.inner_size();
        let scale = gfx.window.scale_factor();
        let scene = Scene {
            book: &self.book,
            bounds: self.router.bounds(),
            toolbar: &self.toolbar,
            width: f64::from(size.width) / scale,
        };
        // A copy of the look: only a presented frame changes it.
        let mut look = self.toolbar_look.clone();
        let surface = gl.surface();
        surface.set_meter(None);
        surface.set_offscreen_meter(None);
        paint_gpu(gl, &scene, &mut self.session, scale, damage, &mut look)?;
        let pixels = gl.surface().pixels().ok_or("GPU readback failed")?;
        gl.present()?;
        Ok(pixels)
    }

    /// Test only: the frame the window built up from partial repaints holds
    /// the same pixels as a whole new one.
    #[cfg(any(windows, target_os = "linux"))]
    fn check_kept_frame(&mut self, name: &str) -> Result<(), String> {
        let same = match self.gfx.as_ref().map(|g| &g.target) {
            Some(Target::Gpu(_)) => {
                self.test_readbacks += 2;
                let kept = self.gpu_frame(Damage::NONE)?;
                kept.data == self.gpu_capture()?.data
            }
            Some(Target::Cpu(_)) => {
                let whole = self.cpu_capture()?;
                matches!(self.gfx.as_ref().map(|g| &g.target),
                    Some(Target::Cpu(cpu)) if cpu.frame.data() == whole.data)
            }
            None => true,
        };
        match same {
            true => Ok(()),
            false => Err(format!(
                "replay {name}: the partly repainted frame differs from a whole one"
            )),
        }
    }

    /// Test only: draw the current state with the CPU raster (no cache
    /// refresh: the caller makes sure no GPU image is in view).
    #[cfg(any(windows, target_os = "linux"))]
    fn cpu_capture(&mut self) -> Result<Pixels, String> {
        let Some(gfx) = self.gfx.as_ref() else {
            return Err("no window".into());
        };
        let size = gfx.window.inner_size();
        let scale = gfx.window.scale_factor();
        let scene = Scene {
            book: &self.book,
            bounds: self.router.bounds(),
            toolbar: &self.toolbar,
            width: f64::from(size.width) / scale,
        };
        cpu_frame(&scene, &self.session, size.width, size.height, scale)
    }
}

/// What one frame draws besides the chart's own state.
struct Scene<'a> {
    book: &'a FontBook,
    /// The chart's view rectangle below the toolbar.
    bounds: Rect,
    toolbar: &'a Toolbar,
    /// Window width in logical units.
    width: f64,
}

impl Scene<'_> {
    fn draw(&self, painter: &mut dyn Painter, session: &Session) {
        // The chart's view sits below the toolbar strip.
        painter.save();
        painter.transform(Transform {
            offset: Point(0., toolbar::HEIGHT),
            scale: 1.,
        });
        painter.clip(self.bounds);
        session.chart().render(painter);
        painter.restore();
        self.toolbar
            .render(painter, self.width, session.chart().ink());
    }
}

/// What to repaint in the window: `damage` in the view's coordinates, all of
/// it if a cached image was drawn again (`cached`), and the toolbar if it
/// looks different from `seen`.
fn window_damage(
    scene: &Scene<'_>,
    session: &Session,
    damage: Damage,
    cached: bool,
    seen: &mut Vec<(bool, bool)>,
) -> Damage {
    let below = Rect(0., toolbar::HEIGHT, scene.bounds.2, scene.bounds.3);
    let mut damage = damage
        .mapped(Affine::translate(0., toolbar::HEIGHT))
        .within(below);
    if cached {
        damage = Damage::All;
    }
    let look = scene.toolbar.look(session.chart().ink());
    if look != *seen {
        *seen = look;
        let strip = Rect(0., 0., scene.width, toolbar::HEIGHT);
        damage = damage.union(Damage::rect(strip, 0.));
    }
    damage
}

/// One frame on the GPU, up to presenting it: refresh the offscreen caches as
/// render targets of the window's context and draw what changed.
#[cfg(any(windows, target_os = "linux"))]
fn paint_gpu(
    gl: &mut GlWindow,
    scene: &Scene<'_>,
    session: &mut Session,
    scale: f64,
    damage: Damage,
    seen: &mut Vec<(bool, bool)>,
) -> Result<(), String> {
    let size = gl.window().inner_size();
    gl.resize(size.width, size.height, scale)?;
    let surface = gl.surface();
    // M5: re-render stale offscreen caches first (usually nothing).
    let cached = surface.offscreen_stats().renders;
    let mut offscreen = surface.offscreen(scene.book);
    session
        .refresh_caches(&mut offscreen, scale)
        .map_err(|e| format!("offscreen: {e}"))?;
    let cached = surface.offscreen_stats().renders != cached;
    let damage = window_damage(scene, session, damage, cached, seen);
    surface
        .paint(BACKDROP, scene.book, damage, |p| scene.draw(p, session))
        .map(|_| ())
        .map_err(|e| format!("paint errors: {e:?}"))
}

/// One frame on the CPU: refresh the caches as raster surfaces, draw what
/// changed (`damage`, in the view's coordinates, and the toolbar if it looks
/// different) and copy it into the window's softbuffer. Returns the pixels
/// presented.
#[allow(clippy::too_many_arguments)]
fn paint_cpu(
    cpu: &mut CpuWindow,
    scene: &Scene<'_>,
    session: &mut Session,
    pool: &mut OffscreenPool,
    size: (NonZeroU32, NonZeroU32),
    scale: f64,
    damage: Damage,
    seen: &mut Vec<(bool, bool)>,
) -> Result<u64, String> {
    // M5: re-render stale offscreen caches first (usually nothing).
    let cached = pool.stats().renders;
    let mut offscreen = pool.raster(scene.book);
    session
        .refresh_caches(&mut offscreen, scale)
        .map_err(|e| format!("offscreen: {e}"))?;
    let cached = pool.stats().renders != cached;
    let damage = window_damage(scene, session, damage, cached, seen);
    let (w, h) = (size.0.get(), size.1.get());
    let changed = cpu
        .frame
        .paint((w, h), scale, BACKDROP, scene.book, damage, |p| {
            scene.draw(p, session)
        })
        .map_err(|e| e.to_string())?;
    cpu.presenter.present(&Contents {
        size,
        backdrop: BACKDROP,
        parts: &[Part {
            data: cpu.frame.data(),
            size: (w, h),
            at: (0, 0),
        }],
        changed: &changed,
        serial: cpu.frame.serial(),
    })
}

/// Test only: the whole scene in pixels.
#[cfg(any(windows, target_os = "linux"))]
fn cpu_frame(
    scene: &Scene<'_>,
    session: &Session,
    width: u32,
    height: u32,
    scale: f64,
) -> Result<Pixels, String> {
    let mut raster =
        RasterSurface::new(width, height, scale).ok_or("could not create a raster surface")?;
    raster.clear(BACKDROP);
    scene.draw(&mut raster.painter(scene.book), session);
    let errors = raster.take_errors();
    if !errors.is_empty() {
        return Err(format!("paint errors: {errors:?}"));
    }
    Ok(raster.pixels())
}

// GPU against CPU tolerances, as in the web's renderer parity
// (web/parity/run.mjs): both draw the same painter calls with Skia, and
// Ganesh and the CPU rasterizer differ only in anti-aliasing coverage at
// edges. A pixel is "flat" when its 3 x 3 neighbourhood in the reference
// frame has one colour; flat pixels may differ by FLAT_TOL per channel, and
// at most EDGE_OFF_MAX of the edge pixels may differ by more than EDGE_TOL.
/// The most a flat pixel may differ per channel for a frame to pass.
#[cfg(any(windows, target_os = "linux"))]
pub const FLAT_TOL: u8 = 1;
#[cfg(any(windows, target_os = "linux"))]
const EDGE_TOL: u8 = 48;
#[cfg(any(windows, target_os = "linux"))]
const EDGE_OFF_MAX: f64 = 0.005;
/// The largest fraction of edge pixels that may be off on the board, with its
/// resampled photo, shadows and curved paths (as on the web).
#[cfg(any(windows, target_os = "linux"))]
pub const EDGE_OFF_MAX_BOARD: f64 = 0.01;

/// How one frame differs from a reference, as [compare_frames] found it. A
/// pixel's difference is the largest of its four channel differences.
#[cfg(any(windows, target_os = "linux"))]
pub struct FrameDiff {
    size: (u32, u32),
    differing: u64,
    max_delta: u8,
    /// Largest difference among the flat pixels (3 x 3 neighbourhood of one
    /// colour in the reference).
    pub flat_max_delta: u8,
    edge: u64,
    edge_off: u64,
    edge_off_max: f64,
    /// Both tolerances held. Always false when the sizes differ.
    pub pass: bool,
}

#[cfg(any(windows, target_os = "linux"))]
impl FrameDiff {
    /// Fraction of edge pixels beyond the edge tolerance, 0 to 1 (0 with no edges).
    pub fn edge_off_fraction(&self) -> f64 {
        if self.edge == 0 {
            0.
        } else {
            self.edge_off as f64 / self.edge as f64
        }
    }

    /// The result as a JSON object; `size` is that of the reference in px.
    pub fn json(&self) -> String {
        format!(
            "{{\"size\": [{}, {}], \"differing\": {}, \"max_delta\": {}, \"flat_max_delta\": {}, \"edge\": {}, \"edge_off\": {}, \"edge_off_fraction\": {:.5}, \"edge_off_max\": {}, \"pass\": {}}}",
            self.size.0,
            self.size.1,
            self.differing,
            self.max_delta,
            self.flat_max_delta,
            self.edge,
            self.edge_off,
            self.edge_off_fraction(),
            self.edge_off_max,
            self.pass
        )
    }
}

/// Compare `a` against the reference `b` (same size, RGBA).
#[cfg(any(windows, target_os = "linux"))]
pub fn compare_frames(a: &Pixels, b: &Pixels, edge_off_max: f64) -> FrameDiff {
    let mut r = FrameDiff {
        size: (b.width, b.height),
        differing: 0,
        max_delta: 0,
        flat_max_delta: 0,
        edge: 0,
        edge_off: 0,
        edge_off_max,
        pass: false,
    };
    if (a.width, a.height) != (b.width, b.height) {
        return r;
    }
    let (w, h) = (b.width as usize, b.height as usize);
    let px = |x: usize, y: usize| &b.data[(y * w + x) * 4..(y * w + x) * 4 + 4];
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 4;
            let d = (0..4)
                .map(|t| a.data[o + t].abs_diff(b.data[o + t]))
                .max()
                .unwrap_or(0);
            let c = px(x, y);
            let flat = (y.saturating_sub(1)..=(y + 1).min(h - 1))
                .all(|j| (x.saturating_sub(1)..=(x + 1).min(w - 1)).all(|i| px(i, j) == c));
            if d > 0 {
                r.differing += 1;
            }
            r.max_delta = r.max_delta.max(d);
            if flat {
                r.flat_max_delta = r.flat_max_delta.max(d);
            } else {
                r.edge += 1;
                if d > EDGE_TOL {
                    r.edge_off += 1;
                }
            }
        }
    }
    r.pass = r.flat_max_delta <= FLAT_TOL && r.edge_off_fraction() <= edge_off_max;
    r
}

impl ApplicationHandler for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(TITLE)
            .with_inner_size(LogicalSize::new(1000., 700.));
        if let Err(e) = self.create_target(event_loop, attrs) {
            self.fail(e);
            return event_loop.exit();
        }
        self.resize_page();
        if self.smoke {
            #[cfg(any(windows, target_os = "linux"))]
            let done = self
                .script()
                .and_then(|()| self.context_loss(event_loop))
                .and_then(|()| self.recovery_check(event_loop));
            #[cfg(not(any(windows, target_os = "linux")))]
            let done = self.script();
            match done {
                Ok(()) => {
                    let until = Instant::now() + Duration::from_secs(IDLE_SECONDS);
                    self.phase = Phase::Idle {
                        until,
                        requested: self.session.stats.frames_requested,
                        drawn: self.session.stats.frames_drawn,
                    };
                    event_loop.set_control_flow(ControlFlow::WaitUntil(until));
                }
                Err(e) => {
                    self.fail(e);
                    event_loop.exit();
                }
            }
        } else {
            self.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // Not this window: the hidden one the GL context was made with, or
        // one a recovery replaced.
        if self.gfx.as_ref().is_none_or(|g| g.window.id() != id) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(_) => {
                self.resize_page();
                self.session.invalidate();
                self.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                self.session.invalidate();
                self.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                // An OS repaint (expose) or a frame the view asked for: the
                // frame callback is delivered only if the view wants one.
                let now = self.now();
                self.session.frame(now);
                self.session.take_redraw();
                self.paint();
                if self.lost {
                    if let Err(e) = self.recover(event_loop) {
                        self.fail(e);
                        return event_loop.exit();
                    }
                }
                self.sync_ime();
                if self.session.wants_frame() {
                    self.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = self.logical(position);
                if self.mouse_down {
                    let at = self.view_point(self.cursor);
                    self.pointer(mouse(PointerPhase::Move, at).with_modifiers(self.modifiers()));
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                // Windows also reports touch and pen contacts as mouse
                // presses; while a contact is down the mouse is ignored.
                ElementState::Pressed if !self.touches.is_empty() => {}
                ElementState::Pressed if self.cursor.1 < toolbar::HEIGHT => {
                    if let Some(c) = self.toolbar.hit(self.cursor, self.session.chart().ink()) {
                        self.control(c);
                    }
                }
                ElementState::Pressed => {
                    self.mouse_down = true;
                    let at = self.view_point(self.cursor);
                    self.pointer(mouse(PointerPhase::Down, at).with_modifiers(self.modifiers()));
                }
                ElementState::Released => {
                    if std::mem::take(&mut self.mouse_down) {
                        let at = self.view_point(self.cursor);
                        self.pointer(mouse(PointerPhase::Up, at).with_modifiers(self.modifiers()));
                    }
                }
            },
            WindowEvent::Touch(t) => {
                let id = t.id + 1;
                let at = self.view_point(self.logical(t.location));
                let phase = match t.phase {
                    TouchPhase::Started => PointerPhase::Down,
                    TouchPhase::Moved => PointerPhase::Move,
                    TouchPhase::Ended => PointerPhase::Up,
                    TouchPhase::Cancelled => PointerPhase::Cancel,
                };
                let pressure = t.force.map(|f| match f {
                    Force::Normalized(p) => p,
                    f @ Force::Calibrated { .. } => f.normalized(),
                });
                if phase == PointerPhase::Down {
                    // A press that reports a force on Windows is Windows Ink.
                    let kind = if cfg!(windows) && pressure.is_some() {
                        PointerKind::Pen
                    } else {
                        PointerKind::Touch
                    };
                    self.touches.retain(|(i, _)| *i != id);
                    self.touches.push((id, kind));
                }
                let kind = self
                    .touches
                    .iter()
                    .find(|(i, _)| *i == id)
                    .map_or(PointerKind::Touch, |(_, k)| *k);
                if matches!(phase, PointerPhase::Up | PointerPhase::Cancel) {
                    self.touches.retain(|(i, _)| *i != id);
                }
                let mut s = PointerSample::new(PointerId(id), kind, phase, at);
                s.pressure = pressure;
                self.pointer(s);
            }
            // Focus loss cancels every contact: no stroke is left open.
            WindowEvent::Focused(false) => {
                self.mouse_down = false;
                self.touches.clear();
                let ms = self.ms();
                self.send_line(Line::Blur(ms));
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::Ime(e) => {
                if let Some(edit) = self.ime.edit(&e) {
                    let ms = self.ms();
                    self.send_line(Line::Text(OwnedEdit::from(edit), ms));
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed {
                    return;
                }
                // M8: while the text card has focus, keys are text keys: the
                // ink shortcuts stand aside and named keys repeat.
                if self.session.chart().text_focused() {
                    return self.text_key(&event.logical_key, event.repeat);
                }
                let ctrl = self.mods.control_key() || self.mods.super_key();
                let alt = self.mods.alt_key();
                let plain = !(ctrl || alt || self.mods.shift_key());
                // Arrows scroll (M3); a held arrow repeats.
                if let Key::Named(named) = &event.logical_key {
                    let arrow = match named {
                        NamedKey::ArrowUp => Some("ArrowUp"),
                        NamedKey::ArrowDown => Some("ArrowDown"),
                        NamedKey::ArrowLeft => Some("ArrowLeft"),
                        NamedKey::ArrowRight => Some("ArrowRight"),
                        _ => None,
                    };
                    if let (Some(k), false) = (arrow, ctrl || alt) {
                        self.send(Event::Key(k));
                    }
                    // Escape closes the print preview and clears focus.
                    if matches!(named, NamedKey::Escape) && !(ctrl || alt) {
                        self.send(Event::Key("Escape"));
                    }
                    return;
                }
                if event.repeat {
                    return;
                }
                if let Key::Character(c) = &event.logical_key {
                    let shift = self.mods.shift_key();
                    let m = self.modifiers();
                    // M9: Ctrl+P (Cmd+P on macOS) opens the print preview.
                    if m.command && !m.alt && c.eq_ignore_ascii_case("p") {
                        self.send(Event::ModifiedKey {
                            key: "p",
                            modifiers: m,
                        });
                    } else if (plain || ctrl)
                        && !self.session.chart().preview_open()
                        && self.ink_key(c.as_str(), ctrl, shift)
                    {
                    } else if !(ctrl || alt) {
                        // Shift is allowed so `+` (Shift+=) reaches the view.
                        self.send(Event::Key(c.as_str()));
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let cursor = self.view_point(self.cursor);
                let scale = self.scale();
                // Ctrl + wheel zooms about the cursor (fractional for
                // pixel deltas). A line delta (a mouse notch) scrolls by an
                // eased step; a pixel delta (trackpad two-finger scroll,
                // including the OS's own momentum samples) pans at once so
                // the content follows the fingers.
                match delta {
                    MouseScrollDelta::LineDelta(x, y) if !self.mods.control_key() => {
                        let (x, y) = if self.mods.shift_key() && x == 0. {
                            (y, 0.)
                        } else {
                            (x, y)
                        };
                        self.send(Event::Scroll {
                            delta: Point(
                                -f64::from(x) * crate::interact::SCROLL_STEP,
                                -f64::from(y) * crate::interact::SCROLL_STEP,
                            ),
                        });
                    }
                    MouseScrollDelta::PixelDelta(p) if !self.mods.control_key() => {
                        self.send(Event::Pan {
                            delta: Point(p.x / scale, p.y / scale),
                        });
                    }
                    MouseScrollDelta::LineDelta(_, y) => self.send(Event::Zoom {
                        anchor: cursor,
                        factor: WHEEL_ZOOM_STEP.powf(f64::from(y)),
                    }),
                    MouseScrollDelta::PixelDelta(p) => self.send(Event::Zoom {
                        anchor: cursor,
                        factor: WHEEL_ZOOM_STEP.powf(p.y / scale / WHEEL_PAN_LINE),
                    }),
                }
            }
            // Precision pinch (macOS and touch platforms): its own fractional
            // factor and the pointer as focal point.
            WindowEvent::PinchGesture { delta, .. } => self.send(Event::Zoom {
                anchor: self.view_point(self.cursor),
                factor: 1. + delta,
            }),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Phase::Idle {
            until,
            requested,
            drawn,
        } = self.phase
        {
            if Instant::now() >= until {
                self.phase = Phase::Interactive;
                self.finish_smoke(requested, drawn);
                event_loop.exit();
            }
        }
    }
}

fn resident_mb() -> Option<f64> {
    memory_stats::memory_stats().map(|m| m.physical_mem as f64 / 1_048_576.)
}

fn mouse(phase: PointerPhase, at: Point) -> PointerSample {
    PointerSample::new(PointerId(0), PointerKind::Mouse, phase, at)
}

// Keep the compile-time link to the print constants: the smoke run uses the
// same word the PDF selects.
const _: (&str, f64) = (PRINT_WORD, PRINT_LYRIC_SIZE);
#[allow(dead_code)]
fn _chart_type(_: &FixtureChart) {}
