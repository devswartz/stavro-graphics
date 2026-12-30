//! The M3 acceptance checks, run through the real view path.
//!
//! Every check drives a [FixtureChart] with replay [Line]s (the same lines
//! the web page sends and the native hosts record) on a controlled clock,
//! delivering `Event::Frame` only while the view asked for one, exactly as
//! the hosts schedule frames. [run] returns a JSON report; any failed
//! condition is an `Err` naming it. Cargo tests, `--viewport-check` on the
//! packaged desktop binaries, the FFI (macOS / iPad) and the wasm parity
//! dump all call this one function.
//!
//! Exactness: a relative zoom's last frame applies its factor itself (not
//! `factor.powf(1.0)`), steps fold into the settled transform in input
//! order, so five 10% zoom-ins land on the sequential product
//! `((((1 * 1.1) * 1.1) * 1.1) * 1.1) * 1.1` bit for bit (it differs from
//! 1.61051 by less than 1e-15), and the anchor's page point is fixed on
//! every frame to within 1e-9 view units.

use crate::chart::FixtureChart;
use crate::interact::EASE;
use crate::pointers::PointerRouter;
use crate::replay::{self, Line};
use serde_json::{json, Value};
use stavro_application::{dispatch, Event, View};
use stavro_graphics::recording::{Op, Surface};
use stavro_graphics::{Point, Rect, TextMeasure, Transform};
use std::time::Duration;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn as_ms(d: Duration) -> f64 {
    d.as_nanos() as f64 / 1e6
}

/// Round to 1/1000 so every target prints the same digits.
fn r3(v: f64) -> f64 {
    (v * 1000.).round() / 1000.
}

fn r9(v: f64) -> f64 {
    (v * 1e9).round() / 1e9
}

