//! Where the memory of a first launch goes on the GPU, and what lowers it: a
//! report, not a check. The plan it was written for, with the order of the
//! runs and the decision rule, is `docs/FIRST-LAUNCH-MEMORY.md`.
//!
//! ```text
//! first_launch suite OPTIONS OUT.json [CAPTURES]
//! first_launch probe COUNT OUT.json
//! first_launch compare CAPTURES CAPTURES
//! ```
//!
//! `suite` runs the judged M10 suite (`--renderer=gpu --perf-check`), with its
//! budgets, on a window whose Skia context was made with other options, and
//! reads the process's memory after every present. `OPTIONS` is `stock` (the
//! library's own context, as the demo has it) or some of these joined by `+`:
//!
//! - `default`: a context made here with Skia's default options. The control
//!   for this example's way of replacing the context: it should match `stock`.
//! - `reduced`: `reduced_shader_variations`.
//! - `paths`: no tessellation or coverage-counting path renderer and no
//!   internal multisampling, so fewer kinds of program.
//! - `early`: before the suite, draw a short tour of the document so that the
//!   programs are compiled while the process is still small.
//! - `renew`: `early`, then destroy the GL context and make a new one.
//!
//! `probe` compiles `COUNT` programs that no cache has seen, one by one, then
//! waits, renews the context, compiles `COUNT` more, and last the same ones
//! again (the control: those are cached). It splits the compiler's memory into
//! what the first program costs and what each further one does.
//!
//! `CAPTURES` keeps the tour's frames, drawn after the suite; `compare` counts
//! the pixels in which two such files differ.
//!
//! Replacing the context needs its GL functions again: on Windows Skia finds
//! them itself (WGL, the system's opengl32.dll); on Linux its build cannot, so
//! they come from a second glutin display. `stock` needs neither.
//!
//! The suite's own figures include the readings: one per present, a few
//! microseconds on Windows, more on Linux.
#![forbid(unsafe_code)]

