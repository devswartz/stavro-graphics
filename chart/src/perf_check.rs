//! The M10 performance suite (`--perf-check`), shared by every target: the
//! demo binary's real window (Windows, Linux, macOS), the macOS app through
//! the FFI, and the wasm build in the browser on both renderers. It drives
//! the deterministic 100-page document ([crate::doc]) through the chart's
//! own [View](stavro_application::View) entry points on a controlled 60 Hz
//! clock, and the host presents every frame the view asks for on its real
//! surface ([PerfHost]). Wall time is measured around each frame and each
//! input; the clock the view sees is controlled, so the workload is the same
//! on every target and every run.
//!
//! One run of the workload ([workload]):
//!
//! 1. **Sparks** (M2): 24 markers on their own tracks, while
//! 2. **scrolling the whole document** with direct pans to the end (a second
//!    burst of sparks half way), then `Home` (an eased jump over 100 pages);
//! 3. **annotating**: four pen strokes with pressure on the top page;
//! 4. **zooming**: a pinch in and out at two anchors (fractional samples, one
//!    per frame; the cache re-renders once when the pinch rests), the eased
//!    `+` and `-` keys, `0` to fit;
//! 5. **wheel scrolling** (eased steps);
//! 6. **resizing** to four sizes and back (the host recreates its surface);
//! 7. **turning pages** (M7): the spread, six `Q`, two `A` and one drag turn
//!    from the right edge, back to the scroll;
//! 8. a **growth sample**, then **resource loss and recovery**: every cached
//!    page is dropped and the host loses its surfaces (WebGL 2: the context,
//!    through `WEBGL_lose_context`; CPU: the target and offscreen pool are
//!    recreated); the frame after recovery must record the same draw ops and
//!    the same pixels, with every annotation.
//!
//! The suite runs [RUNS] times in one process ([runs_from_env] for more);
//! annotations accumulate. The figures and the budgets they are judged against are in
//! `docs/M10-BUDGETS.md` (committed before this file).

use crate::chart::{ChartConfig, FixtureChart};
use crate::doc::{DocView, GAP, PAGE, PAGES, PAGE_BUDGET};
use serde_json::{json, Value};
use stavro_application::{
    dispatch, Event, PointerId, PointerKind, PointerPhase, PointerSample, View,
};
use stavro_graphics::recording::Surface;
use stavro_graphics::{cache::CacheStats, Point, Rect};
use stavro_graphics_skia::{FontBook, OffscreenPool, OffscreenStats, Pixels, RasterSurface};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Runs of the workload in one process (M10 asks for at least three).
pub const RUNS: usize = 3;
/// The controlled clock's frame period.
pub const DT: Duration = Duration::from_nanos(16_666_667);
/// The view the workload starts and ends at (logical units).
pub const VIEW: (f64, f64) = (1024., 768.);
/// Window sizes of the resize gesture, ending where it started.
pub const SIZES: [(f64, f64); 4] = [(800., 600.), (1280., 900.), (640., 900.), VIEW];
/// Memory is sampled every this many frames (and at each run's end).
pub const SAMPLE_EVERY: u64 = 10;
/// Allowed growth of process memory from the end of run 2 to the end of
/// the last run (MB).
pub const GROWTH_MB: f64 = 8.;
/// macOS real-leak guard: the Core Animation region's resident size may
/// not rise by more than this from the end of run 2 to the end of any later
/// run (MB). A leaked layer holding a frame adds about 3 MB per run.
pub const CORE_ANIMATION_FLAT_MB: f64 = 0.25;
/// Idle is checked over this much controlled time after the last run.
pub const IDLE: Duration = Duration::from_secs(2);
/// Background outside the pages.
pub const BACKDROP: [u8; 4] = [226, 224, 220, 255];
const SETTLE_LIMIT: u32 = 900;
/// Slow frames listed in the report.
pub const SLOWEST: usize = 12;

/// A budgeted target (`docs/M10-BUDGETS.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Windows,
    Linux,
    MacosDemo,
    MacosApp,
    /// The iPad app on a device: the macOS app's numbers (the nearest CI
    /// target), with RSS for growth because `vmmap` does not exist there.
    IpadApp,
    WebGl,
    WebCpu,
}

/// One target's budget row. Times in ms, memory in MB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Budget {
    pub median: f64,
    pub p95: f64,
    pub p99: f64,
    pub first: f64,
    pub steady: f64,
    /// RSS on native targets, the wasm heap on the web.
    pub memory_mb: f64,
    pub gpu_mb: Option<f64>,
}

impl Target {
    pub fn name(self) -> &'static str {
        match self {
            Target::Windows => "windows",
            Target::Linux => "linux",
            Target::MacosDemo => "macos-demo",
            Target::MacosApp => "macos-app",
            Target::IpadApp => "ipad-app",
            Target::WebGl => "web-gl",
            Target::WebCpu => "web-cpu",
        }
    }

    /// The demo binary's target on this OS.
    pub fn native_demo() -> Option<Target> {
        match std::env::consts::OS {
            "windows" => Some(Target::Windows),
            "linux" => Some(Target::Linux),
            "macos" => Some(Target::MacosDemo),
            _ => None,
        }
    }

    /// What the growth budget ([GROWTH_MB]) is judged on: the process's
    /// physical footprint on macOS (departure 13 in `docs/M10-BUDGETS.md`:
    /// RSS there also counts malloc pages freed and kept resident but
    /// clean), read without the medium zone's dirty pages plus the rise in
    /// live malloc bytes (departure 15, [memory_growth]); process memory
    /// ([Self::memory_kind]) elsewhere.
    pub fn growth_metric(self) -> &'static str {
        match self {
            Target::MacosDemo | Target::MacosApp => "phys_footprint",
            _ => self.memory_kind(),
        }
    }

    /// What "memory" means on this target.
    pub fn memory_kind(self) -> &'static str {
        match self {
            Target::WebGl | Target::WebCpu => "wasm_heap",
            _ => "rss",
        }
    }

    pub fn budget(self) -> Budget {
        let b = |median, p95, p99, first, steady, memory_mb, gpu_mb| Budget {
            median,
            p95,
            p99,
            first,
            steady,
            memory_mb,
            gpu_mb,
        };
        match self {
            Target::Windows | Target::Linux => b(25., 50., 100., 100., 33., 192., None),
            Target::MacosDemo | Target::MacosApp | Target::IpadApp => {
                b(33., 66., 120., 120., 50., 320., None)
            }
            Target::WebGl => b(16., 50., 100., 150., 33., 256., Some(160.)),
            Target::WebCpu => b(120., 200., 300., 300., 150., 288., None),
        }
    }
}

/// Memory figures a host can read. Process memory is RSS natively and the
/// wasm heap on the web.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Memory {
    pub process_mb: Option<f64>,
    pub gpu_bytes: Option<usize>,
    pub gpu_count: Option<usize>,
}

/// What [PerfHost::lose] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loss {
    /// The resources are gone and recreated; draw on.
    Recovered,
    /// The loss completes asynchronously (WebGL): call
    /// [PerfRun::advance] again once the host has recovered
    /// ([PerfHost::recover] is called first).
    Pending,
}

/// A host's side of the suite: a real surface, its memory, and its loss.
pub trait PerfHost {
    /// The budget row, or `None` (an unbudgeted run: tests, other OSes).
    fn target(&self) -> Option<Target>;
    /// The host and renderer, for the report.
    fn description(&self) -> String;
    /// Pixels per logical unit.
    fn device_scale(&self) -> f64;
    /// Make the drawing area `w` x `h` logical units (resize the window
    /// or canvas, recreating the surface as the platform requires).
    fn resize(&mut self, w: f64, h: f64) -> Result<(), String>;
    /// Refresh the chart's caches, render it and present the pixels.
    fn present(&mut self, chart: &mut FixtureChart) -> Result<(), String>;
    /// Present and read the frame back (tests only; counted as a readback).
    fn capture(&mut self, chart: &mut FixtureChart) -> Result<Pixels, String>;
    /// Lose the host's graphics resources (surface, offscreen surfaces).
    fn lose(&mut self) -> Result<Loss, String>;
    /// Rebuild after a [Loss::Pending] loss completed.
    fn recover(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn memory(&mut self) -> Memory;
    fn offscreen_stats(&self) -> OffscreenStats;
    /// CPU model, logical cores and RAM.
    fn machine(&self) -> Value {
        machine()
    }
    /// Where a host's frames spent their time (diagnostic, unbudgeted).
    fn phases(&self) -> Value {
        Value::Null
    }
}

/// An input of the workload (owned, so the workload is plain data).
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Key(&'static str),
    Pan(Point),
    Zoom(Point, f64),
    Scroll(Point),
    /// A pen sample in view units.
    Pen(PointerPhase, Point, f64),
    /// A finger sample in the spread's page units (resolved through the
    /// spread transform when it is sent).
    SpreadTouch(PointerPhase, Point),
}

/// One step of the workload.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// One input in its own frame, as part of gesture `.1`.
    Input(Input, usize),
    /// Direct pans by `.0` per frame until the scroll stops at the end,
    /// with sparks after `.1` pans; gestures from `.2`.
    PanToEnd(f64, usize, usize),
    /// Frames until the view asks for no more.
    Settle,
    /// Resize the host to `w` x `h`, gesture `.2`.
    Resize(f64, f64, usize),
    /// End of a run: sample growth.
    EndRun(usize),
    /// Resource loss and recovery, compared with the frame before.
    Recovery(usize),
}