fn dist(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

macro_rules! ensure {
    ($cond:expr, $($fmt:tt)+) => {
        let ok: bool = $cond;
        if !ok {
            return Err(format!($($fmt)+));
        }
    };
}

/// A chart, a pointer router and a host's frame bookkeeping.
struct Rig {
    chart: FixtureChart,
    router: PointerRouter,
    wants: bool,
    /// Frames delivered (each one the view had asked for).
    frames: u64,
    /// The time of the last frame that still asked for another.
    last_wanted: Option<Duration>,
}

impl Rig {
    fn new(measure: &dyn TextMeasure) -> Result<Self, String> {
        let r = replay::Replayer::new(measure)?;
        let mut rig = Rig {
            chart: r.chart,
            router: r.router,
            wants: false,
            frames: 0,
            last_wanted: None,
        };
        rig.line("control select 0")?;
        Ok(rig)
    }

    fn line(&mut self, text: &str) -> Result<(), String> {
        let line = Line::parse(text)?;
        let r = replay::apply(&mut self.chart, &mut self.router, &line);
        self.wants |= r.next_frame;
        Ok(())
    }

    fn zoom(&mut self, at: Point, factor: f64, t: Duration) -> Result<(), String> {
        self.line(&format!("zoom {} {} {factor} {}", at.0, at.1, as_ms(t)))
    }

    /// One display frame, delivered only if the view asked for it.
    fn frame(&mut self, now: Duration) -> bool {
        if !self.wants {
            return false;
        }
        self.frames += 1;
        let r = dispatch(&mut self.chart, Event::Frame, now);
        self.wants = r.next_frame;
        if r.next_frame {
            self.last_wanted = Some(now);
        }
        true
    }

    fn t(&self) -> Transform {
        self.chart.transform()
    }

    /// Two idle seconds at 60 Hz after `from`: frames delivered.
    fn idle(&mut self, from: Duration) -> u64 {
        let before = self.frames;
        for i in 1..=120u64 {
            self.frame(from + Duration::from_nanos(i * 1_000_000_000 / 60));
        }
        self.frames - before
    }
}

/// Frame times of a steady display at `hz`, for `secs` seconds.
fn steady(hz: u64, secs: u64) -> Vec<Duration> {
    (0..=hz * secs)
        .map(|i| Duration::from_nanos(i * 1_000_000_000 / hz))
        .collect()
}

/// 60 Hz with jitter, a 283 ms stall and a dropped run of frames.
fn late() -> Vec<Duration> {
    let mut v: Vec<Duration> = [0, 16, 35, 49, 66, 349, 366, 381, 399, 416, 433]
        .into_iter()
        .map(ms)
        .collect();
    v.extend((27..60).map(|i| Duration::from_nanos(i * 1_000_000_000 / 60)));
    v
}

/// Where the five zooms are anchored: over "lamp" (page 453, 399).
const CURSOR: Point = Point(477., 423.);

/// The required test on one frame schedule: five 10% zoom-ins at the same
/// cursor, 50 ms apart, each eased over 200 ms.
fn five_zooms(
    measure: &dyn TextMeasure,
    name: &str,
    frames: &[Duration],
) -> Result<(Value, Vec<(Duration, Transform)>), String> {
    let mut rig = Rig::new(measure)?;
    let page = rig.t().to_page(CURSOR);
    let inputs: Vec<Duration> = (0..5).map(|i| ms(50 * i)).collect();
    let mut next = 0;
    let mut shown = Vec::new();
    let mut drift: f64 = 0.;
    let mut last_scale = 1.;
    let mut settled_at = None;
    for &t in frames {
        while next < inputs.len() && inputs[next] <= t {
            rig.zoom(CURSOR, 1.1, inputs[next])?;
            next += 1;
        }
        if rig.frame(t) {
            let tx = rig.t();
            drift = drift.max(dist(tx.to_page(CURSOR), page) * tx.scale);
            ensure!(
                tx.scale >= last_scale,
                "{name}: scale fell from {last_scale} to {} at {t:?}",
                tx.scale
            );
            last_scale = tx.scale;
            shown.push((t, tx));
            if next == inputs.len() && !rig.wants && settled_at.is_none() {
                settled_at = Some(t);
            }
        }
    }
    let tx = rig.t();
    let product = 1.1 * 1.1 * 1.1 * 1.1 * 1.1;
    ensure!(
        tx.scale == product,
        "{name}: scale {} is not the sequential product {product}",
        tx.scale
    );
    ensure!(
        (tx.scale - 1.61051).abs() < 1e-15,
        "{name}: scale {}",
        tx.scale
    );
    ensure!(drift < 1e-9, "{name}: anchor drifted {drift} view units");
    let back = tx.to_page(CURSOR);
    ensure!(
        dist(back, page) * tx.scale < 1e-9,
        "{name}: cursor shows {back:?}, not {page:?}"
    );
    let settled = settled_at.ok_or(format!("{name}: never settled"))?;
    let due = ms(400);
    // Rest is the last step's own completion time, exactly 200 ms after
    // the last sample, whatever frame noticed it.
    let rested = rig.chart.nav_counts().rested_at;
    ensure!(
        rested == Some(due),
        "{name}: came to rest at {rested:?}, not exactly {due:?}"
    );
    ensure!(settled >= due, "{name}: settled early at {settled:?}");
    // The first frame at or after 200 ms past the last input settles it.
    let first_due = frames.iter().find(|f| **f >= due).copied();
    ensure!(
        Some(settled) == first_due,
        "{name}: settled at {settled:?}, first frame after 400 ms is {first_due:?}"
    );
    ensure!(
        rig.chart.viewport().capacity() == 0,
        "{name}: storage not released"
    );
    let idle = rig.idle(settled);
    ensure!(idle == 0, "{name}: {idle} frames in 2 idle seconds");
    Ok((
        json!({
            "schedule": name,
            "scale": tx.scale,
            "scale_minus_1_61051": tx.scale - 1.61051,
            "anchor_drift": r9(drift),
            "cursor_page": [r3(back.0), r3(back.1)],
            "settled_ms": as_ms(due),
            "visible_frame_ms": r3(as_ms(settled)),
            "frames": rig.frames,
            "idle_frames": idle,
        }),
        shown,
    ))
}

/// A pinch-like stream: fractional factors and a moving anchor every 7 ms
/// for half a second (as a trackpad or touch pinch delivers them, several
/// per frame), then nothing. On every schedule the view comes to rest
/// (its last step completes) exactly 200 ms after the last sample, at the
/// state the same requests reach when applied immediately in order; the
/// rest is visible on the first frame at or after that instant.
fn continuous(measure: &dyn TextMeasure, name: &str, frames: &[Duration]) -> Result<Value, String> {
    let samples: Vec<(Duration, f64, Point)> = (0..72u64)
        .map(|i| {
            let t = Duration::from_micros(7_000 * i + 300);
            let f = 1. + 0.013 * ((i as f64) * 0.37).sin();
            (t, f, Point(300. + i as f64 * 1.5, 280. - i as f64 * 0.75))
        })
        .collect();
    let last = samples.last().map(|s| s.0).unwrap_or_default();
    let mut exact = Rig::new(measure)?;
    exact.line("key i 0")?;
    for (t, f, a) in &samples {
        exact.zoom(*a, *f, *t)?;
    }
    let mut rig = Rig::new(measure)?;
    let mut next = 0;
    let mut settled_at = None;
    let mut finishes = None;
    for &t in frames {
        while next < samples.len() && samples[next].0 <= t {
            let (st, f, a) = samples[next];
            rig.zoom(a, f, st)?;
            next += 1;
            if next == samples.len() {
                finishes = rig.chart.viewport().finishes_at();
            }
        }
        if rig.frame(t) && next == samples.len() && !rig.wants && settled_at.is_none() {
            settled_at = Some(t);
        }
    }
    let due = last + EASE;
    ensure!(
        finishes == Some(due),
        "{name}: after the last sample the viewport finishes at {finishes:?}, not {due:?}"
    );
    let end = rig.chart.viewport().finishes_at();
    ensure!(end.is_none(), "{name}: still running at the end ({end:?})");
    let rested = rig.chart.nav_counts().rested_at;
    ensure!(
        rested == Some(due),
        "{name}: came to rest at {rested:?}, not exactly {due:?} (last sample + 200 ms)"
    );
    let settled = settled_at.ok_or(format!("{name}: never settled"))?;
    let first_due = frames.iter().find(|f| **f >= due).copied();
    ensure!(
        Some(settled) == first_due,
        "{name}: visible at {settled:?}; first frame at or after {due:?} is {first_due:?}"
    );
    ensure!(
        rig.last_wanted.is_some_and(|w| w < due),
        "{name}: a frame at or after {due:?} still asked for more"
    );
    let (a, b) = (rig.t(), exact.t());
    let err = (a.scale - b.scale).abs().max(dist(a.offset, b.offset));
    ensure!(err < 1e-9, "{name}: eased end {a:?} vs immediate {b:?}");
    let idle = rig.idle(settled);
    ensure!(idle == 0, "{name}: {idle} frames in 2 idle seconds");
    Ok(json!({
        "schedule": name,
        "samples": samples.len(),
        "last_sample_ms": r3(as_ms(last)),
        "settled_ms": as_ms(due),
        "settle_after_last_ms": as_ms(due - last),
        "visible_frame_ms": r3(as_ms(settled)),
        "visible_after_last_ms": r3(as_ms(settled - last)),
        "scale": r9(a.scale),
        "immediate_difference": err,
        "idle_frames": idle,
    }))
}

/// Zooms that change anchor and direction while earlier ones still ease:
/// in at A, out at B, in at C, out at A again. Every frame equals applying
/// each request's eased share in input order, and the end equals the
/// immediate application.
fn anchors_and_reversal(measure: &dyn TextMeasure) -> Result<Value, String> {
    let reqs = [
        (ms(0), Point(200., 150.), 1.5),
        (ms(60), Point(600., 450.), 0.8),
        (ms(90), Point(400., 100.), 1.25),
        (ms(150), Point(200., 150.), 1. / 1.5),
    ];
    let mut exact = Rig::new(measure)?;
    exact.line("key i 0")?;
    for (t, a, f) in reqs {
        exact.zoom(a, f, t)?;
    }
    let mut rig = Rig::new(measure)?;
    let start = rig.t();
    let ease = crate::interact::EASING;
    let mut worst: f64 = 0.;
    let mut peak: f64 = 1.;
    let mut next = 0;
    for t in steady(60, 1) {
        while next < reqs.len() && reqs[next].0 <= t {
            let (rt, a, f) = reqs[next];
            rig.zoom(a, f, rt)?;
            next += 1;
        }
        if rig.frame(t) {
            // The independent expectation: each step's eased share, in order.
            let mut want = start;
            for (rt, a, f) in &reqs[..next] {
                let u = (t - *rt).as_secs_f64() / EASE.as_secs_f64();
                let e = ease.at(u.clamp(0., 1.));
                let g = if e >= 1. { *f } else { f.powf(e) };
                want = Transform {
                    offset: Point(
                        a.0 + g * (want.offset.0 - a.0),
                        a.1 + g * (want.offset.1 - a.1),
                    ),
                    scale: want.scale * g,
                };
            }
            let got = rig.t();
            worst = worst.max(
                (got.scale - want.scale)
                    .abs()
                    .max(dist(got.offset, want.offset)),
            );
            peak = peak.max(got.scale);
        }
    }
    ensure!(
        worst < 1e-9,
        "anchors: frame differs from the expectation by {worst}"
    );
    let (a, b) = (rig.t(), exact.t());
    let err = (a.scale - b.scale).abs().max(dist(a.offset, b.offset));
    ensure!(err < 1e-9, "anchors: eased end {a:?} vs immediate {b:?}");
    ensure!(
        peak > 1.3,
        "anchors: the zoom-in never showed (peak {peak})"
    );
    Ok(json!({
        "requests": reqs.len(),
        "worst_frame_difference": worst,
        "peak_scale": r3(peak),
        "end_scale": r9(a.scale),
        "end_offset": [r3(a.offset.0), r3(a.offset.1)],
        "immediate_difference": err,
    }))
}

/// Scrolling adds displacement in view units also while zoomed, and also
/// while a zoom still eases: three notches of 40 move the page exactly 120
/// view units (120 / scale page units).
fn scroll_while_zoomed(measure: &dyn TextMeasure) -> Result<Value, String> {
    let mut rig = Rig::new(measure)?;
    rig.zoom(CURSOR, 2., ms(0))?;
    for t in steady(60, 1) {
        rig.frame(t);
    }
    let before = rig.t();
    ensure!(before.scale == 2., "scroll: zoom did not settle at 200%");
    for i in 0..3u64 {
        rig.line(&format!("scroll 0 40 {}", 1100 + 30 * i))?;
    }
    for t in steady(60, 1) {
        rig.frame(ms(1100) + t);
    }
    let after = rig.t();
    ensure!(after.scale == 2., "scroll changed the scale");
    ensure!(
        after.offset == Point(before.offset.0, before.offset.1 - 120.),
        "scroll: {after:?} from {before:?}"
    );
    // A scroll that starts while a zoom eases composes in input order.
    let mut mix = Rig::new(measure)?;
    let mut imm = Rig::new(measure)?;
    imm.line("key i 0")?;
    for r in [&mut mix, &mut imm] {
        r.zoom(CURSOR, 1.5, ms(0))?;
        r.line("scroll 0 60 50")?;
        r.zoom(Point(100., 100.), 0.9, ms(80))?;
    }
    for t in steady(60, 1) {
        mix.frame(t);
    }
    let (a, b) = (mix.t(), imm.t());
    let err = (a.scale - b.scale).abs().max(dist(a.offset, b.offset));
    ensure!(err < 1e-9, "scroll+zoom: eased {a:?} vs immediate {b:?}");
    let page_dy = (before.offset.1 - after.offset.1) / after.scale;
    Ok(json!({
        "scale": after.scale,
        "view_dy": before.offset.1 - after.offset.1,
        "page_dy": page_dy,
        "mixed_immediate_difference": err,
    }))
}

/// What one render drew, mapped into view coordinates through the
/// transforms in the recording.
struct Drawn {
    /// (page baseline, view baseline) of every glyph.
    glyphs: Vec<(Point, Point)>,
    /// Page rect and view rect of every fill.
    fills: Vec<(Rect, Rect)>,
    /// View points of every polyline (ink).
    lines: Vec<Vec<Point>>,
}

fn compose(a: Transform, b: Transform) -> Transform {
    Transform {
        offset: a.to_view(b.offset),
        scale: a.scale * b.scale,
    }
}

fn drawn(view: &dyn View) -> Drawn {
    let mut s = Surface::default();
    view.render(&mut s.painter());
    let id = Transform {
        offset: Point(0., 0.),
        scale: 1.,
    };
    let (mut cur, mut stack) = (id, Vec::new());
    let mut d = Drawn {
        glyphs: Vec::new(),
        fills: Vec::new(),
        lines: Vec::new(),
    };
    for op in s.ops {
        match op {
            Op::Save | Op::SaveLayer(_) => stack.push(cur),
            Op::Restore => cur = stack.pop().unwrap_or(id),
            Op::Map(t) => cur = compose(cur, t),
            Op::Fill(r, _) => {
                let o = cur.to_view(Point(r.0, r.1));
                d.fills
                    .push((r, Rect(o.0, o.1, r.2 * cur.scale, r.3 * cur.scale)));
            }
            Op::Text(_, _, glyphs, _) => d
                .glyphs
                .extend(glyphs.iter().map(|g| (g.baseline, cur.to_view(g.baseline)))),
            Op::Polyline(pts, _, _) => d.lines.push(pts.iter().map(|p| cur.to_view(*p)).collect()),
            _ => {}
        }
    }
    d
}

/// The view centre of a word as drawn: the mean of its glyph baselines,
/// raised by a quarter of the line box.
fn drawn_word_centre(d: &Drawn, word: &crate::chart::Word, scale: f64) -> Option<Point> {
    let r = word.rects[0];
    let inside: Vec<Point> = d
        .glyphs
        .iter()
        .filter(|(p, _)| p.0 >= r.0 && p.0 < r.0 + r.2 && p.1 >= r.1 && p.1 <= r.1 + r.3)
        .map(|g| g.1)
        .collect();
    if inside.is_empty() {
        return None;
    }
    let n = inside.len() as f64;
    let x = inside.iter().map(|p| p.0).sum::<f64>() / n;
    let y = inside.iter().map(|p| p.1).sum::<f64>() / n - r.3 * scale / 4.;
    Some(Point(x, y))
}

/// During a zoom + scroll animation, on every frame: the selection
/// highlight (ink of the fill), the word's glyphs (text) and the hit test
/// agree; a click at a word's drawn position selects it; a pen stroke
/// made mid-animation is drawn exactly where the pen was. Clicks use the
/// transform displayed at their own time, not the destination.
fn agreement(measure: &dyn TextMeasure) -> Result<Value, String> {
    let mut rig = Rig::new(measure)?;
    rig.line("click 477 423 0")?; // "lamp" at 100%
    let lamp = rig
        .chart
        .selected_word()
        .cloned()
        .ok_or("agreement: no word under the cursor at 100%")?;
    let words: Vec<crate::chart::Word> = rig.chart.words().to_vec();
    rig.zoom(Point(300., 250.), 1.6, ms(10))?;
    rig.line("scroll 0 80 60")?;
    let mut frames = 0;
    let mut clicks = 0;
    let mut worst: f64 = 0.;
    let mut differs_from_target = 0;
    let mut pen_err: f64 = 0.;
    for (k, t) in steady(60, 1).into_iter().enumerate().skip(1) {
        if !rig.frame(t) {
            continue;
        }
        frames += 1;
        let tx = rig.t();
        let d = drawn(&rig.chart);
        // Ink of the highlight agrees with the model's transform.
        if let Some(sel) = rig.chart.selected_word() {
            let want = sel.rects[0];
            let (_, v) = d
                .fills
                .iter()
                .find(|(p, _)| *p == want)
                .ok_or(format!("agreement: no highlight drawn at {t:?}"))?;
            let o = tx.to_view(Point(want.0, want.1));
            worst = worst.max(dist(Point(v.0, v.1), o));
            worst = worst.max((v.2 - want.2 * tx.scale).abs());
        }
        // Text: click on a visible word where its glyphs are drawn.
        let w = &words[(k * 7) % words.len()];
        let Some(at) = drawn_word_centre(&d, w, tx.scale) else {
            continue;
        };
        if !Rect(0., 0., replay::VIEW.0, replay::VIEW.1).contains(at) {
            continue;
        }
        let target = rig.chart.viewport().target();
        if !w.rects.iter().any(|r| r.contains(target.to_page(at))) {
            differs_from_target += 1;
        }
        let was = rig.chart.selected_word().map(|s| s.text.clone());
        rig.line(&format!("click {} {} {}", at.0, at.1, as_ms(t)))?;
        clicks += 1;
        let now = rig.chart.selected_word().map(|s| s.text.clone());
        let same = was.as_deref() == Some(w.text.as_str());
        ensure!(
            same || now.as_deref() == Some(w.text.as_str()),
            "agreement: click on drawn {:?} at {at:?} ({t:?}) selected {now:?}",
            w.text
        );
        if same && now.is_none() {
            // Clicking the selected word toggles it off; select it again.
            rig.line(&format!("click {} {} {}", at.0, at.1, as_ms(t)))?;
        }
        // A pen dot mid-animation is drawn under the pen.
        if k == 6 {
            let p = Point(150., 520.);
            rig.line(&format!(
                "pointer 5 pen down {} {} {} p=0.5",
                p.0,
                p.1,
                as_ms(t)
            ))?;
            rig.line(&format!(
                "pointer 5 pen up {} {} {} p=0.5",
                p.0 + 20.,
                p.1,
                as_ms(t)
            ))?;
            let d = drawn(&rig.chart);
            let line = d
                .lines
                .last()
                .ok_or("agreement: the pen stroke was not drawn")?;
            pen_err = pen_err.max(dist(line[0], p));
        }
    }
    ensure!(worst < 1e-9, "agreement: highlight off by {worst}");
    ensure!(
        pen_err < 1e-9,
        "agreement: pen stroke drawn {pen_err} from the pen"
    );
    ensure!(
        clicks >= 5,
        "agreement: only {clicks} clicks landed on words"
    );
    ensure!(
        differs_from_target > 0,
        "agreement: no click tested the displayed transform against the destination"
    );
    // After settling, the stroke still sits on the page where it was made.
    let stroke = rig
        .chart
        .ink()
        .strokes()
        .last()
        .cloned()
        .ok_or("agreement: stroke missing")?;
    let d = drawn(&rig.chart);
    let line = d.lines.last().ok_or("agreement: stroke not drawn")?;
    let want = rig.t().to_view(stroke.points[0].at);
    ensure!(
        dist(line[0], want) < 1e-9,
        "agreement: settled stroke moved"
    );
    Ok(json!({
        "frames": frames,
        "clicks": clicks,
        "clicks_where_destination_differs": differs_from_target,
        "highlight_error": worst,
        "pen_error": pen_err,
        "first_selected": lamp.text,
    }))
}

/// A one-finger throw flings the page; a finger down mid-fling catches it
/// where it is shown, the catching tap selects nothing, and no frames are
/// requested afterwards.
fn fling_and_catch(measure: &dyn TextMeasure) -> Result<Value, String> {
    let script = |rig: &mut Rig| -> Result<(), String> {
        rig.line("pointer 7 touch down 400 500 0")?;
        for k in 1..=6u64 {
            rig.line(&format!(
                "pointer 7 touch move 400 {} {}",
                500 - 15 * k,
                10 * k
            ))?;
        }
        rig.line("pointer 7 touch up 400 410 66")
    };
    let mut free = Rig::new(measure)?;
    script(&mut free)?;
    ensure!(free.chart.flinging(), "fling: release did not fling");
    let mut rig = Rig::new(measure)?;
    script(&mut rig)?;
    let released = rig.t();
    let catch = ms(250);
    let mut last_y = released.offset.1;
    for t in steady(60, 1).into_iter().map(|t| t + ms(66)) {
        if t < catch {
            rig.frame(t);
            free.frame(t);
            ensure!(rig.t().offset.1 <= last_y, "fling: moved backwards");
            last_y = rig.t().offset.1;
        }
    }
    // Where the free fling is shown at the catch time.
    let mut shown = Rig::new(measure)?;
    script(&mut shown)?;
    shown.wants = true;
    shown.frame(catch);
    let at_catch = shown.t();
    let selected = rig.chart.selected_word().map(|w| w.text.clone());
    rig.line(&format!("pointer 8 touch down 500 300 {}", as_ms(catch)))?;
    rig.line(&format!(
        "pointer 8 touch up 500 300 {}",
        as_ms(catch + ms(40))
    ))?;
    let caught = rig.t();
    ensure!(
        caught == at_catch,
        "fling: caught at {caught:?}, shown {at_catch:?}"
    );
    ensure!(
        !rig.chart.flinging(),
        "fling: still flinging after the catch"
    );
    ensure!(
        rig.chart.selected_word().map(|w| w.text.clone()) == selected,
        "fling: the catching tap changed the selection"
    );
    // The frame the host had already asked for says it is the last.
    rig.frame(catch + ms(41));
    ensure!(!rig.wants, "fling: frames still requested after the catch");
    ensure!(rig.t() == caught, "fling: moved after the catch");
    let idle = rig.idle(catch + ms(41));
    ensure!(idle == 0, "fling: {idle} frames after the catch");
    // Uncaught, it comes to rest by itself.
    for t in steady(60, 3).into_iter().map(|t| t + ms(66)) {
        free.frame(t);
    }
    ensure!(!free.chart.flinging() && !free.wants, "fling: never rested");
    let n = rig.chart.nav_counts();
    Ok(json!({
        "released_offset_y": r3(released.offset.1),
        "caught_offset_y": r3(caught.offset.1),
        "travel_before_catch": r3(released.offset.1 - caught.offset.1),
        "free_rest_offset_y": r3(free.t().offset.1),
        "cancelled": n.cancelled,
        "idle_frames": idle,
    }))
}

/// "0" mid-animation retargets from the displayed state: no jump at the
/// key, exact landing at 100% and the page origin 200 ms later.
fn absolute_from_displayed(measure: &dyn TextMeasure) -> Result<Value, String> {
    let mut rig = Rig::new(measure)?;
    let home = rig.t();
    rig.zoom(CURSOR, 2., ms(0))?;
    rig.line("scroll 0 100 20")?;
    let key = ms(100);
    for t in steady(60, 1).into_iter().filter(|t| *t < key) {
        rig.frame(t);
    }
    let mut peek = Rig::new(measure)?;
    peek.zoom(CURSOR, 2., ms(0))?;
    peek.line("scroll 0 100 20")?;
    peek.wants = true;
    peek.frame(key);
    let shown = peek.t();
    rig.line(&format!("key 0 {}", as_ms(key)))?;
    let after = rig.t();
    let jump = (after.scale - shown.scale)
        .abs()
        .max(dist(after.offset, shown.offset));
    ensure!(jump < 1e-9, "absolute: jumped {jump} at the key");
    for t in steady(60, 1).into_iter().map(|t| t + key) {
        rig.frame(t);
    }
    ensure!(rig.t() == home, "absolute: landed at {:?}", rig.t());
    Ok(json!({
        "shown_scale_at_key": r9(shown.scale),
        "jump": jump,
        "landed": [r3(home.offset.0), r3(home.offset.1), home.scale],
    }))
}

/// Immediate mode: the same requests apply at once with no frames.
fn immediate(measure: &dyn TextMeasure) -> Result<Value, String> {
    let mut rig = Rig::new(measure)?;
    rig.line("key i 0")?;
    let page = rig.t().to_page(CURSOR);
    for i in 0..5u64 {
        rig.zoom(CURSOR, 1.1, ms(i))?;
    }
    ensure!(!rig.wants, "immediate: asked for frames");
    let tx = rig.t();
    ensure!(
        tx.scale == 1.1 * 1.1 * 1.1 * 1.1 * 1.1,
        "immediate: scale {}",
        tx.scale
    );
    ensure!(
        dist(tx.to_page(CURSOR), page) * tx.scale < 1e-9,
        "immediate: anchor moved"
    );
    Ok(json!({ "scale": tx.scale, "frames": rig.frames }))
}

/// Text outside the visible page region is not drawn while zoomed in, and
/// every word that is visible is drawn.
fn culling(measure: &dyn TextMeasure) -> Result<Value, String> {
    let mut rig = Rig::new(measure)?;
    let (all_drawn, total) = rig.chart.runs_drawn();
    ensure!(all_drawn <= total, "culling: counts");
    rig.line("key i 0")?;
    rig.zoom(CURSOR, 3., ms(0))?;
    let (drawn_runs, total) = rig.chart.runs_drawn();
    ensure!(
        drawn_runs < total,
        "culling: all {total} runs drawn at 300%"
    );
    let d = drawn(&rig.chart);
    let tx = rig.t();
    let view = Rect(0., 0., replay::VIEW.0, replay::VIEW.1);
    let mut visible = 0;
    for w in rig.chart.words() {
        let r = w.rects[0];
        let o = tx.to_view(Point(r.0, r.1));
        let v = Rect(o.0, o.1, r.2 * tx.scale, r.3 * tx.scale);
        let meets = v.0 < view.2 && v.0 + v.2 > 0. && v.1 < view.3 && v.1 + v.3 > 0.;
        if meets {
            visible += 1;
            ensure!(
                drawn_word_centre(&d, w, tx.scale).is_some(),
                "culling: visible word {:?} not drawn",
                w.text
            );
        }
    }
    ensure!(visible > 0, "culling: no visible words at 300%");
    Ok(json!({
        "runs_total": total,
        "runs_drawn_at_100": all_drawn,
        "runs_drawn_at_300": drawn_runs,
        "visible_words_at_300": visible,
    }))
}

/// Run every M3 check. The report carries `"pass": true` when all held.
pub fn run(measure: &dyn TextMeasure) -> Result<Value, String> {
    let mut schedules: Vec<(String, Vec<Duration>)> = [30u64, 60, 120, 144]
        .iter()
        .map(|hz| (format!("{hz}Hz"), steady(*hz, 1)))
        .collect();
    schedules.push(("late-frames".into(), late()));
    let mut five = Vec::new();
    let mut reference: Option<Vec<(Duration, Transform)>> = None;
    for (name, frames) in &schedules {
        let (report, shown) = five_zooms(measure, name, frames)?;
        // The same instant shows the same transform on every schedule.
        match &reference {
            None => reference = Some(shown),
            Some(r) => {
                for (t, tx) in &shown {
                    if let Some((_, rt)) = r.iter().find(|(rt, _)| rt == t) {
                        ensure!(rt == tx, "{name}: {tx:?} at {t:?}, 30 Hz showed {rt:?}");
                    }
                }
            }
        }
        five.push(report);
    }
    let mut cont = Vec::new();
    let mut late_long = late();
    late_long.extend((60..120).map(|i| Duration::from_nanos(i * 1_000_000_000 / 60)));
    let mut rates: Vec<(String, Vec<Duration>)> = [30u64, 60, 75, 90, 120, 144, 240]
        .iter()
        .map(|hz| (format!("{hz}Hz"), steady(*hz, 2)))
        .collect();
    rates.push(("late-frames".into(), late_long));
    for (name, frames) in &rates {
        cont.push(continuous(measure, name, frames)?);
    }
    Ok(json!({
        "schema": 1,
        "five_zooms": five,
        "continuous": cont,
        "anchors_and_reversal": anchors_and_reversal(measure)?,
        "scroll_while_zoomed": scroll_while_zoomed(measure)?,
        "agreement": agreement(measure)?,
        "fling": fling_and_catch(measure)?,
        "absolute": absolute_from_displayed(measure)?,
        "immediate": immediate(measure)?,
        "culling": culling(measure)?,
        "pass": true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    #[test]
    fn m3_acceptance_passes() {
        let book = bundled::book().unwrap();
        let report = run(&book).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(report["pass"], true);
        for case in report["five_zooms"].as_array().unwrap() {
            assert_eq!(case["scale"].as_f64().unwrap(), 1.1 * 1.1 * 1.1 * 1.1 * 1.1);
            assert_eq!(case["idle_frames"], 0);
        }
        for case in report["five_zooms"].as_array().unwrap() {
            assert_eq!(case["settled_ms"].as_f64().unwrap(), 400., "{case}");
        }
        let cont = report["continuous"].as_array().unwrap();
        assert_eq!(cont.len(), 8);
        for case in cont {
            // Rest is exactly 200 ms after the last sample on every schedule;
            // the frame that shows it is the first at or after that.
            assert_eq!(
                case["settle_after_last_ms"].as_f64().unwrap(),
                200.,
                "{case}"
            );
            let visible = case["visible_after_last_ms"].as_f64().unwrap();
            assert!((200. ..200. + 1000. / 30.).contains(&visible), "{case}");
        }
        assert_eq!(cont.last().unwrap()["schedule"], "late-frames");
    }
}