#[cfg(any(windows, target_os = "linux"))]
mod diagnostic {
    use serde_json::{json, Value};
    use stavro_application::{
        dispatch, Event, PointerId, PointerKind, PointerPhase, PointerSample, View,
    };
    use stavro_graphics::{Point, Rect};
    use stavro_graphics_demo::chart::{ChartConfig, FixtureChart};
    use stavro_graphics_demo::perf_check::{
        self, pixel_diff, workload, Input, Loss, Memory, PerfHost, Step, Target, BACKDROP, DT,
        GESTURES, VIEW,
    };
    use stavro_graphics_skia::backend::skia_safe::gpu::{self, direct_contexts, gl::Interface};
    use stavro_graphics_skia::backend::{
        self,
        skia_safe::{Data, ImageInfo, Paint, RuntimeEffect},
    };
    use stavro_graphics_skia::{
        fonts::bundled, FontBook, GlShare, GlSurface, GlWindow, OffscreenStats, Pixels,
    };
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::time::{Duration, Instant};
    use winit::application::ApplicationHandler;
    use winit::dpi::LogicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowId};

    /// As the window host sets it (`GPU_CACHE_LIMIT`).
    const CACHE_LIMIT: usize = 96 << 20;
    const MIB: f64 = 1_048_576.;
    /// A present is listed when memory moved this much since the last listed.
    const STEP_MB: f64 = 1.;
    /// The first presents are listed whatever they cost.
    const ALWAYS: u64 = 6;
    /// The gestures of the tour: they reach the suite's kinds of drawing.
    const TOUR: [&str; 7] = [
        "sparks",
        "stroke-1",
        "pinch-in",
        "fit",
        "spread",
        "turn-key",
        "scroll-back",
    ];
    /// Frames an eased movement may take before the tour gives up.
    const SETTLE: usize = 2000;

    fn round(v: f64) -> f64 {
        (v * 100.).round() / 100.
    }

    // ---- memory ---------------------------------------------------------

    #[derive(Clone, Copy, Default)]
    struct Reading {
        /// What `peak_rss` judges: the working set on Windows, RSS on Linux.
        resident: f64,
        /// Windows: committed private memory. Linux: the address space, which
        /// says little.
        virt: f64,
    }

    impl Reading {
        fn now() -> Self {
            memory_stats::memory_stats().map_or_else(Self::default, |m| Self {
                resident: m.physical_mem as f64 / MIB,
                virt: m.virtual_mem as f64 / MIB,
            })
        }

        fn json(self) -> Value {
            json!({"resident_mb": round(self.resident), "virtual_mb": round(self.virt)})
        }
    }

    /// Memory at named moments and at every present.
    struct Trace {
        start: Instant,
        phases: Vec<Value>,
        jumps: Vec<Value>,
        presents: u64,
        listed: Reading,
        /// The highest reading, the present it was at and the phase before it.
        peak: (Reading, u64, String),
        phase: String,
    }

    impl Trace {
        fn new() -> Self {
            let mut t = Self {
                start: Instant::now(),
                phases: Vec::new(),
                jumps: Vec::new(),
                presents: 0,
                listed: Reading::default(),
                peak: Default::default(),
                phase: String::new(),
            };
            t.phase("start");
            t
        }

        fn ms(&self) -> f64 {
            round(self.start.elapsed().as_secs_f64() * 1000.)
        }

        fn note(&mut self, r: Reading) {
            if r.resident > self.peak.0.resident {
                self.peak = (r, self.presents, self.phase.clone());
            }
        }

        /// The phase `name` ends now.
        fn phase(&mut self, name: &str) {
            let r = Reading::now();
            self.phase = name.into();
            self.note(r);
            self.listed = r;
            let mut v = r.json();
            v["after"] = name.into();
            v["ms"] = self.ms().into();
            v["presents"] = self.presents.into();
            self.phases.push(v);
        }

        fn present(&mut self, took: Duration) {
            self.presents += 1;
            let r = Reading::now();
            self.note(r);
            let moved = |a: f64, b: f64| (a - b).abs() >= STEP_MB;
            if self.presents <= ALWAYS
                || moved(r.resident, self.listed.resident)
                || (cfg!(windows) && moved(r.virt, self.listed.virt))
            {
                self.listed = r;
                let mut v = r.json();
                v["present"] = self.presents.into();
                v["ms"] = self.ms().into();
                v["took_ms"] = round(took.as_secs_f64() * 1000.).into();
                self.jumps.push(v);
            }
        }

        fn json(&self) -> Value {
            let (peak, present, phase) = &self.peak;
            let mut p = peak.json();
            p["present"] = (*present).into();
            p["after"] = phase.as_str().into();
            json!({
                "peak": p, "presents": self.presents, "phases": self.phases,
                "presents_that_moved_memory": self.jumps,
            })
        }
    }

    /// The files of the driver's shader cache, to see from outside whether
    /// this launch was cold: `STAVRO_SHADER_CACHE`, else where the NVIDIA
    /// driver for Windows, the one for Linux, or Mesa was told to keep it.
    fn shader_cache() -> Value {
        let dir = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let folder = dir("STAVRO_SHADER_CACHE")
            .or_else(|| Some(dir("LOCALAPPDATA")?.join("NVIDIA").join("GLCache")))
            .or_else(|| dir("__GL_SHADER_DISK_CACHE_PATH"))
            .or_else(|| dir("MESA_SHADER_CACHE_DIR"));
        let Some(folder) = folder else {
            return json!("not looked at: no folder named");
        };
        if !folder.is_dir() {
            return json!("not looked at: no such folder");
        }
        let (mut files, mut bytes, mut unread) = (0u64, 0u64, 0u64);
        let mut open = vec![folder];
        while let Some(d) = open.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else {
                unread += 1;
                continue;
            };
            for e in entries.flatten() {
                match e.metadata() {
                    Ok(m) if m.is_dir() => open.push(e.path()),
                    Ok(m) => {
                        files += 1;
                        bytes += m.len();
                    }
                    Err(_) => unread += 1,
                }
            }
        }
        json!({"files": files, "bytes": bytes, "unreadable": unread})
    }

    // ---- the options ----------------------------------------------------

    #[derive(Clone, Copy, Default, Debug, PartialEq)]
    struct Options {
        /// Keep the library's own Skia context.
        stock: bool,
        reduced: bool,
        paths: bool,
        early: bool,
        renew: bool,
    }

    impl Options {
        fn parse(s: &str) -> Result<Self, String> {
            let mut o = Self::default();
            for word in s.split('+') {
                match word {
                    "stock" => o.stock = true,
                    "default" => {}
                    "reduced" => o.reduced = true,
                    "paths" => o.paths = true,
                    "early" => o.early = true,
                    "renew" => (o.early, o.renew) = (true, true),
                    _ => return Err(format!("unknown option {word:?}")),
                }
            }
            if o.stock && (o.reduced || o.paths) {
                return Err("stock keeps the library's context: it takes no Skia options".into());
            }
            Ok(o)
        }

        fn context(self) -> gpu::ContextOptions {
            let mut c = gpu::ContextOptions::default();
            if self.reduced {
                c.reduced_shader_variations = true;
            }
            if self.paths {
                c.disable_tessellation_path_renderer = true;
                c.disable_coverage_counting_paths = true;
                c.internal_multisample_count = 0;
            }
            c
        }
    }

    // ---- the window -----------------------------------------------------

    /// The functions of the current GL context, for a second Skia context.
    #[cfg(windows)]
    fn gl_functions(_: &ActiveEventLoop, _: &str) -> Result<Option<Interface>, String> {
        Ok(Interface::new_native())
    }

    /// As the library loads them (`desktop_gl.rs`): Skia's Linux build has no
    /// `new_native` of its own (`GrGLMakeNativeInterface_none`).
    #[cfg(target_os = "linux")]
    fn gl_functions(
        event_loop: &ActiveEventLoop,
        platform: &str,
    ) -> Result<Option<Interface>, String> {
        use glutin::{config::ConfigTemplateBuilder, display::GetGlDisplay, prelude::GlDisplay};
        let (_, config) = glutin_winit::DisplayBuilder::new()
            .build(event_loop, ConfigTemplateBuilder::new(), |mut configs| {
                configs.next().expect("glutin offers at least one config")
            })
            .map_err(|e| format!("GL display: {e}"))?;
        let display = config.display();
        let egl = matches!(display, glutin::display::Display::Egl(_));
        if egl != (platform == "EGL") {
            return Err(format!(
                "the window uses {platform} and this display does not"
            ));
        }
        // GLX hands out a pointer for any name: only EGL may answer for EGL.
        Ok(Interface::new_load_with_cstr(|name| {
            if !egl && name.to_bytes().starts_with(b"egl") {
                return std::ptr::null();
            }
            display.get_proc_address(name)
        }))
    }

    struct Host<'a> {
        book: FontBook,
        event_loop: &'a ActiveEventLoop,
        share: GlShare,
        window: Rc<Window>,
        /// Always there except while the context is replaced.
        gl: Option<GlWindow>,
        /// The Skia context made here, if any (a clone; `gl` has the other).
        context: Option<gpu::DirectContext>,
        options: Options,
        size: (f64, f64),
        scale: f64,
        trace: Rc<RefCell<Trace>>,
    }

    impl<'a> Host<'a> {
        fn open(
            event_loop: &'a ActiveEventLoop,
            options: Options,
            trace: Rc<RefCell<Trace>>,
        ) -> Result<Self, String> {
            let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
            trace.borrow_mut().phase("fonts");
            let share = GlShare::new();
            let attrs = Window::default_attributes()
                .with_title("Stavro Graphics first launch report")
                .with_inner_size(LogicalSize::new(VIEW.0, VIEW.1))
                .with_resizable(true);
            let gl = share.window(event_loop, attrs, false)?;
            trace.borrow_mut().phase("window and GL context");
            let window = gl.window().clone();
            let scale = window.scale_factor();
            let mut host = Self {
                book,
                event_loop,
                share,
                window,
                gl: Some(gl),
                context: None,
                options,
                size: VIEW,
                scale,
                trace,
            };
            host.replace_context()?;
            Ok(host)
        }

        /// Draw this window with a Skia context of our own, over the same GL
        /// context. The library's stays, unused: it never draws.
        fn replace_context(&mut self) -> Result<(), String> {
            if self.options.stock {
                return Ok(());
            }
            let gl = self.gl.as_mut().ok_or("no GL window")?;
            gl.make_current()?;
            let platform = gl.info().platform;
            let interface = gl_functions(self.event_loop, platform)?.ok_or_else(|| {
                format!("no GL functions for Skia here ({platform}): only the option stock works")
            })?;
            let mut context = direct_contexts::make_gl(interface, &self.options.context())
                .ok_or("Skia refused the GL context")?;
            context.set_resource_cache_limit(CACHE_LIMIT);
            let (samples, stencil) = (gl.info().samples, gl.info().stencil_bits);
            let old = gl.surface_ref();
            let surface = backend::gl_surface(
                context.clone(),
                (old.width(), old.height()),
                samples.into(),
                stencil.into(),
                old.device_scale(),
            )
            .map_err(|e| e.to_string())?;
            *gl.surface() = surface;
            self.context = Some(context);
            self.trace.borrow_mut().phase("Skia context");
            Ok(())
        }

        /// Close the GL context the ordinary way and make a new one. Nothing
        /// that holds a GPU image may be alive.
        fn renew(&mut self) -> Result<(), String> {
            self.context = None;
            self.gl = None;
            self.trace.borrow_mut().phase("GL context destroyed");
            self.attach()
        }

        fn attach(&mut self) -> Result<(), String> {
            let gl = self
                .share
                .attach(self.event_loop, self.window.clone(), false)?;
            self.gl = Some(gl);
            self.trace.borrow_mut().phase("new GL context");
            self.replace_context()
        }

        fn px(&self) -> (u32, u32) {
            let px = |v: f64| ((v * self.scale).round() as u32).max(1);
            (px(self.size.0), px(self.size.1))
        }

        /// As the demo's GPU host draws a frame of the suite.
        fn draw(&mut self, chart: &mut FixtureChart) -> Result<(), String> {
            let (w, h) = self.px();
            let gl = self.gl.as_mut().ok_or("no GL window")?;
            gl.make_current()?;
            if (gl.surface_ref().width(), gl.surface_ref().height()) != (w, h) {
                gl.resize(w, h, self.scale)?;
            }
            let surface = gl.surface();
            chart
                .refresh_caches(&mut surface.offscreen(&self.book), self.scale)
                .map_err(|e| format!("offscreen: {e}"))?;
            surface.clear(BACKDROP);
            chart.render(&mut surface.painter(&self.book));
            let errors = surface.take_errors();
            if !errors.is_empty() {
                return Err(format!("paint errors: {errors:?}"));
            }
            if !surface.finish() {
                return Err("the GPU did not finish the frame".into());
            }
            Ok(())
        }

        fn wait_for_size(&self) -> Result<(), String> {
            let want = self.px();
            let end = Instant::now() + Duration::from_secs(2);
            loop {
                let have = self.window.inner_size();
                if have.width >= want.0 && have.height >= want.1 {
                    return Ok(());
                }
                if Instant::now() > end {
                    return Err(format!(
                        "the window is {} x {} pixels and the suite needs {} x {}",
                        have.width, have.height, want.0, want.1
                    ));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        /// A short tour of the document in a chart of its own: open it,
        /// sparks, three pans, a stroke, a pinch, fit, the spread, one page
        /// turn, back. The gestures are the suite's. Returns the frames at
        /// the end of each gesture if `capture`.
        fn tour(&mut self, capture: bool) -> Result<Vec<(String, Pixels)>, String> {
            let mut t = Tour {
                chart: FixtureChart::new(&ChartConfig::bundled(VIEW.0 - 48., 16.), &self.book)
                    .map_err(|e| format!("chart: {e}"))?,
                now: Duration::from_secs(1),
                shots: Vec::new(),
                capture,
            };
            t.chart.set_text_measure(Rc::new(self.book.clone()));
            t.chart.set_view(Rect(0., 0., VIEW.0, VIEW.1));
            self.resize(VIEW.0, VIEW.1)?;
            self.present(&mut t.chart)?;
            t.shot(self, "chart")?;
            t.frame(self, &Input::Key("7"))?;
            t.settle(self)?;
            if !t.chart.document_open() {
                return Err("key 7 did not open the document".into());
            }
            t.shot(self, "document")?;
            let mut last = "";
            for step in workload(0) {
                let Step::Input(input, g) = step else {
                    continue;
                };
                let name = GESTURES[g % 100];
                // One key turn of the eight.
                if !TOUR.contains(&name) || g / 1000 > 1 {
                    continue;
                }
                if name != last {
                    if !last.is_empty() {
                        t.settle(self)?;
                        t.shot(self, last)?;
                    }
                    last = name;
                }
                t.frame(self, &input)?;
                if name == "sparks" {
                    for _ in 0..3 {
                        t.frame(self, &Input::Pan(Point(0., -600.)))?;
                    }
                }
            }
            t.settle(self)?;
            t.shot(self, last)?;
            // Its page pictures go before the context may.
            if let Some(doc) = t.chart.document_mut() {
                doc.purge();
            }
            Ok(t.shots)
        }
    }

    struct Tour {
        chart: FixtureChart,
        now: Duration,
        shots: Vec<(String, Pixels)>,
        capture: bool,
    }

    impl Tour {
        fn frame(&mut self, host: &mut Host, input: &Input) -> Result<(), String> {
            self.now += DT;
            let animating = self.chart.animating();
            let event = match *input {
                Input::Key(k) => Event::Key(k),
                Input::Pan(delta) => Event::Pan { delta },
                Input::Zoom(anchor, factor) => Event::Zoom { anchor, factor },
                Input::Scroll(delta) => Event::Scroll { delta },
                Input::Pen(phase, at, pressure) => Event::Pointer(pen(phase, at, pressure)),
                Input::SpreadTouch(..) => return Err("the tour has no finger".into()),
            };
            dispatch(&mut self.chart, event, self.now);
            if animating {
                dispatch(&mut self.chart, Event::Frame, self.now);
            }
            host.present(&mut self.chart)
        }

        fn settle(&mut self, host: &mut Host) -> Result<(), String> {
            for _ in 0..SETTLE {
                if !self.chart.animating() {
                    return Ok(());
                }
                self.now += DT;
                dispatch(&mut self.chart, Event::Frame, self.now);
                host.present(&mut self.chart)?;
            }
            Err("the tour did not come to rest".into())
        }

        fn shot(&mut self, host: &mut Host, name: &str) -> Result<(), String> {
            if self.capture {
                let pixels = host.capture(&mut self.chart)?;
                self.shots.push((name.into(), pixels));
            }
            Ok(())
        }
    }

    fn pen(phase: PointerPhase, at: Point, pressure: f64) -> PointerSample {
        PointerSample::new(PointerId(77), PointerKind::Pen, phase, at).with_pressure(pressure)
    }

    /// Our Skia context goes before the GL context it draws with, as in
    /// `renew`. Fields drop in the order they are declared, which would be the
    /// other way round: on Windows (NVIDIA) the process then never ended.
    impl Drop for Host<'_> {
        fn drop(&mut self) {
            self.context = None;
            self.gl = None;
        }
    }

    impl PerfHost for Host<'_> {
        fn target(&self) -> Option<Target> {
            Target::native_demo()
        }
        fn description(&self) -> String {
            format!("first launch diagnostic, {:?}", self.options)
        }
        fn device_scale(&self) -> f64 {
            self.scale
        }
        fn resize(&mut self, w: f64, h: f64) -> Result<(), String> {
            if (w, h) != self.size {
                let _ = self.window.request_inner_size(LogicalSize::new(w, h));
            }
            self.size = (w, h);
            Ok(())
        }
        fn present(&mut self, chart: &mut FixtureChart) -> Result<(), String> {
            let t0 = Instant::now();
            self.draw(chart)?;
            self.gl.as_mut().ok_or("no GL window")?.present()?;
            self.trace.borrow_mut().present(t0.elapsed());
            Ok(())
        }
        fn capture(&mut self, chart: &mut FixtureChart) -> Result<Pixels, String> {
            self.wait_for_size()?;
            // A frame first: the back buffer takes the window's new size at
            // a swap.
            self.present(chart)?;
            self.draw(chart)?;
            let pixels = self.gl.as_mut().and_then(|g| g.surface().pixels());
            pixels.ok_or_else(|| "cannot read the framebuffer back".into())
        }
        fn lose(&mut self) -> Result<Loss, String> {
            self.trace.borrow_mut().phase("before the context loss");
            // As the library does with its own context.
            if let Some(mut c) = self.context.take() {
                c.abandon();
            }
            self.share.lose();
            self.gl = None;
            self.trace.borrow_mut().phase("context lost");
            self.attach()?;
            Ok(Loss::Recovered)
        }
        fn memory(&mut self) -> Memory {
            let s = self.gl.as_ref().map(GlWindow::surface_ref);
            let r = Reading::now();
            self.trace.borrow_mut().note(r);
            Memory {
                process_mb: (r.resident > 0.).then_some(r.resident),
                gpu_bytes: s.map(GlSurface::gpu_resource_bytes),
                gpu_count: s.map(GlSurface::gpu_resource_count),
            }
        }
        fn offscreen_stats(&self) -> OffscreenStats {
            self.gl
                .as_ref()
                .map(|g| g.surface_ref().offscreen_stats())
                .unwrap_or_default()
        }
    }

    // ---- suite ----------------------------------------------------------

    fn suite(
        event_loop: &ActiveEventLoop,
        options: Options,
        captures: Option<&str>,
        trace: Rc<RefCell<Trace>>,
    ) -> Result<Value, String> {
        let cache_before = shader_cache();
        let mut host = Host::open(event_loop, options, trace.clone())?;
        let gl = host.gl.as_ref().map(|g| g.info().clone());
        let t0 = Instant::now();
        if options.early {
            host.tour(false)?;
            trace.borrow_mut().phase("tour");
        }
        if options.renew {
            host.renew()?;
        }
        // What the options add to a window's cold create, at most.
        let added = t0.elapsed();
        let book = host.book.clone();
        let mut v = perf_check::run(&mut host, &book, perf_check::runs_from_env())?;
        trace.borrow_mut().phase("suite");
        let first_launch = json!({
            "judged": false,
            "options": format!("{options:?}"),
            "gl": gl.map(|g| json!([g.platform, g.api, g.version])),
            "contexts_made": host.share.contexts_made(),
            "added_ms": round(added.as_secs_f64() * 1000.),
            // Before the captures below, which are not part of the figures.
            "memory": trace.borrow().json(),
            "shader_cache": {"before": cache_before, "after": shader_cache()},
        });
        v["first_launch"] = first_launch;
        if let Some(path) = captures {
            let shots = host.tour(true)?;
            std::fs::write(path, pack(&shots)).map_err(|e| format!("{path}: {e}"))?;
        }
        Ok(v)
    }

    // ---- captures -------------------------------------------------------

    /// `name width height` on a line, then the pixels, for each frame.
    fn pack(shots: &[(String, Pixels)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, p) in shots {
            out.extend(format!("{name} {} {}\n", p.width, p.height).bytes());
            out.extend(&p.data);
        }
        out
    }

    fn unpack(mut b: &[u8]) -> Result<Vec<(String, Pixels)>, String> {
        let mut shots = Vec::new();
        while !b.is_empty() {
            let end = b.iter().position(|&c| c == b'\n').ok_or("no header")?;
            let head = std::str::from_utf8(&b[..end]).map_err(|e| e.to_string())?;
            let mut words = head.split(' ');
            let (Some(name), Some(w), Some(h)) = (words.next(), words.next(), words.next()) else {
                return Err(format!("bad header {head:?}"));
            };
            let size = |s: &str| s.parse::<u32>().map_err(|e| format!("{head:?}: {e}"));
            let (width, height) = (size(w)?, size(h)?);
            let len = width as usize * height as usize * 4;
            let data = b.get(end + 1..end + 1 + len).ok_or("a frame is cut off")?;
            let data = data.to_vec();
            shots.push((
                name.to_owned(),
                Pixels {
                    width,
                    height,
                    data,
                },
            ));
            b = &b[end + 1 + len..];
        }
        if shots.is_empty() {
            return Err("no frames".into());
        }
        Ok(shots)
    }

    /// Per frame: how many colour values differ, and by how much at most.
    fn compare(a: &str, b: &str) -> Result<Value, String> {
        let load = |p: &str| -> Result<_, String> {
            let bytes = std::fs::read(p).map_err(|e| format!("{p}: {e}"))?;
            unpack(&bytes).map_err(|e| format!("{p}: {e}"))
        };
        let (a, b) = (load(a)?, load(b)?);
        if a.len() != b.len() {
            return Err(format!("{} frames against {}", a.len(), b.len()));
        }
        let mut out = Vec::new();
        for ((name, x), (other, y)) in a.iter().zip(&b) {
            if name != other {
                return Err(format!("frame {name} against {other}"));
            }
            let d = pixel_diff(x, y).ok_or_else(|| format!("{name}: sizes differ"))?;
            out.push(json!({
                "frame": name, "values": x.data.len(), "differing": d.0, "largest": d.1,
            }));
        }
        Ok(json!({"compare": out}))
    }

    // ---- probe ----------------------------------------------------------

    /// A shader no cache has seen: `nonce` becomes constants of its source.
    fn unseen(nonce: u64) -> String {
        let c = |shift: u32| (nonce.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> shift & 0xffff) as f64;
        format!(
            "half4 main(float2 p) {{
                float a = p.x * {:.6} + {:.6};
                for (int i = 0; i < 4; i++) {{ a = sin(a * {:.6} + p.y) + float(i); }}
                return half4(half3(fract(float3(a, a * 2.0, p.y))), 1.0);
            }}",
            0.001 + c(0) / 65536.,
            c(16) / 65536.,
            1. + c(32) / 65536.
        )
    }

    fn compile(host: &mut Host, nonces: std::ops::Range<u64>, name: &str) -> Result<Value, String> {
        let gl = host.gl.as_ref().ok_or("no GL window")?;
        gl.make_current()?;
        let context = host.context.as_mut().ok_or("no Skia context")?;
        let info = ImageInfo::new_n32_premul((64, 64), None);
        let mut surface = gpu::surfaces::render_target(
            context,
            gpu::Budgeted::Yes,
            &info,
            None,
            None,
            None,
            None,
            None,
        )
        .ok_or("no render target")?;
        let mut each = Vec::new();
        for nonce in nonces {
            let effect = RuntimeEffect::make_for_shader(unseen(nonce), None)?;
            let shader = effect
                .make_shader(Data::new_empty(), &[], None)
                .ok_or("no shader")?;
            let mut paint = Paint::default();
            paint.set_shader(shader);
            let t0 = Instant::now();
            surface.canvas().draw_paint(&paint);
            context
                .flush_submit_and_sync_cpu()
                .map_err(|e| format!("{e:?}"))?;
            let took = t0.elapsed();
            let r = Reading::now();
            host.trace.borrow_mut().note(r);
            let mut v = r.json();
            v["took_ms"] = round(took.as_secs_f64() * 1000.).into();
            each.push(v);
        }
        drop(surface);
        host.trace.borrow_mut().phase(name);
        Ok(json!({"programs": name, "each": each}))
    }

    fn probe(
        event_loop: &ActiveEventLoop,
        count: u64,
        trace: Rc<RefCell<Trace>>,
    ) -> Result<Value, String> {
        let cache_before = shader_cache();
        let mut host = Host::open(event_loop, Options::default(), trace.clone())?;
        let wait = |name: &str| {
            std::thread::sleep(Duration::from_secs(3));
            trace.borrow_mut().phase(name);
        };
        wait("3 s after the context");
        let base = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos() as u64;
        let first = base..base + count;
        let second = base + count..base + 2 * count;
        let mut passes = vec![compile(&mut host, first.clone(), "unseen")?];
        wait("3 s after the programs");
        host.renew()?;
        passes.push(compile(&mut host, second, "unseen, in a new context")?);
        host.renew()?;
        passes.push(compile(&mut host, first, "seen, in a third context")?);
        wait("3 s after the last");
        Ok(json!({
            "judged": false, "count": count, "passes": passes,
            "memory": trace.borrow().json(),
            "shader_cache": {"before": cache_before, "after": shader_cache()},
        }))
    }

    // ---- the program ----------------------------------------------------

    enum Mode {
        Suite(Options, Option<String>),
        Probe(u64),
    }

    struct App {
        mode: Mode,
        trace: Rc<RefCell<Trace>>,
        report: Option<Result<Value, String>>,
    }

    impl ApplicationHandler for App {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.report.is_none() {
                self.trace.borrow_mut().phase("event loop");
                let trace = self.trace.clone();
                self.report = Some(match &self.mode {
                    Mode::Suite(o, captures) => suite(event_loop, *o, captures.as_deref(), trace),
                    Mode::Probe(count) => probe(event_loop, *count, trace),
                });
                event_loop.exit();
            }
        }
        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }

    pub fn run() -> Result<(), String> {
        let trace = Rc::new(RefCell::new(Trace::new()));
        let args: Vec<String> = std::env::args().skip(1).collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let (mode, out) = match args[..] {
            ["suite", o, out] => (Mode::Suite(Options::parse(o)?, None), out),
            ["suite", o, out, c] => (Mode::Suite(Options::parse(o)?, Some(c.into())), out),
            ["probe", n, out] => {
                let n: u64 = n.parse().map_err(|e| format!("{n}: {e}"))?;
                (Mode::Probe(n.clamp(1, 1000)), out)
            }
            ["compare", a, b] => {
                println!("{}", compare(a, b)?);
                return Ok(());
            }
            _ => {
                return Err("usage: first_launch suite OPTIONS OUT.json [CAPTURES] | \
                            probe COUNT OUT.json | compare CAPTURES CAPTURES"
                    .into())
            }
        };
        let event_loop = EventLoop::new().map_err(|e| format!("event loop: {e}"))?;
        let mut app = App {
            mode,
            trace,
            report: None,
        };
        event_loop
            .run_app(&mut app)
            .map_err(|e| format!("event loop: {e}"))?;
        let v = app.report.ok_or("the window never opened")??;
        std::fs::write(out, format!("{v:#}\n")).map_err(|e| format!("{out}: {e}"))?;
        let memory = v.get("first_launch").unwrap_or(&v)["memory"]["peak"].clone();
        println!("{}", json!({"peak": memory, "suite_pass": v["pass"]}));
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn options_are_read_and_nonsense_is_refused() {
            let o = Options::parse("reduced+renew").unwrap();
            assert!(o.reduced && o.early && o.renew && !o.paths && !o.stock);
            assert_eq!(Options::parse("default").unwrap(), Options::default());
            assert!(Options::parse("reduce").is_err());
            assert!(Options::parse("").is_err());
            assert!(Options::parse("stock+reduced").is_err());
            assert!(Options::parse("stock+renew").is_ok());
        }

        #[test]
        fn only_the_named_options_change_the_context() {
            let c = Options::default().context();
            let d = gpu::ContextOptions::default();
            assert_eq!(c.reduced_shader_variations, d.reduced_shader_variations);
            assert_eq!(c.internal_multisample_count, d.internal_multisample_count);
            assert!(!d.reduced_shader_variations && d.internal_multisample_count > 0);
            let c = Options::parse("reduced").unwrap().context();
            assert!(c.reduced_shader_variations && !c.disable_tessellation_path_renderer);
        }

        #[test]
        fn captures_survive_the_file_and_a_cut_file_is_refused() {
            let p = |v: u8| Pixels {
                width: 2,
                height: 1,
                // 10 is a line break: the reader must not stop at it.
                data: vec![10, v, 0, 255, 10, 10, 10, 255],
            };
            let bytes = pack(&[("a".into(), p(1)), ("b".into(), p(2))]);
            let back = unpack(&bytes).unwrap();
            assert_eq!(back.len(), 2);
            assert_eq!(back[1].1.data, p(2).data);
            assert_eq!(pixel_diff(&back[0].1, &back[1].1), Some((1, 1)));
            assert!(unpack(&bytes[..bytes.len() - 1]).is_err());
            assert!(unpack(&[]).is_err());
        }

        #[test]
        fn a_nonce_is_a_program_of_its_own() {
            let shaders: std::collections::HashSet<_> = (0..100).map(unseen).collect();
            assert_eq!(shaders.len(), 100);
            assert!(RuntimeEffect::make_for_shader(unseen(7), None).is_ok());
            // The control: the check does see a shader that does not compile.
            assert!(RuntimeEffect::make_for_shader("half4 main() {}", None).is_err());
        }
    }
}

fn main() -> Result<(), String> {
    #[cfg(any(windows, target_os = "linux"))]
    return diagnostic::run();
    #[cfg(not(any(windows, target_os = "linux")))]
    Err("the desktop GPU renderer is for Windows and Linux".into())
}
