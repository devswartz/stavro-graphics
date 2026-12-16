//! The desktop window host: a thin winit + softbuffer shell around the same
//! `FixtureChart` the tests and the PDF use. It creates the window, turns OS
//! input into portable events, draws with the CPU Skia surface (software
//! rendering is enough for M0) and asks the OS for another frame only while
//! the view says it needs one.
//!
//! `--smoke` replays a fixed input sequence through the same handlers, then
//! waits two idle seconds and prints frame time, memory and the number of
//! frames the app requested while idle. It is the host's own acceptance run
//! and works under a virtual display in CI.

use crate::chart::{ChartConfig, FixtureChart, Word, PRINT_LYRIC_SIZE};
use crate::export::PRINT_WORD;
use crate::host::Session;
use stavro_graphics::{Event, Point, View};
use stavro_graphics_skia::{fonts::bundled, FontBook, RasterSurface};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState};
use winit::window::{Window, WindowId};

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

/// Open the window and run until it closes (or, in smoke mode, until the
/// scripted run ends). Returns the process exit status.
pub fn run(smoke: bool) -> Result<i32, String> {
    let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
    let event_loop = EventLoop::new().map_err(|e| format!("event loop: {e}"))?;
    let mut host = Host::new(book, smoke)?;
    event_loop
        .run_app(&mut host)
        .map_err(|e| format!("event loop: {e}"))?;
    host.error.map_or(Ok(host.status), Err)
}