/// Gesture names, indexed by the numbers in [Step]; the same per run.
/// One of the slowest frames: its time, run (0-based), gesture, frame
/// number and the page renders and mesh draws it did.
struct Slow {
    ms: f64,
    run: usize,
    gesture: Option<usize>,
    frame: u64,
    work: (u64, u64),
}

pub const GESTURES: [&str; 19] = [
    "sparks",
    "scroll",
    "sparks-mid",
    "home",
    "stroke-1",
    "stroke-2",
    "stroke-3",
    "stroke-4",
    "pinch-in",
    "pinch-out",
    "zoom-key-in",
    "zoom-key-out",
    "fit",
    "wheel",
    "resize",
    "spread",
    "turn-key",
    "turn-drag",
    "scroll-back",
];

fn gesture(name: &str) -> usize {
    GESTURES.iter().position(|g| *g == name).expect("gesture")
}

/// The scripted input of run `run` (0-based). Gestures are numbered
/// `run * 100 + index`, so a gesture's first input is known per run; key
/// turns and resizes are one gesture per input.
pub fn workload(run: usize) -> Vec<Step> {
    let g = |name: &str| run * 100 + gesture(name);
    let mut s = vec![
        Step::Input(Input::Key("p"), g("sparks")),
        Step::PanToEnd(600., 110, g("scroll")),
        Step::Settle,
        Step::Input(Input::Key("Home"), g("home")),
        Step::Settle,
    ];
    // Four pen strokes on the top page, a little lower each run.
    for k in 0..4 {
        let id = g(&format!("stroke-{}", k + 1));
        let y0 = 180. + 110. * k as f64 + 9. * run as f64;
        let x0 = 120. + 40. * k as f64;
        let n = 30;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let at = Point(x0 + 560. * t, y0 + 28. * (t * 9.).sin());
            let phase = match i {
                0 => PointerPhase::Down,
                _ if i == n => PointerPhase::Up,
                _ => PointerPhase::Move,
            };
            s.push(Step::Input(Input::Pen(phase, at, 0.35 + 0.5 * t), id));
        }
        s.push(Step::Settle);
    }
    for _ in 0..24 {
        s.push(Step::Input(
            Input::Zoom(Point(300., 200.), 1.06),
            g("pinch-in"),
        ));
    }
    s.push(Step::Settle);
    for _ in 0..24 {
        s.push(Step::Input(
            Input::Zoom(Point(700., 500.), 1. / 1.06),
            g("pinch-out"),
        ));
    }
    s.push(Step::Settle);
    s.push(Step::Input(Input::Key("+"), g("zoom-key-in")));
    s.push(Step::Settle);
    s.push(Step::Input(Input::Key("-"), g("zoom-key-out")));
    s.push(Step::Settle);
    s.push(Step::Input(Input::Key("0"), g("fit")));
    s.push(Step::Settle);
    for _ in 0..6 {
        s.push(Step::Input(Input::Scroll(Point(0., 400.)), g("wheel")));
        s.push(Step::Settle);
    }
    // Resizes and key turns: one gesture per input (each is cold).
    for (k, (w, h)) in SIZES.into_iter().enumerate() {
        s.push(Step::Resize(w, h, g("resize") + 1000 * (k + 1)));
        s.push(Step::Settle);
    }
    s.push(Step::Input(Input::Key("b"), g("spread")));
    s.push(Step::Settle);
    for k in 0..8 {
        let key = if k < 6 { "q" } else { "a" };
        s.push(Step::Input(Input::Key(key), g("turn-key") + 1000 * (k + 1)));
        s.push(Step::Settle);
    }
    let grab = Point(PAGE.0 - 20., PAGE.1 * 0.6);
    let to = Point(-PAGE.0 * 0.6, PAGE.1 * 0.5);
    let n = 20;
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let at = Point(grab.0 + (to.0 - grab.0) * t, grab.1 + (to.1 - grab.1) * t);
        let phase = match i {
            0 => PointerPhase::Down,
            _ if i == n => PointerPhase::Up,
            _ => PointerPhase::Move,
        };
        s.push(Step::Input(Input::SpreadTouch(phase, at), g("turn-drag")));
    }
    s.push(Step::Settle);
    s.push(Step::Input(Input::Key("b"), g("scroll-back")));
    s.push(Step::Settle);
    s.push(Step::EndRun(run));
    s.push(Step::Recovery(run));
    s
}

/// What the suite has to show when it is done or paused.
pub enum Progress {
    /// Waiting for an asynchronous resource loss ([Loss::Pending]).
    Pending,
    /// The report (`pass` is false when a budget or check failed).
    Done(Value),
}

/// The frame before a loss, kept until the recovered frame is drawn.
struct Before {
    run: usize,
    ops: Vec<String>,
    pixels: Pixels,
    strokes: usize,
    annotations: u64,
    dropped: usize,
}

#[derive(Default)]
struct Culling {
    frames: u64,
    spread_frames: u64,
    painted_max: usize,
    laid_out: u64,
    violations: Vec<String>,
}

/// The suite's state between [PerfRun::advance] calls.
pub struct PerfRun {
    chart: FixtureChart,
    runs: usize,
    steps: Vec<Step>,
    pos: usize,
    now: Duration,
    frames: Vec<Vec<f64>>,
    first: Vec<(usize, f64)>,
    steady: Vec<f64>,
    /// Per drawn frame: ms from the frame's start to the host's present
    /// (input dispatch and the view's update; diagnostic, unbudgeted).
    before_present: Vec<f64>,
    /// Frame times by the last gesture started (diagnostic, unbudgeted).
    by_gesture: std::collections::BTreeMap<&'static str, Vec<f64>>,
    seen: HashSet<usize>,
    frame_count: u64,
    peak_process: f64,
    peak_gpu: usize,
    max_cache_bytes: usize,
    growth: Vec<Value>,
    culling: Culling,
    recovery: Vec<Value>,
    pending: Option<Before>,
    /// Offscreen counters of pools the host gave up in losses.
    retired: OffscreenStats,
    open_ms: f64,
    started: Option<Instant>,
    machine: Value,
    failures: Vec<String>,
    view: (f64, f64),
    inputs: u64,
    /// The gesture the last input belonged to (frames after it, while the
    /// view animates, are attributed to it).
    last_gesture: Option<usize>,
    /// The slowest frames: (ms, run, gesture, frame index).
    slow: Vec<Slow>,
    /// Page renders and mesh draws of the last presented frame.
    work: (u64, u64),
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// Nearest-rank percentile of an unsorted sample (0 when empty).
pub fn percentile(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let k = ((p / 100. * s.len() as f64).ceil() as usize).clamp(1, s.len());
    s[k - 1]
}

fn round2(v: f64) -> f64 {
    (v * 100.).round() / 100.
}

fn summary(v: &[f64]) -> Value {
    json!({
        "count": v.len(),
        "median": round2(percentile(v, 50.)),
        "p95": round2(percentile(v, 95.)),
        "p99": round2(percentile(v, 99.)),
        "max": round2(v.iter().copied().fold(0., f64::max)),
    })
}

fn cache_json(c: &CacheStats) -> Value {
    json!({
        "hits": c.hits, "misses": c.misses, "inserts": c.inserts,
        "evictions": c.evictions, "refused": c.refused, "purged": c.purged,
        "entries": c.entries, "bytes": c.bytes,
    })
}

fn offscreen_json(o: &OffscreenStats) -> Value {
    json!({
        "renders": o.renders, "surfaces_created": o.surfaces_created,
        "surfaces_reused": o.surfaces_reused, "live_surfaces": o.live_surfaces,
    })
}

/// Recorded ops as text with image identities removed: after a loss the
/// cache holds new images of the same pixel size, which must draw the same.
pub fn normalized_ops(view: &dyn View) -> Vec<String> {
    let mut s = Surface::default();
    view.render(&mut s.painter());
    s.ops
        .iter()
        .map(|op| {
            let t = format!("{op:?}");
            // `Image(<id> WxH px @s)` -> `Image(WxH px @s)`.
            let mut out = String::with_capacity(t.len());
            let mut rest = t.as_str();
            while let Some(k) = rest.find("Image(") {
                out.push_str(&rest[..k + 6]);
                rest = &rest[k + 6..];
                let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 && rest[digits..].starts_with(' ') {
                    rest = &rest[digits + 1..];
                }
            }
            out.push_str(rest);
            out
        })
        .collect()
}

/// Bytes that differ and the largest channel difference.
pub fn pixel_diff(a: &Pixels, b: &Pixels) -> Option<(usize, u8)> {
    if (a.width, a.height) != (b.width, b.height) {
        return None;
    }
    let mut n = 0;
    let mut max = 0;
    for (x, y) in a.data.iter().zip(&b.data) {
        let d = x.abs_diff(*y);
        if d > 0 {
            n += 1;
            max = max.max(d);
        }
    }
    Some((n, max))
}

impl PerfRun {
    /// A fresh chart with the document closed, and the whole workload.
    pub fn new(fonts: &FontBook, runs: usize) -> Result<Self, String> {
        let mut chart = FixtureChart::new(&ChartConfig::bundled(VIEW.0 - 48., 16.), fonts)
            .map_err(|e| format!("chart: {e}"))?;
        chart.set_text_measure(Rc::new(fonts.clone()));
        chart.set_view(Rect(0., 0., VIEW.0, VIEW.1));
        let steps = (0..runs).flat_map(workload).collect();
        Ok(Self {
            chart,
            runs,
            steps,
            pos: 0,
            now: Duration::from_secs(1),
            frames: vec![Vec::new(); runs],
            first: Vec::new(),
            steady: Vec::new(),
            before_present: Vec::new(),
            by_gesture: Default::default(),
            seen: HashSet::new(),
            frame_count: 0,
            peak_process: 0.,
            peak_gpu: 0,
            max_cache_bytes: 0,
            growth: Vec::new(),
            culling: Culling::default(),
            recovery: Vec::new(),
            pending: None,
            retired: OffscreenStats::default(),
            open_ms: 0.,
            started: None,
            machine: Value::Null,
            failures: Vec::new(),
            view: VIEW,
            inputs: 0,
            last_gesture: None,
            slow: Vec::new(),
            work: (0, 0),
        })
    }

