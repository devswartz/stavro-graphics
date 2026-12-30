//! What a smaller Skia GPU cache costs: a report, not a check.
//!
//! `cargo run --release -p stavro-graphics-demo --example gpu_cache -- LIMIT_MIB OUT.json`
//!
//! The M10 suite scrolls the document once, in one direction, in a small
//! window at the display's own scale. This drives the same document through
//! what a cache is for: a 2240 x 1300 pixel window drawn at scale 2, scrolling
//! back over pages just seen, zooming in until pages are drawn directly,
//! turning pages both ways, resizing, and leaving and reopening the document.
//! Frames are timed as in the M10 suite (until the GPU has finished them,
//! no vertical sync), without its budgets: nothing here passes or fails.
//!
//! `LIMIT_MIB` replaces the limit the window host sets. 0 keeps nothing that
//! no draw is using, so it shows what the limit cannot free, and is the
//! control: if 0 is as fast as the rest, the scenario says nothing about
//! the limit.
#![forbid(unsafe_code)]

#[cfg(any(windows, target_os = "linux"))]
mod scenario {
    use serde_json::{json, Value};
    use stavro_application::{dispatch, Event, View};
    use stavro_graphics::{Point, Rect};
    use stavro_graphics_demo::chart::{ChartConfig, FixtureChart};
    use stavro_graphics_demo::perf_check::{percentile, BACKDROP, DT};
    use stavro_graphics_skia::{fonts::bundled, FontBook, GlShare, GlWindow};
    use std::time::{Duration, Instant};
    use winit::application::ApplicationHandler;
    use winit::dpi::PhysicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowId};

    const PIXELS: (u32, u32) = (2240, 1300);
    const SCALE: f64 = 2.;
    const ROUNDS: usize = 4;
    /// Frames an eased movement may take before the scenario gives up.
    const SETTLE: usize = 2000;

    #[derive(Default)]
    struct Phase {
        frames: Vec<f64>,
        gpu_peak: usize,
        gpu_end: usize,
        over_limit: usize,
        /// Skia resources gained and lost between frames: a lower bound on
        /// those made and freed, as both can happen in one frame.
        made: usize,
        freed: usize,
        page_renders: u64,
        page_evictions: u64,
    }

    struct Scenario {
        book: FontBook,
        /// Before `gl`: its cached images must go before the context.
        chart: FixtureChart,
        gl: GlWindow,
        limit: usize,
        now: Duration,
        phases: Vec<(&'static str, Phase)>,
        count: usize,
        process_peak: usize,
    }

    impl Scenario {
        fn phase(&mut self, name: &'static str) {
            if let Some((last, p)) = self.phases.last() {
                let ms: f64 = p.frames.iter().sum();
                eprintln!("{last}: {} frames, {ms:.0} ms so far", p.frames.len());
            }
            if self.phases.iter().all(|(n, _)| *n != name) {
                self.phases.push((name, Phase::default()));
            }
            // The last entry is the one being filled.
            let at = self.phases.iter().position(|(n, _)| *n == name);
            if let Some(at) = at {
                let p = self.phases.remove(at);
                self.phases.push(p);
            }
        }

        fn pages(&self) -> (u64, u64) {
            self.chart
                .document_stats()
                .map_or((0, 0), |s| (s.renders, s.page_cache.evictions))
        }

        /// One frame of the controlled clock.
        fn frame(&mut self, input: Option<Event<'_>>) -> Result<(), String> {
            self.now += DT;
            let before = self.pages();
            let t0 = Instant::now();
            let animating = self.chart.animating();
            if let Some(e) = input {
                dispatch(&mut self.chart, e, self.now);
            }
            if animating {
                dispatch(&mut self.chart, Event::Frame, self.now);
            }
            self.gl.make_current()?;
            let surface = self.gl.surface();
            self.chart
                .refresh_caches(&mut surface.offscreen(&self.book), SCALE)
                .map_err(|e| format!("offscreen: {e}"))?;
            surface.clear(BACKDROP);
            self.chart.render(&mut surface.painter(&self.book));
            let errors = surface.take_errors();
            if !errors.is_empty() {
                return Err(format!("paint errors: {errors:?}"));
            }
            if !surface.finish() {
                return Err("the GPU did not finish the frame".into());
            }
            self.gl.present()?;
            let took = t0.elapsed().as_secs_f64() * 1000.;
            let after = self.pages();
            let s = self.gl.surface_ref();
            let (bytes, count) = (s.gpu_resource_bytes(), s.gpu_resource_count());
            let (_, p) = self.phases.last_mut().ok_or("no phase")?;
            p.frames.push(took);
            p.gpu_peak = p.gpu_peak.max(bytes);
            p.gpu_end = bytes;
            p.over_limit += usize::from(bytes > self.limit);
            p.made += count.saturating_sub(self.count);
            p.freed += self.count.saturating_sub(count);
            // Leaving the document starts its counters again.
            p.page_renders += after.0.saturating_sub(before.0);
            p.page_evictions += after.1.saturating_sub(before.1);
            self.count = count;
            if p.frames.len() % 10 == 0 {
                let m = memory_stats::memory_stats().map_or(0, |m| m.physical_mem);
                self.process_peak = self.process_peak.max(m);
            }
            Ok(())
        }

        fn settle(&mut self) -> Result<(), String> {
            for _ in 0..SETTLE {
                if !self.chart.animating() {
                    return Ok(());
                }
                self.frame(None)?;
            }
            Err("the view did not come to rest".into())
        }

        fn key(&mut self, key: &str) -> Result<(), String> {
            self.frame(Some(Event::Key(key)))?;
            self.settle()
        }

        fn pan(&mut self, dy: f64, frames: usize) -> Result<(), String> {
            for _ in 0..frames {
                self.frame(Some(Event::Pan {
                    delta: Point(0., dy),
                }))?;
            }
            self.settle()
        }

        fn pinch(&mut self, factor: f64, frames: usize) -> Result<(), String> {
            for _ in 0..frames {
                self.frame(Some(Event::Zoom {
                    anchor: Point(400., 300.),
                    factor,
                }))?;
            }
            self.settle()
        }

        fn resize(&mut self, w: u32, h: u32) -> Result<(), String> {
            let _ = self.gl.window().request_inner_size(PhysicalSize::new(w, h));
            self.gl.resize(w, h, SCALE)?;
            let view = Rect(0., 0., f64::from(w) / SCALE, f64::from(h) / SCALE);
            self.chart.set_view(view);
            self.frame(None)?;
            self.settle()
        }

        fn round(&mut self) -> Result<(), String> {
            self.phase("open");
            self.key("7")?;
            if !self.chart.document_open() {
                return Err("key 7 did not open the document".into());
            }
            self.phase("scroll down");
            self.pan(-120., 100)?;
            self.phase("scroll back and forth");
            for dy in [120., -120., 120., -120.] {
                self.pan(dy, 40)?;
            }
            self.phase("zoom");
            for _ in 0..2 {
                self.pinch(1.06, 14)?;
                self.pinch(1. / 1.06, 14)?;
            }
            self.phase("zoomed in, drawn directly");
            self.pinch(1.06, 30)?;
            self.pan(-60., 40)?;
            self.pan(60., 40)?;
            self.pinch(1. / 1.06, 30)?;
            self.phase("page turns");
            self.key("b")?;
            for key in ["q", "q", "q", "a", "a", "a", "q", "a"] {
                self.key(key)?;
            }
            self.key("b")?;
            self.phase("resize");
            for (w, h) in [(1600, 1200), (2000, 900), PIXELS] {
                self.resize(w, h)?;
            }
            self.phase("chart");
            self.key("7")?;
            self.pan(-60., 40)?;
            self.pan(60., 40)
        }
    }

    fn figures(frames: &[f64]) -> Value {
        json!({
            "count": frames.len(),
            "median": percentile(frames, 50.),
            "p95": percentile(frames, 95.),
            "p99": percentile(frames, 99.),
            "max": percentile(frames, 100.),
            "over_16_7": frames.iter().filter(|f| **f > 1000. / 60.).count(),
        })
    }

    fn drive(event_loop: &ActiveEventLoop, limit: usize) -> Result<Value, String> {
        let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
        let attrs = Window::default_attributes()
            .with_title("Stavro Graphics GPU cache report")
            .with_inner_size(PhysicalSize::new(PIXELS.0, PIXELS.1));
        let mut gl = GlShare::new().window(event_loop, attrs, false)?;
        gl.make_current()?;
        gl.surface().set_resource_cache_limit(limit);
        gl.resize(PIXELS.0, PIXELS.1, SCALE)?;
        let view = Rect(
            0.,
            0.,
            f64::from(PIXELS.0) / SCALE,
            f64::from(PIXELS.1) / SCALE,
        );
        let mut chart = FixtureChart::new(&ChartConfig::bundled(view.2 - 48., 16.), &book)
            .map_err(|e| format!("chart: {e}"))?;
        chart.set_text_measure(std::rc::Rc::new(book.clone()));
        chart.set_view(view);
        let mut s = Scenario {
            book,
            gl,
            chart,
            limit,
            now: Duration::from_secs(1),
            phases: Vec::new(),
            count: 0,
            process_peak: 0,
        };
        let mut ends = Vec::new();
        for _ in 0..ROUNDS {
            s.round()?;
            ends.push(json!({
                "gpu_bytes": s.gl.surface_ref().gpu_resource_bytes(),
                "process_bytes": memory_stats::memory_stats().map(|m| m.physical_mem),
            }));
        }
        let all: Vec<f64> = s
            .phases
            .iter()
            .flat_map(|(_, p)| p.frames.clone())
            .collect();
        let phases: Vec<Value> = s
            .phases
            .iter()
            .map(|(name, p)| {
                json!({
                    "phase": name, "frame_ms": figures(&p.frames),
                    "gpu_peak_bytes": p.gpu_peak, "gpu_end_bytes": p.gpu_end,
                    "frames_over_limit": p.over_limit,
                    "resources_made": p.made, "resources_freed": p.freed,
                    "page_renders": p.page_renders, "page_evictions": p.page_evictions,
                })
            })
            .collect();
        Ok(json!({
            "judged": false, "limit_bytes": limit, "pixels": [PIXELS.0, PIXELS.1],
            "scale": SCALE, "rounds": ROUNDS, "gl": s.gl.info().version,
            "frame_ms": figures(&all),
            "gpu_peak_bytes": s.phases.iter().map(|(_, p)| p.gpu_peak).max(),
            "process_peak_bytes": s.process_peak,
            "round_ends": ends, "phases": phases,
        }))
    }

    struct App {
        limit: usize,
        report: Option<Result<Value, String>>,
    }

    impl ApplicationHandler for App {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.report.is_none() {
                self.report = Some(drive(event_loop, self.limit));
                event_loop.exit();
            }
        }
        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }

    pub fn run() -> Result<(), String> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let usage = "usage: gpu_cache LIMIT_MIB OUT.json";
        let [limit, out] = args.as_slice() else {
            return Err(usage.into());
        };
        let limit: usize = limit.parse().map_err(|_| usage)?;
        let event_loop = EventLoop::new().map_err(|e| format!("event loop: {e}"))?;
        let mut app = App {
            limit: limit << 20,
            report: None,
        };
        event_loop
            .run_app(&mut app)
            .map_err(|e| format!("event loop: {e}"))?;
        let v = app.report.ok_or("the window never opened")??;
        std::fs::write(out, format!("{v:#}\n")).map_err(|e| format!("{out}: {e}"))?;
        println!("{}", v["frame_ms"]);
        Ok(())
    }
}

fn main() -> Result<(), String> {
    #[cfg(any(windows, target_os = "linux"))]
    return scenario::run();
    #[cfg(not(any(windows, target_os = "linux")))]
    Err("the desktop GPU renderer is for Windows and Linux".into())
}