struct Gfx {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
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
    cursor: Point,
    pressed: bool,
    mods: ModifiersState,
    phase: Phase,
    smoke: bool,
    /// Smoke mode: microseconds from an injected input event to its frame
    /// being presented (handler, redraw decision, CPU raster, present call).
    latency_us: Vec<u64>,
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
        Ok(Self {
            book,
            session,
            gfx: None,
            start: Instant::now(),
            cursor: Point(0., 0.),
            pressed: false,
            mods: ModifiersState::empty(),
            phase: Phase::Interactive,
            smoke,
            latency_us: Vec::new(),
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

    /// Draw the view into a CPU surface at the window's density and present.
    fn paint(&mut self) {
        let Some(gfx) = self.gfx.as_mut() else { return };
        let size = gfx.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        let began = Instant::now();
        let scale = gfx.window.scale_factor();
        let Some(mut raster) = RasterSurface::new(size.width, size.height, scale) else {
            return self.fail("could not create a raster surface".into());
        };
        raster.clear(BACKDROP);
        {
            let mut painter = raster.painter(&self.book);
            self.session.chart().render(&mut painter);
        }
        let errors = raster.take_errors();
        if !errors.is_empty() {
            return self.fail(format!("paint errors: {errors:?}"));
        }
        let pixels = raster.pixels();
        let presented: Result<(), String> = (|| {
            gfx.surface
                .resize(w, h)
                .map_err(|e| format!("resize surface: {e}"))?;
            let mut buffer = gfx
                .surface
                .buffer_mut()
                .map_err(|e| format!("buffer: {e}"))?;
            for (dst, px) in buffer.iter_mut().zip(pixels.data.as_chunks::<4>().0) {
                *dst = (u32::from(px[0]) << 16) | (u32::from(px[1]) << 8) | u32::from(px[2]);
            }
            buffer.present().map_err(|e| format!("present: {e}"))
        })();
        if let Err(e) = presented {
            return self.fail(e);
        }
        self.session.drew(began.elapsed());
    }

    fn fail(&mut self, message: String) {
        self.error.get_or_insert(message);
        self.status = 1;
    }

    /// Dispatch one portable event and schedule whatever the reply asks for.
    fn send(&mut self, event: Event<'_>) {
        let now = self.now();
        self.session.input(event, now);
        if self.session.take_redraw() {
            self.request_redraw();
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
    fn inject(&mut self, event: Event<'_>) -> stavro_graphics::Reply {
        let began = Instant::now();
        let now = self.now();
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
        let fade = self.run_frames()?;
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
        self.inject(Event::Zoom {
            anchor,
            factor: 1.125,
        });
        let scale = self.session.chart().transform().scale;
        if (scale - 1.40625).abs() > 1e-9 {
            return Err(format!("pinch zoom ended at {scale}"));
        }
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
        let mut lat = self.latency_us.clone();
        lat.sort_unstable();
        let lms = |i: usize| lat.get(i).map_or(0., |&u| u as f64 / 1000.);
        let (lmin, lmed, lmax) = (lms(0), lms(lat.len() / 2), lms(lat.len().saturating_sub(1)));
        let rss = memory_stats::memory_stats().map(|m| m.physical_mem as f64 / 1_048_576.);
        println!(
            "{{\"host\": \"winit+softbuffer\", \"os\": {:?}, \"window_px\": [{}, {}], \"scale_factor\": {}, \
             \"inputs\": {}, \"draws\": {}, \"draw_ms\": {{\"min\": {min:.2}, \"median\": {median:.2}, \"max\": {max:.2}}}, \
             \"input_latency_ms\": {{\"samples\": {}, \"min\": {lmin:.2}, \"median\": {lmed:.2}, \"max\": {lmax:.2}}}, \"rss_mb\": {}, \"idle_seconds\": {IDLE_SECONDS}, \"idle_frames_requested\": {idle_frames}, \"idle_draws\": {idle_draws}}}",
            std::env::consts::OS,
            size.width,
            size.height,
            self.scale(),
            self.session.stats.inputs,
            self.session.stats.frames_drawn,
            lat.len(),
            rss.map_or("null".into(), |m| format!("{m:.1}")),
        );
        if idle_frames != 0 {
            self.fail(format!(
                "the app requested {idle_frames} frame(s) during {IDLE_SECONDS} idle seconds"
            ));
        }
    }
}

impl ApplicationHandler for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(TITLE)
            .with_inner_size(LogicalSize::new(1000., 700.));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Rc::new(w),
            Err(e) => {
                self.fail(format!("create window: {e}"));
                return event_loop.exit();
            }
        };
        let surface = softbuffer::Context::new(window.clone())
            .and_then(|ctx| softbuffer::Surface::new(&ctx, window.clone()));
        match surface {
            Ok(surface) => self.gfx = Some(Gfx { window, surface }),
            Err(e) => {
                self.fail(format!("softbuffer: {e}"));
                return event_loop.exit();
            }
        }
        self.resize_page();
        if self.smoke {
            match self.script() {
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

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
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
                if self.session.wants_frame() {
                    self.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => self.cursor = self.logical(position),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => self.pressed = true,
                ElementState::Released => {
                    if std::mem::take(&mut self.pressed) {
                        self.send(Event::Click(self.cursor));
                    }
                }
            },
            // A press that loses focus before its release is cancelled.
            WindowEvent::Focused(false) => self.pressed = false,
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::KeyboardInput { event, .. } => {
                let plain = !(self.mods.control_key()
                    || self.mods.alt_key()
                    || self.mods.super_key()
                    || self.mods.shift_key());
                if event.state == ElementState::Pressed && !event.repeat && plain {
                    if let Key::Character(c) = &event.logical_key {
                        self.send(Event::Key(c.as_str()));
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let scale = self.scale();
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (f64::from(x), f64::from(y)),
                    MouseScrollDelta::PixelDelta(p) => {
                        (p.x / scale / WHEEL_PAN_LINE, p.y / scale / WHEEL_PAN_LINE)
                    }
                };
                if self.mods.control_key() {
                    self.send(Event::Zoom {
                        anchor: self.cursor,
                        factor: WHEEL_ZOOM_STEP.powf(dy),
                    });
                } else {
                    self.send(Event::Pan {
                        delta: Point(dx * WHEEL_PAN_LINE, dy * WHEEL_PAN_LINE),
                    });
                }
            }
            // Precision pinch (macOS and touch platforms): its own fractional
            // factor and the pointer as focal point.
            WindowEvent::PinchGesture { delta, .. } => self.send(Event::Zoom {
                anchor: self.cursor,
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

// Keep the compile-time link to the print constants: the smoke run uses the
// same word the PDF selects.
const _: (&str, f64) = (PRINT_WORD, PRINT_LYRIC_SIZE);
#[allow(dead_code)]
fn _chart_type(_: &FixtureChart) {}