    pub fn chart(&self) -> &FixtureChart {
        &self.chart
    }

    fn work_counts(&self) -> (u64, u64) {
        self.chart.document().map_or((0, 0), DocView::work_counts)
    }

    fn doc(&self) -> Result<&DocView, String> {
        self.chart
            .document()
            .ok_or_else(|| "the document is not open".into())
    }

    fn run_of_step(&self) -> usize {
        self.steps[..self.pos.min(self.steps.len())]
            .iter()
            .filter(|s| matches!(s, Step::Recovery(_)))
            .count()
            .min(self.runs - 1)
    }

    /// Run until the workload ends or the host's loss is asynchronous.
    pub fn advance(&mut self, host: &mut dyn PerfHost) -> Result<Progress, String> {
        if self.started.is_none() {
            self.started = Some(Instant::now());
            self.machine = host.machine();
            host.resize(VIEW.0, VIEW.1)?;
            host.present(&mut self.chart)?;
            // Open the document (key 7): generation, first layouts and
            // the first page renders, timed separately.
            let t0 = Instant::now();
            let r = dispatch(&mut self.chart, Event::Key("7"), self.now);
            if !r.handled || self.chart.document().is_none() {
                return Err("key 7 did not open the document".into());
            }
            host.present(&mut self.chart)?;
            self.open_ms = ms(t0.elapsed());
            self.settle(host, 0)?;
        }
        if let Some(before) = self.pending.take() {
            host.recover()?;
            self.after_loss(host, before)?;
            self.pos += 1;
        }
        while self.pos < self.steps.len() {
            let step = self.steps[self.pos].clone();
            let run = self.run_of_step();
            match step {
                Step::Input(input, g) => {
                    self.tick(host, Some((input, g)), run)?;
                }
                Step::PanToEnd(dy, sparks_at, g) => self.pan_to_end(host, dy, sparks_at, g, run)?,
                Step::Settle => self.settle(host, run)?,
                Step::Resize(w, h, g) => {
                    let t0 = Instant::now();
                    host.resize(w, h)?;
                    self.view = (w, h);
                    self.chart.set_view(Rect(0., 0., w, h));
                    self.now += DT;
                    host.present(&mut self.chart)?;
                    let took = ms(t0.elapsed());
                    self.frames[run].push(took);
                    self.latency(g, took);
                    self.after_frame(host)?;
                }
                Step::EndRun(r) => self.end_run(host, r)?,
                Step::Recovery(r) => {
                    if self.before_loss(host, r)? == Loss::Pending {
                        return Ok(Progress::Pending);
                    }
                    let before = self.pending.take().ok_or("no frame before the loss")?;
                    self.after_loss(host, before)?;
                }
            }
            self.pos += 1;
        }
        Ok(Progress::Done(self.report(host)?))
    }

    /// Keep the [SLOWEST] frames with the gesture they belong to, so a slow
    /// frame's cause is visible in the report.
    fn note_slow(&mut self, took: f64, run: usize) {
        if self.slow.len() == SLOWEST && self.slow.last().is_some_and(|s| s.ms >= took) {
            return;
        }
        let at = self.slow.partition_point(|s| s.ms >= took);
        self.slow.insert(
            at,
            Slow {
                ms: took,
                run,
                gesture: self.last_gesture,
                frame: self.frame_count,
                work: self.work,
            },
        );
        self.slow.truncate(SLOWEST);
    }

    fn latency(&mut self, gesture: usize, took: f64) {
        if self.seen.insert(gesture) {
            self.first.push((gesture, took));
        } else {
            self.steady.push(took);
        }
    }

    /// One frame of the controlled clock: the input (if any), the frame
    /// callback if the view asked for one, then a present if anything
    /// changed. Returns whether it presented.
    fn tick(
        &mut self,
        host: &mut dyn PerfHost,
        input: Option<(Input, usize)>,
        run: usize,
    ) -> Result<bool, String> {
        self.now += DT;
        let now = self.now;
        let t0 = Instant::now();
        let animating = self.chart.animating();
        let mut redraw = false;
        let mut gesture = None;
        if let Some((input, g)) = input {
            self.inputs += 1;
            gesture = Some(g);
            let r = match input {
                Input::Key(k) => dispatch(&mut self.chart, Event::Key(k), now),
                Input::Pan(d) => dispatch(&mut self.chart, Event::Pan { delta: d }, now),
                Input::Zoom(anchor, factor) => {
                    dispatch(&mut self.chart, Event::Zoom { anchor, factor }, now)
                }
                Input::Scroll(d) => dispatch(&mut self.chart, Event::Scroll { delta: d }, now),
                Input::Pen(phase, at, pressure) => {
                    let s = PointerSample::new(PointerId(77), PointerKind::Pen, phase, at)
                        .with_pressure(pressure);
                    dispatch(&mut self.chart, Event::Pointer(s), now)
                }
                Input::SpreadTouch(phase, q) => {
                    let at = self.doc()?.spread_transform().to_view(q);
                    let s = PointerSample::new(PointerId(78), PointerKind::Touch, phase, at);
                    dispatch(&mut self.chart, Event::Pointer(s), now)
                }
            };
            redraw |= r.redraw;
        }
        if animating {
            redraw |= dispatch(&mut self.chart, Event::Frame, now).redraw;
        }
        if !redraw {
            return Ok(false);
        }
        let work0 = self.work_counts();
        self.before_present.push(ms(t0.elapsed()));
        host.present(&mut self.chart)?;
        let took = ms(t0.elapsed());
        let work1 = self.work_counts();
        self.work = (work1.0 - work0.0, work1.1 - work0.1);
        self.frames[run].push(took);
        if gesture.is_some() {
            self.last_gesture = gesture;
        }
        let name = self
            .last_gesture
            .and_then(|g| GESTURES.get(g % 100).copied())
            .unwrap_or("none");
        self.by_gesture.entry(name).or_default().push(took);
        self.note_slow(took, run);
        if let Some(g) = gesture {
            self.latency(g, took);
        }
        self.after_frame(host)?;
        Ok(true)
    }

    fn settle(&mut self, host: &mut dyn PerfHost, run: usize) -> Result<(), String> {
        let mut n = 0;
        while self.chart.animating() {
            if n >= SETTLE_LIMIT {
                return Err(format!(
                    "the document did not come to rest (step {})",
                    self.pos
                ));
            }
            self.tick(host, None, run)?;
            n += 1;
        }
        Ok(())
    }

    fn pan_to_end(
        &mut self,
        host: &mut dyn PerfHost,
        dy: f64,
        sparks_at: usize,
        g: usize,
        run: usize,
    ) -> Result<(), String> {
        let sparks = g - gesture("scroll") + gesture("sparks-mid");
        for k in 0..2000 {
            let before = self.doc()?.transform();
            if k == sparks_at {
                self.tick(host, Some((Input::Key("p"), sparks)), run)?;
            }
            self.tick(host, Some((Input::Pan(Point(0., -dy)), g)), run)?;
            let doc = self.doc()?;
            if doc.transform() == before {
                if doc.visible_pages().end != PAGES {
                    return Err("the scroll stopped before the last page".into());
                }
                return Ok(());
            }
        }
        Err("the scroll never reached the end".into())
    }

    /// Culling, cache bound and memory, after every presented frame.
    fn after_frame(&mut self, host: &mut dyn PerfHost) -> Result<(), String> {
        self.frame_count += 1;
        let doc = self.chart.document().ok_or("the document closed")?;
        let painted = doc.painted_pages();
        let laid = doc.take_laid_out();
        let stats = doc.stats();
        self.max_cache_bytes = self.max_cache_bytes.max(stats.page_cache.bytes);
        self.culling.painted_max = self.culling.painted_max.max(painted.len());
        self.culling.laid_out += laid.len() as u64;
        let mut bad = Vec::new();
        if doc.spread() {
            self.culling.spread_frames += 1;
            let c = doc.current();
            let ok = |i: usize| i + 2 >= c && i <= c + 2;
            bad.extend(painted.iter().chain(&laid).filter(|&&i| !ok(i)));
            if painted.len() > 3 {
                bad.push(usize::MAX);
            }
        } else {
            self.culling.frames += 1;
            // The pages meeting the view, computed here from the transform
            // (independently of the document's own culling).
            let t = doc.transform();
            let Rect(vx, vy, vw, vh) = doc.view();
            let tol = 0.5;
            let meets = |i: usize| {
                let y0 = t.offset.1 + i as f64 * (PAGE.1 + GAP) * t.scale;
                let y1 = y0 + PAGE.1 * t.scale;
                let x0 = t.offset.0;
                let x1 = x0 + PAGE.0 * t.scale;
                y0 < vy + vh + tol && y1 > vy - tol && x0 < vx + vw + tol && x1 > vx - tol
            };
            let shown: Vec<usize> = (0..PAGES).filter(|&i| meets(i)).collect();
            bad.extend(painted.iter().filter(|&&i| !meets(i)));
            // A layout may serve the one prefetched neighbour.
            let (lo, hi) = match (shown.first(), shown.last()) {
                (Some(&a), Some(&b)) => (a.saturating_sub(1), b + 1),
                _ => (0, 0),
            };
            bad.extend(laid.iter().filter(|&&i| i < lo || i > hi));
        }
        if !bad.is_empty() && self.culling.violations.len() < 10 {
            self.culling.violations.push(format!(
                "frame {}: painted {painted:?}, laid out {laid:?}",
                self.frame_count
            ));
        }
        if self.frame_count.is_multiple_of(SAMPLE_EVERY) {
            self.sample_memory(host);
        }
        Ok(())
    }

    fn sample_memory(&mut self, host: &mut dyn PerfHost) -> Memory {
        let m = host.memory();
        if let Some(p) = m.process_mb {
            self.peak_process = self.peak_process.max(p);
        }
        if let Some(g) = m.gpu_bytes {
            self.peak_gpu = self.peak_gpu.max(g);
        }
        m
    }

    fn end_run(&mut self, host: &mut dyn PerfHost, run: usize) -> Result<(), String> {
        let m = self.sample_memory(host);
        let d = self.doc()?.stats();
        let o = host.offscreen_stats();
        let vm = vm_summary();
        self.growth.push(json!({
            "run": run + 1,
            "frames": self.frames[run].len(),
            "frame_ms": summary(&self.frames[run]),
            "cache_entries": d.page_cache.entries,
            "cache_bytes": d.page_cache.bytes,
            "live_surfaces": o.live_surfaces,
            "layout_entries": d.layout_cache.entries,
            "process_mb": m.process_mb.map(round2),
            "phys_footprint_mb": vm.as_ref().map(|v| v["phys_footprint_mb"].clone()),
            "vm": vm,
            "gpu_bytes": m.gpu_bytes,
            "gpu_count": m.gpu_count,
            "strokes": d.strokes,
            "annotations": d.annotations,
            "turns_completed": d.turns_completed,
        }));
        Ok(())
    }

    fn before_loss(&mut self, host: &mut dyn PerfHost, run: usize) -> Result<Loss, String> {
        self.settle(host, run)?;
        host.present(&mut self.chart)?;
        let ops = normalized_ops(&self.chart);
        let pixels = host.capture(&mut self.chart)?;
        let o = host.offscreen_stats();
        self.retired.renders += o.renders;
        self.retired.surfaces_created += o.surfaces_created;
        self.retired.surfaces_reused += o.surfaces_reused;
        let doc = self
            .chart
            .document_mut()
            .ok_or("the document is not open")?;
        let s = doc.stats();
        let dropped = doc.purge();
        self.pending = Some(Before {
            run,
            ops,
            pixels,
            strokes: s.strokes,
            annotations: s.annotations,
            dropped,
        });
        host.lose()
    }

    fn after_loss(&mut self, host: &mut dyn PerfHost, b: Before) -> Result<(), String> {
        let t0 = Instant::now();
        host.present(&mut self.chart)?;
        let recovery_ms = ms(t0.elapsed());
        let ops = normalized_ops(&self.chart);
        let pixels = host.capture(&mut self.chart)?;
        let s = self.doc()?.stats();
        let diff = pixel_diff(&b.pixels, &pixels);
        let ops_equal = ops == b.ops;
        let first_diff = (!ops_equal).then(|| {
            let k = ops
                .iter()
                .zip(&b.ops)
                .position(|(a, b)| a != b)
                .unwrap_or(ops.len().min(b.ops.len()));
            json!({
                "index": k, "before": b.ops.get(k), "after": ops.get(k),
                "len_before": b.ops.len(), "len_after": ops.len(),
            })
        });
        let pass = ops_equal
            && diff == Some((0, 0))
            && s.strokes == b.strokes
            && s.annotations == b.annotations;
        if !pass {
            self.failures.push(format!(
                "recovery in run {} did not restore the frame",
                b.run + 1
            ));
        }
        self.recovery.push(json!({
            "run": b.run + 1,
            "pass": pass,
            "cached_pages_dropped": b.dropped,
            "ops": b.ops.len(),
            "ops_equal": ops_equal,
            "first_op_difference": first_diff,
            "pixel_bytes_differing": diff.map(|d| d.0),
            "pixel_max_difference": diff.map(|d| d.1),
            "frame_px": [pixels.width, pixels.height],
            "strokes": [b.strokes, s.strokes],
            "annotations": [b.annotations, s.annotations],
            "recovery_frame_ms": round2(recovery_ms),
        }));
        let _ = self.doc()?.take_laid_out();
        Ok(())
    }

    fn report(&mut self, host: &mut dyn PerfHost) -> Result<Value, String> {
        // Idle: the controlled clock runs 2 s with nothing sent.
        let mut idle_frames = 0;
        let mut t = Duration::ZERO;
        while t < IDLE {
            t += DT;
            self.now += DT;
            if self.chart.animating() {
                idle_frames += 1;
                dispatch(&mut self.chart, Event::Frame, self.now);
            }
        }
        let m = self.sample_memory(host);
        let all: Vec<f64> = self.frames.iter().flatten().copied().collect();
        let first: Vec<f64> = self.first.iter().map(|f| f.1).collect();
        let (slowest_g, slowest) =
            self.first
                .iter()
                .copied()
                .fold((0, 0.), |a, b| if b.1 > a.1 { b } else { a });
        let d = self.doc()?.stats();
        let o = host.offscreen_stats();
        let offscreen = OffscreenStats {
            renders: self.retired.renders + o.renders,
            surfaces_created: self.retired.surfaces_created + o.surfaces_created,
            surfaces_reused: self.retired.surfaces_reused + o.surfaces_reused,
            live_surfaces: o.live_surfaces,
        };
        let mut checks = Vec::new();
        let mut check = |name: &str, pass: bool, measured: Value, budget: Value| {
            checks
                .push(json!({"check": name, "pass": pass, "measured": measured, "budget": budget}));
        };
        // The document is as large as M10 asks.
        check(
            "document",
            d.pages == 100
                && d.chars >= 100_000
                && d.vector_objects >= 3000
                && d.seeded_strokes >= 300
                && d.images >= 30
                && d.layout_errors == 0,
            json!({"pages": d.pages, "chars": d.chars, "vector_objects": d.vector_objects,
                   "seeded_strokes": d.seeded_strokes, "images": d.images,
                   "layout_errors": d.layout_errors}),
            json!("100 pages, >= 100000 chars, thousands of vector objects, hundreds of strokes, images"),
        );
        let runs = self.runs as u64;
        check(
            "workload",
            d.turns_completed >= 9 * runs
                && d.annotations >= 4 * runs
                && d.sparks_started >= 2 * runs,
            json!({"turns_completed": d.turns_completed, "turns_cancelled": d.turns_cancelled,
                   "annotations": d.annotations, "sparks_started": d.sparks_started,
                   "inputs": self.inputs, "frames": all.len()}),
            json!("every run turns 9 pages, adds 4 strokes, starts 2 spark bursts"),
        );
        if let Some(target) = host.target() {
            let b = target.budget();
            let median = percentile(&all, 50.);
            let p95 = percentile(&all, 95.);
            let p99 = percentile(&all, 99.);
            check(
                "frame_median",
                median <= b.median,
                json!(round2(median)),
                json!(b.median),
            );
            check("frame_p95", p95 <= b.p95, json!(round2(p95)), json!(b.p95));
            check("frame_p99", p99 <= b.p99, json!(round2(p99)), json!(b.p99));
            // Frame time follows the runner's CPU model (SwiftShader runs the
            // web's GL on it), so a miss names it.
            if median > b.median || p95 > b.p95 || p99 > b.p99 {
                self.failures.push(format!(
                    "frame time over budget on {}: median {} ms (≤ {}), p95 {} ms (≤ {}), p99 {} ms (≤ {})",
                    runner_cpu(&self.machine),
                    round2(median),
                    b.median,
                    round2(p95),
                    b.p95,
                    round2(p99),
                    b.p99
                ));
            }
            let f95 = percentile(&first, 95.);
            check(
                "latency_first_p95",
                f95 <= b.first,
                json!(round2(f95)),
                json!(b.first),
            );
            let st = percentile(&self.steady, 50.);
            check(
                "latency_steady_median",
                st <= b.steady,
                json!(round2(st)),
                json!(b.steady),
            );
            let mem_ok = self.peak_process > 0. && self.peak_process <= b.memory_mb;
            check(
                &format!("peak_{}", target.memory_kind()),
                mem_ok,
                json!(round2(self.peak_process)),
                json!(b.memory_mb),
            );
            if let Some(gpu) = b.gpu_mb {
                let g = self.peak_gpu as f64 / 1_048_576.;
                check("peak_gpu", g <= gpu, json!(round2(g)), json!(gpu));
            }
        }
        let pc = d.page_cache;
        check(
            "cache",
            self.max_cache_bytes <= PAGE_BUDGET && pc.evictions > 0 && pc.hits > pc.misses,
            json!({"peak_bytes": self.max_cache_bytes, "evictions": pc.evictions,
                   "hits": pc.hits, "misses": pc.misses}),
            json!({"peak_bytes_max": PAGE_BUDGET, "evictions": "> 0", "hits": "> misses"}),
        );
        check(
            "culling",
            self.culling.violations.is_empty(),
            json!({"scroll_frames": self.culling.frames, "spread_frames": self.culling.spread_frames,
                   "painted_max": self.culling.painted_max, "pages_laid_out": self.culling.laid_out,
                   "violations": self.culling.violations}),
            json!("painted pages meet the view; layouts only for those and one neighbour"),
        );
        // Growth: runs 2..N identical caches, GPU count flat, memory bounded.
        let plateau = self.growth.get(1..).unwrap_or_default();
        let same = |k: &str| plateau.windows(2).all(|w| w[0][k] == w[1][k]);
        let gpu_flat = plateau.windows(2).all(|w| {
            match (w[0]["gpu_count"].as_u64(), w[1]["gpu_count"].as_u64()) {
                (Some(a), Some(b)) => b <= a,
                _ => true,
            }
        });
        let metric = host.target().map_or("process", Target::growth_metric);
        let mg = memory_growth(metric, plateau);
        let mut measured = json!({"runs": self.runs, "metric": metric, "growth_mb": mg.judged.map(round2),
               "process_growth_mb": mg.process.map(round2),
               "process_mb": plateau.iter().map(|v| v["process_mb"].clone()).collect::<Vec<_>>(),
               "phys_footprint_growth_mb": mg.footprint.map(round2),
               "phys_footprint_mb": plateau.iter().map(|v| v["phys_footprint_mb"].clone()).collect::<Vec<_>>(),
               "cache_entries": plateau.iter().map(|v| v["cache_entries"].clone()).collect::<Vec<_>>(),
               "cache_bytes": plateau.iter().map(|v| v["cache_bytes"].clone()).collect::<Vec<_>>(),
               "live_surfaces": plateau.iter().map(|v| v["live_surfaces"].clone()).collect::<Vec<_>>(),
               "gpu_count": plateau.iter().map(|v| v["gpu_count"].clone()).collect::<Vec<_>>()});
        let mut budget = json!({"runs": ">= 3", "runs 2..N": "identical cache entries, bytes, live surfaces; GPU count not rising",
               "metric": metric, "growth_mb_max": GROWTH_MB});
        if metric == "phys_footprint" {
            measured["rule"] = json!(
                "departure 15: footprint less MALLOC_MEDIUM dirty, plus max(0, live malloc bytes)"
            );
            measured["footprint_less_medium_growth_mb"] =
                json!(mg.footprint_less_medium.map(round2));
            measured["malloc_allocated_growth_mb"] = json!(mg.malloc_allocated.map(round2));
            measured["core_animation_mb"] = json!(mg.core_animation);
            measured["core_animation_rise_mb"] = json!(mg.core_animation_rise.map(round2));
            budget["core_animation_rise_mb_max"] = json!(CORE_ANIMATION_FLAT_MB);
        }
        check(
            "growth",
            self.runs >= 3
                && same("cache_entries")
                && same("cache_bytes")
                && same("live_surfaces")
                && gpu_flat
                && mg.ok,
            measured,
            budget,
        );
        check(
            "recovery",
            self.recovery.len() == self.runs && self.recovery.iter().all(|r| r["pass"] == true),
            json!(self.recovery.len()),
            json!("every run: ops equal, raster difference 0, annotations kept"),
        );
        check("idle", idle_frames == 0, json!(idle_frames), json!(0));
        let pass = self.failures.is_empty() && checks.iter().all(|c| c["pass"] == true);
        let target = host.target();
        Ok(json!({
            "suite": "m10-perf",
            "pass": pass,
            "target": target.map(Target::name),
            "host": host.description(),
            "device_scale": host.device_scale(),
            "machine": self.machine,
            "host_phases": host.phases(),
            "budget": target.map(|t| {
                let b = t.budget();
                json!({"frame_median": b.median, "frame_p95": b.p95, "frame_p99": b.p99,
                       "latency_first_p95": b.first, "latency_steady_median": b.steady,
                       "memory_kind": t.memory_kind(), "memory_mb": b.memory_mb, "gpu_mb": b.gpu_mb})
            }),
            "runs": self.runs,
            "view": [VIEW.0, VIEW.1],
            "open_document_ms": round2(self.open_ms),
            "wall_seconds": round2(self.started.map_or(0., |s| s.elapsed().as_secs_f64())),
            "frame_ms": summary(&all),
            "before_present_ms": summary(&self.before_present),
            "frame_ms_by_gesture": self.by_gesture.iter().map(|(g, v)| (g.to_string(), summary(v))).collect::<serde_json::Map<_, _>>(),
            "slowest_frames": self.slow.iter().map(|s| json!({
                "ms": round2(s.ms),
                "run": s.run + 1,
                "gesture": s.gesture.and_then(|g| GESTURES.get(g % 100).copied()),
                "frame": s.frame,
                "page_renders": s.work.0,
                "mesh_draws": s.work.1,
            })).collect::<Vec<_>>(),
            "latency_ms": {
                "first": {
                    "gestures": first.len(),
                    "median": round2(percentile(&first, 50.)),
                    "p95": round2(percentile(&first, 95.)),
                    "max": round2(slowest),
                    "slowest_gesture": GESTURES.get(slowest_g % 100).copied(),
                },
                "steady": {
                    "samples": self.steady.len(),
                    "median": round2(percentile(&self.steady, 50.)),
                    "p95": round2(percentile(&self.steady, 95.)),
                },
            },
            "memory": {
                "kind": target.map(Target::memory_kind),
                "peak_process_mb": round2(self.peak_process),
                "end_process_mb": m.process_mb.map(round2),
                "peak_gpu_mb": m.gpu_bytes.map(|_| round2(self.peak_gpu as f64 / 1_048_576.)),
            },
            "cache": {
                "page_budget_bytes": PAGE_BUDGET,
                "page": cache_json(&d.page_cache),
                "peak_bytes": self.max_cache_bytes,
                "layout": cache_json(&d.layout_cache),
                "offscreen": offscreen_json(&offscreen),
                "renders": d.renders, "prefetches": d.prefetches,
                "cached_draws": d.cached_draws, "stale_draws": d.stale_draws,
                "direct_draws": d.direct_draws, "mesh_draws": d.mesh_draws,
            },
            "growth": self.growth,
            "recovery": self.recovery,
            "idle": {"seconds": IDLE.as_secs_f64(), "frames_requested": idle_frames},
            "checks": checks,
            "failures": self.failures,
        }))
    }
}

/// Run the whole suite on a host whose losses are synchronous.
pub fn run(host: &mut dyn PerfHost, fonts: &FontBook, runs: usize) -> Result<Value, String> {
    let mut suite = PerfRun::new(fonts, runs)?;
    loop {
        match suite.advance(host)? {
            Progress::Done(v) => return Ok(v),
            Progress::Pending => host.recover()?,
        }
    }
}

/// The runner's CPU model and core count, for failure messages.
pub fn runner_cpu(machine: &Value) -> String {
    let cpu = machine["cpu"].as_str().unwrap_or("an unknown CPU");
    match machine["logical_cores"].as_u64() {
        Some(n) if n > 0 => format!("{cpu} ({n} logical cores)"),
        _ => cpu.to_owned(),
    }
}

/// CPU model, logical cores and total RAM of this machine, read at run time.
pub fn machine() -> Value {
    let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
    let (cpu, ram) = cpu_and_ram();
    json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "cpu": cpu,
        "logical_cores": cores,
        "ram_gb": ram.map(|b| round2(b / 1_073_741_824.)),
    })
}

#[cfg(target_os = "linux")]
fn cpu_and_ram() -> (Option<String>, Option<f64>) {
    let cpu = std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|s| {
        s.lines()
            .find(|l| l.starts_with("model name"))
            .and_then(|l| l.split(':').nth(1))
            .map(|v| v.trim().to_owned())
    });
    let ram = std::fs::read_to_string("/proc/meminfo").ok().and_then(|s| {
        s.lines()
            .find(|l| l.starts_with("MemTotal:"))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|kb| kb.parse::<f64>().ok())
            .map(|kb| kb * 1024.)
    });
    (cpu, ram)
}

#[cfg(target_os = "macos")]
fn cpu_and_ram() -> (Option<String>, Option<f64>) {
    let sysctl = |k: &str| {
        std::process::Command::new("sysctl")
            .args(["-n", k])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_owned())
    };
    let cpu = sysctl("machdep.cpu.brand_string");
    let ram = sysctl("hw.memsize").and_then(|s| s.parse().ok());
    (cpu, ram)
}

#[cfg(target_os = "windows")]
fn cpu_and_ram() -> (Option<String>, Option<f64>) {
    let ps = |cmd: &str| {
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", cmd])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    let cpu = ps("(Get-CimInstance Win32_Processor | Select-Object -First 1).Name")
        .or_else(|| std::env::var("PROCESSOR_IDENTIFIER").ok());
    let ram = ps("(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory")
        .and_then(|s| s.parse().ok());
    (cpu, ram)
}

/// The memory half of the growth check, over the end-of-run samples of runs
/// 2..N. `metric` is [Target::growth_metric] (`"process"` unbudgeted).
#[derive(Debug, Clone, PartialEq)]
pub struct MemoryGrowth {
    /// Growth of the judged metric from the first to the last sample.
    pub judged: Option<f64>,
    pub process: Option<f64>,
    /// Raw physical footprint growth (reported; macOS).
    pub footprint: Option<f64>,
    /// Growth of the footprint less the `MALLOC_MEDIUM` region's dirty
    /// pages (macOS, departure 15).
    pub footprint_less_medium: Option<f64>,
    /// Growth of the live malloc bytes, every zone (`vmmap` "BYTES
    /// ALLOCATED", the zones' `TOTAL` row; macOS, departure 15).
    pub malloc_allocated: Option<f64>,
    /// The Core Animation region's resident MB per sample (macOS).
    pub core_animation: Vec<Option<f64>>,
    /// Its largest rise over the first sample.
    pub core_animation_rise: Option<f64>,
    /// Within [GROWTH_MB] (and, on macOS, the leak guard holds).
    pub ok: bool,
}

pub fn memory_growth(metric: &str, plateau: &[Value]) -> MemoryGrowth {
    let grew = |key: &str| match (
        plateau.first().and_then(|v| v[key].as_f64()),
        plateau.last().and_then(|v| v[key].as_f64()),
    ) {
        (Some(a), Some(b)) => Some(b - a),
        _ => None,
    };
    let process = grew("process_mb");
    let footprint = grew("phys_footprint_mb");
    // Departure 15: freed medium-zone blocks stay dirty until libmalloc
    // returns them, so the raw footprint at a run's end swings by tens of
    // MB with identical live bytes. Judge the footprint without that
    // region, plus any rise in live malloc bytes (so a leak of medium
    // blocks still counts). No `MALLOC_MEDIUM` region means no such pages.
    let less_medium = |v: &Value| {
        let fp = v["phys_footprint_mb"].as_f64()?;
        let regions = v["vm"]["regions"].as_object()?;
        let medium = regions
            .get("MALLOC_MEDIUM")
            .map_or(Some(0.), |r| r["dirty_mb"].as_f64())?;
        Some(fp - medium)
    };
    let allocated = |v: &Value| v["vm"]["malloc_zones"]["TOTAL"]["allocated_mb"].as_f64();
    let delta = |f: &dyn Fn(&Value) -> Option<f64>| match (
        plateau.first().and_then(f),
        plateau.last().and_then(f),
    ) {
        (Some(a), Some(b)) => Some(b - a),
        _ => None,
    };
    let footprint_less_medium = delta(&less_medium);
    let malloc_allocated = delta(&allocated);
    let live = footprint_less_medium
        .zip(malloc_allocated)
        .map(|(f, a)| f + a.max(0.));
    let core_animation: Vec<Option<f64>> = plateau
        .iter()
        .map(|v| v["vm"]["regions"]["CoreAnimation"]["resident_mb"].as_f64())
        .collect();
    let core_animation_rise = match core_animation.split_first() {
        Some((Some(first), rest)) if rest.iter().all(Option::is_some) => {
            Some(rest.iter().flatten().fold(0f64, |m, v| m.max(v - first)))
        }
        _ => None,
    };
    // macOS (departures 13 and 15 in docs/M10-BUDGETS.md): growth is judged
    // on the physical footprint less the medium zone's dirty pages, plus
    // the rise in live malloc bytes; a missing reading fails rather than
    // passing unjudged, and the Core Animation region must stay flat (a
    // leaked layer is real memory the footprint might hide behind churn).
    let (judged, ok) = if metric == "phys_footprint" {
        (
            live,
            live.is_some_and(|g| g <= GROWTH_MB)
                && core_animation_rise.is_some_and(|r| r <= CORE_ANIMATION_FLAT_MB),
        )
    } else {
        (process, process.is_none_or(|g| g <= GROWTH_MB))
    };
    MemoryGrowth {
        judged,
        process,
        footprint,
        footprint_less_medium,
        malloc_allocated,
        core_animation,
        core_animation_rise,
        ok,
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn cpu_and_ram() -> (Option<String>, Option<f64>) {
    (None, None)
}

/// Runs for this process: `STAVRO_PERF_RUNS` when set (a diagnostic, to see
/// whether memory plateaus over more repetitions; clamped to 3..=12), else
/// [RUNS]. The growth budget is judged the same way at any count: from the
/// end of run 2 to the end of the last run.
pub fn runs_from_env() -> usize {
    std::env::var("STAVRO_PERF_RUNS")
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .map_or(RUNS, |n| n.clamp(RUNS, 12))
}

/// Diagnostic only: `STAVRO_PERF_PRESENT` changes how frames are handed to
/// the OS, to separate the memory of presenting from everything else. With
/// `skip`, every frame is rasterised and read out but never presented; other
/// values are read by the host (the macOS app's `image` makes each frame's
/// `CGImage` but does not set it on the layer). Any such run is unbudgeted
/// (its target is `None`).
pub fn present_override() -> Option<String> {
    std::env::var("STAVRO_PERF_PRESENT")
        .ok()
        .filter(|v| !v.is_empty())
}

/// `STAVRO_PERF_PRESENT=skip` (see [present_override]).
pub fn skip_present() -> bool {
    present_override().is_some_and(|v| v == "skip")
}

/// macOS: this process's memory as the kernel and malloc account it, read
/// at the end of each run with `vmmap -summary` on our own pid (another
/// process, outside every timed frame): the physical footprint (what
/// Activity Monitor and jetsam use), resident and dirty size per region
/// type, and per malloc zone the bytes allocated against the bytes it holds
/// resident. On the macOS targets the growth check judges the footprint
/// and the Core Animation region ([Target::growth_metric]); a missing
/// summary fails that check. `None` elsewhere, when `STAVRO_PERF_VMMAP=0`
/// (diagnostic), or when vmmap cannot run.
pub fn vm_summary() -> Option<Value> {
    if std::env::var("STAVRO_PERF_VMMAP").is_ok_and(|v| v == "0") {
        return None;
    }
    vm_summary_os()
}

#[cfg(target_os = "macos")]
fn vm_summary_os() -> Option<Value> {
    let pid = std::process::id().to_string();
    let out = std::process::Command::new("/usr/bin/vmmap")
        .args(["-summary", &pid])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| parse_vmmap(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(not(target_os = "macos"))]
fn vm_summary_os() -> Option<Value> {
    None
}

/// A vmmap size (`12.5M`, `640K`, `0K`, `1.2G`, `512B`, `0`) in MB.
fn vmmap_mb(s: &str) -> Option<f64> {
    let (num, unit) = match s.char_indices().last()? {
        (i, c) if c.is_ascii_alphabetic() => (&s[..i], c),
        _ => (s, 'B'),
    };
    let v: f64 = num.parse().ok()?;
    let scale = match unit {
        'B' => 1. / 1_048_576.,
        'K' => 1. / 1024.,
        'M' => 1.,
        'G' => 1024.,
        'T' => 1_048_576.,
        _ => return None,
    };
    Some(v * scale)
}

/// The parts of `vmmap -summary` the growth diagnosis needs.
pub fn parse_vmmap(text: &str) -> Value {
    #[derive(PartialEq)]
    enum Table {
        None,
        Regions,
        Zones,
    }
    let mut table = Table::None;
    let mut footprint = None;
    let mut footprint_peak = None;
    let mut regions = serde_json::Map::new();
    let mut zones = serde_json::Map::new();
    // The first column always carries a unit (`0K`), so a number in a
    // region's name (`Memory Tag 253`) is not taken for one.
    let first_value = |t: &[&str]| {
        t.iter()
            .position(|w| w.ends_with(|c: char| c.is_ascii_alphabetic()) && vmmap_mb(w).is_some())
    };
    for line in text.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("Physical footprint (peak):") {
            footprint_peak = vmmap_mb(v.trim());
        } else if let Some(v) = t.strip_prefix("Physical footprint:") {
            footprint = vmmap_mb(v.trim());
        } else if t.starts_with("REGION TYPE") {
            table = Table::Regions;
        } else if t.starts_with("MALLOC ZONE") {
            table = Table::Zones;
        } else if t.is_empty() {
            table = Table::None;
        } else if table != Table::None && !t.starts_with('=') {
            let words: Vec<&str> = t.split_whitespace().collect();
            let Some(i) = first_value(&words).filter(|&i| i > 0) else {
                continue;
            };
            let name = words[..i].join(" ");
            let v = &words[i..];
            let col = |k: usize| v.get(k).and_then(|w| vmmap_mb(w)).map(round2);
            match table {
                // VIRTUAL RESIDENT DIRTY SWAPPED VOLATILE NONVOL EMPTY COUNT
                Table::Regions => {
                    regions.insert(
                        name,
                        json!({"virtual_mb": col(0), "resident_mb": col(1),
                               "dirty_mb": col(2), "swapped_mb": col(3)}),
                    );
                }
                // VIRTUAL RESIDENT DIRTY SWAPPED COUNT ALLOCATED FRAG %FRAG REGIONS
                Table::Zones => {
                    zones.insert(
                        name,
                        json!({"virtual_mb": col(0), "resident_mb": col(1),
                               "dirty_mb": col(2), "swapped_mb": col(3),
                               "allocations": v.get(4).and_then(|w| w.parse::<u64>().ok()),
                               "allocated_mb": col(5), "frag_mb": col(6)}),
                    );
                }
                Table::None => {}
            }
        }
    }
    json!({
        "phys_footprint_mb": footprint.map(round2),
        "phys_footprint_peak_mb": footprint_peak.map(round2),
        "regions": regions,
        "malloc_zones": zones,
    })
}

/// A headless CPU host: Skia raster into a surface it keeps between frames
/// (recreated on resize and on loss), with the pixels read out as a window
/// or app would take them. The FFI (macOS app) and the tests use it.
pub struct CpuHost<'a> {
    fonts: &'a FontBook,
    size: (f64, f64),
    scale: f64,
    surface: Option<RasterSurface>,
    pool: OffscreenPool,
    target: Option<Target>,
    description: String,
    memory: Box<dyn FnMut() -> Option<f64> + 'a>,
    present: Option<Presenter<'a>>,
    /// Surfaces created for the frame (resize and loss recreate it).
    pub surfaces: u64,
}

/// Hands a finished frame (pixels, device scale) to the platform: the
/// macOS app shows it in its window through the FFI.
pub type Presenter<'a> = Box<dyn FnMut(Pixels, f64) -> Result<(), String> + 'a>;

impl<'a> CpuHost<'a> {
    pub fn new(
        fonts: &'a FontBook,
        scale: f64,
        target: Option<Target>,
        description: &str,
        memory: Box<dyn FnMut() -> Option<f64> + 'a>,
    ) -> Self {
        Self {
            fonts,
            size: VIEW,
            scale,
            surface: None,
            pool: OffscreenPool::new(),
            target,
            description: description.to_owned(),
            memory,
            present: None,
            surfaces: 0,
        }
    }

    /// Present each frame through `present` (timed as part of the frame)
    /// instead of only reading the pixels out.
    pub fn with_presenter(mut self, present: Presenter<'a>) -> Self {
        self.present = Some(present);
        self
    }

    fn draw(&mut self, chart: &mut FixtureChart) -> Result<&mut RasterSurface, String> {
        chart
            .refresh_caches(&mut self.pool.raster(self.fonts), self.scale)
            .map_err(|e| format!("offscreen: {e}"))?;
        let w = (self.size.0 * self.scale).round() as u32;
        let h = (self.size.1 * self.scale).round() as u32;
        if !matches!(&self.surface, Some(s) if s.width() == w && s.height() == h) {
            self.surface = None;
            self.surface = Some(
                RasterSurface::new(w, h, self.scale)
                    .ok_or_else(|| format!("cannot allocate a {w} x {h} surface"))?,
            );
            self.surfaces += 1;
        }
        let surface = self.surface.as_mut().ok_or("no surface")?;
        surface.clear(BACKDROP);
        chart.render(&mut surface.painter(self.fonts));
        let errors = surface.take_errors();
        if !errors.is_empty() {
            return Err(format!("paint errors: {errors:?}"));
        }
        Ok(surface)
    }
}

impl PerfHost for CpuHost<'_> {
    fn target(&self) -> Option<Target> {
        self.target
    }
    fn description(&self) -> String {
        self.description.clone()
    }
    fn device_scale(&self) -> f64 {
        self.scale
    }
    fn resize(&mut self, w: f64, h: f64) -> Result<(), String> {
        self.size = (w, h);
        Ok(())
    }
    fn present(&mut self, chart: &mut FixtureChart) -> Result<(), String> {
        // The pixels leave the surface as a host hands them to the OS.
        let px = self.draw(chart)?.pixels();
        match &mut self.present {
            Some(present) => present(px, self.scale),
            None => {
                std::hint::black_box(&px.data);
                Ok(())
            }
        }
    }
    fn capture(&mut self, chart: &mut FixtureChart) -> Result<Pixels, String> {
        Ok(self.draw(chart)?.pixels())
    }
    fn lose(&mut self) -> Result<Loss, String> {
        self.surface = None;
        self.pool = OffscreenPool::new();
        Ok(Loss::Recovered)
    }
    fn memory(&mut self) -> Memory {
        Memory {
            process_mb: (self.memory)(),
            gpu_bytes: None,
            gpu_count: None,
        }
    }
    fn offscreen_stats(&self) -> OffscreenStats {
        self.pool.stats()
    }
}

/// The counters of a frame, or of several, for a host's report.
pub fn work_json(w: &stavro_graphics::Work) -> serde_json::Value {
    serde_json::json!({
        "replays": w.replays,
        "skipped": w.skipped,
        "shapes": w.shapes,
        "glyph_runs": w.glyph_runs,
        "glyphs": w.glyphs,
        "images": w.images,
        "layers": w.layers,
        "composited_pixels": w.composited_pixels,
        "damage_pixels": w.damage_pixels,
        "repainted_pixels": w.repainted_pixels,
        "copied_pixels": w.copied_pixels,
        "presented_pixels": w.presented_pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    #[test]
    fn the_workload_is_the_same_each_run_apart_from_the_strokes() {
        let a = workload(0);
        let b = workload(1);
        assert_eq!(a.len(), b.len());
        let pens = a
            .iter()
            .filter(|s| matches!(s, Step::Input(Input::Pen(..), _)))
            .count();
        assert_eq!(pens, 4 * 31);
    }

    #[test]
    fn percentiles_use_the_nearest_rank() {
        let v: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&v, 50.), 50.);
        assert_eq!(percentile(&v, 95.), 95.);
        assert_eq!(percentile(&v, 99.), 99.);
        assert_eq!(percentile(&[], 50.), 0.);
    }

    /// The whole suite on the headless CPU host, unbudgeted (debug builds
    /// are slow): every check but the budgets must pass.
    #[test]
    fn the_suite_passes_its_checks_headless() {
        let book = bundled::book().unwrap();
        let mut host = CpuHost::new(&book, 1., None, "test", Box::new(|| None));
        let v = run(&mut host, &book, 3).unwrap();
        let failed: Vec<&Value> = v["checks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["pass"] != true)
            .collect();
        assert!(failed.is_empty(), "{failed:#?}\n{}", v["failures"]);
        if std::env::var_os("PERF_DUMP").is_some() {
            eprintln!("{}", serde_json::to_string_pretty(&v).unwrap());
        }
        assert_eq!(v["pass"], true);
        assert_eq!(v["growth"].as_array().unwrap().len(), 3);
        assert!(
            host.surfaces >= 5,
            "resizes and losses recreate the surface"
        );
    }

    #[test]
    fn macos_growth_is_judged_on_the_footprint_with_a_layer_guard() {
        // One end-of-run sample: RSS, footprint, Core Animation resident,
        // MALLOC_MEDIUM dirty and live malloc bytes (vmmap's zone TOTAL).
        let sample =
            |rss: f64, fp: Option<f64>, ca: Option<f64>, medium: f64, alloc: Option<f64>| {
                let mut regions = json!({"MALLOC_MEDIUM": {"dirty_mb": medium}});
                if let Some(c) = ca {
                    regions["CoreAnimation"] = json!({"resident_mb": c});
                }
                let vm = json!({"regions": regions,
                            "malloc_zones": {"TOTAL": {"allocated_mb": alloc}}});
                json!({"process_mb": rss, "phys_footprint_mb": fp, "vm": vm})
            };
        let run = |rss: f64, fp: Option<f64>, ca: Option<f64>| sample(rss, fp, ca, 8.6, Some(93.3));
        // Medium-zone retention: RSS +13.9 MB, footprint +0.2 MB, layers flat.
        let churn = [
            run(244.08, Some(45.5), Some(3.08)),
            run(257.95, Some(45.7), Some(3.08)),
        ];
        let m = memory_growth("phys_footprint", &churn);
        assert!(m.ok);
        assert!((m.judged.unwrap() - 0.2).abs() < 1e-9);
        assert!((m.process.unwrap() - 13.87).abs() < 1e-9);
        // The same samples judged as RSS (every other native target) fail.
        assert!(!memory_growth("rss", &churn).ok);
        // A leaked layer per run fails even with the footprint in budget.
        let leak = [
            run(260., Some(45.), Some(3.08)),
            run(262., Some(48.), Some(6.08)),
            run(264., Some(51.), Some(9.08)),
        ];
        let m = memory_growth("phys_footprint", &leak);
        assert!(!m.ok);
        assert_eq!(m.core_animation_rise, Some(6.));
        // Footprint growth past the budget outside the medium zone fails.
        let grow = [
            run(200., Some(40.), Some(3.08)),
            run(201., Some(48.5), Some(3.08)),
        ];
        assert!(!memory_growth("phys_footprint", &grow).ok);
        // Departure 15, Apple run 49939119016 attempt 1 (macOS demo): freed
        // medium blocks not yet returned (MALLOC_MEDIUM dirty 8.56 -> 18.3)
        // with live bytes flat. Raw footprint +9.9 MB; judged +0.30 MB.
        let freed = [
            sample(252.69, Some(45.9), Some(3.08), 8.56, Some(93.31)),
            sample(280.02, Some(55.8), Some(3.08), 18.3, Some(93.45)),
        ];
        let m = memory_growth("phys_footprint", &freed);
        assert!(m.ok, "{m:?}");
        assert!((m.footprint.unwrap() - 9.9).abs() < 1e-9);
        assert!((m.footprint_less_medium.unwrap() - 0.16).abs() < 1e-9);
        assert!((m.judged.unwrap() - 0.30).abs() < 1e-9);
        // A leak of medium blocks: live bytes rise with the medium zone's
        // dirty pages, so the footprint less the zone stays flat. It still
        // fails, through the live bytes.
        let medium_leak = [
            sample(250., Some(46.), Some(3.08), 8.6, Some(93.3)),
            sample(254., Some(51.), Some(3.08), 13.6, Some(98.3)),
            sample(258., Some(56.), Some(3.08), 18.6, Some(103.3)),
        ];
        let m = memory_growth("phys_footprint", &medium_leak);
        assert_eq!(m.footprint_less_medium, Some(0.));
        assert!((m.malloc_allocated.unwrap() - 10.).abs() < 1e-9);
        assert!(!m.ok, "{m:?}");
        // Live bytes falling never offset growth elsewhere.
        let offset = [
            sample(250., Some(46.), Some(3.08), 8.6, Some(103.3)),
            sample(250., Some(55.), Some(3.08), 8.6, Some(93.3)),
        ];
        let m = memory_growth("phys_footprint", &offset);
        assert!((m.judged.unwrap() - 9.).abs() < 1e-9);
        assert!(!m.ok);
        // No footprint, no live-bytes or no layer reading on macOS fails visibly.
        let blind = [run(200., None, Some(3.08)), run(201., None, Some(3.08))];
        assert!(!memory_growth("phys_footprint", &blind).ok);
        let no_alloc = [
            sample(200., Some(40.), Some(3.08), 8.6, None),
            sample(201., Some(40.), Some(3.08), 8.6, None),
        ];
        assert!(!memory_growth("phys_footprint", &no_alloc).ok);
        let no_ca = [run(200., Some(40.), None), run(201., Some(40.), None)];
        assert!(!memory_growth("phys_footprint", &no_ca).ok);
        // Elsewhere an unread process figure stays unjudged, as before.
        let unread = [json!({}), json!({})];
        assert!(memory_growth("process", &unread).ok);
    }

    #[test]
    fn vmmap_summaries_are_read() {
        let text = "Process:         stavro-graphics-demo [4242]
Physical footprint:         212.4M
Physical footprint (peak):  250.1M
----

                                VIRTUAL RESIDENT    DIRTY  SWAPPED VOLATILE   NONVOL    EMPTY   REGION
REGION TYPE                        SIZE     SIZE     SIZE     SIZE     SIZE     SIZE     SIZE    COUNT (non-coalesced)
===========                     ======= ========    =====  ======= ========   ======   =====  =======
CG image                            96K      96K      96K       0K       0K       0K       0K        3
MALLOC_LARGE                      3200K    3200K    3200K       0K       0K       0K       0K        2         see MALLOC ZONE table below
Memory Tag 253                     1.5G     12M      12M       0K       0K       0K       0K        1
TOTAL                              1.6G   300.0M   250.0M      0K       0K       0K       0K      900

                                 VIRTUAL   RESIDENT      DIRTY    SWAPPED ALLOCATION      BYTES DIRTY+SWAP          REGION
MALLOC ZONE                         SIZE       SIZE       SIZE       SIZE      COUNT  ALLOCATED  FRAG SIZE  % FRAG   COUNT
===========                      =======  =========  =========  =========  =========  =========  =========  ======  ======
DefaultMallocZone_0x100a30000        15.2M       512K       512K         0K       3166       211K       301K     59%       6
";
        let v = parse_vmmap(text);
        assert_eq!(v["phys_footprint_mb"], json!(212.4));
        assert_eq!(v["phys_footprint_peak_mb"], json!(250.1));
        assert_eq!(v["regions"]["CG image"]["resident_mb"], json!(0.09));
        assert_eq!(v["regions"]["MALLOC_LARGE"]["dirty_mb"], json!(3.13));
        assert_eq!(v["regions"]["Memory Tag 253"]["virtual_mb"], json!(1536.0));
        assert_eq!(v["regions"]["TOTAL"]["resident_mb"], json!(300.0));
        let z = &v["malloc_zones"]["DefaultMallocZone_0x100a30000"];
        assert_eq!(z["allocations"], json!(3166));
        assert_eq!(z["allocated_mb"], json!(0.21));
        assert_eq!(z["frag_mb"], json!(0.29));
        assert_eq!(vmmap_mb("0"), Some(0.));
        assert_eq!(vmmap_mb("59%"), None);
    }
}
