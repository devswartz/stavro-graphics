//! The M2 acceptance checks, run through the real view path.
//!
//! Every check drives a [FixtureChart] with replay [Line]s (the same lines
//! the web page sends and the native hosts record) on a controlled clock,
//! delivering `Event::Frame` only while the view asked for one, exactly as
//! the hosts schedule frames. [run] returns a JSON report; any failed
//! condition is an `Err` naming it. Cargo tests, `--motion-check` on the
//! packaged desktop binaries, the FFI (macOS / iPad) and the wasm parity
//! dump all call this one function.

use crate::chart::FixtureChart;
use crate::motion::{Release, STEP};
use crate::pointers::PointerRouter;
use crate::replay::{self, Line};
use serde_json::{json, Value};
use stavro_application::{dispatch, Event};
use stavro_graphics::anim::Easing;
use stavro_graphics::{Point, Rect, TextMeasure};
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
    /// Frames whose reply asked for a repaint.
    repaints: u64,
}

impl Rig {
    fn new(measure: &dyn TextMeasure) -> Result<Self, String> {
        let r = replay::Replayer::new(measure)?;
        Ok(Rig {
            chart: r.chart,
            router: r.router,
            wants: false,
            frames: 0,
            repaints: 0,
        })
    }

    fn line(&mut self, text: &str) -> Result<(), String> {
        let line = Line::parse(text)?;
        let r = replay::apply(&mut self.chart, &mut self.router, &line);
        self.wants |= r.next_frame;
        Ok(())
    }

    fn key(&mut self, k: &str, at: Duration) -> Result<(), String> {
        self.line(&format!("key {k} {}", as_ms(at)))
    }

    fn pointer(&mut self, phase: &str, page: Point, at: Duration) -> Result<(), String> {
        let v = self.chart.transform().to_view(page);
        self.line(&format!(
            "pointer 1 mouse {phase} {} {} {}",
            v.0,
            v.1,
            as_ms(at)
        ))
    }

    /// One display frame, delivered only if the view asked for it.
    /// Returns true if it was delivered.
    fn frame(&mut self, now: Duration) -> bool {
        if !self.wants {
            return false;
        }
        self.frames += 1;
        let r = dispatch(&mut self.chart, Event::Frame, now);
        self.wants = r.next_frame;
        self.repaints += u64::from(r.redraw);
        true
    }

    fn x(&self) -> f64 {
        self.chart.motion().position().0 - self.chart.motion().home().0
    }

    fn centre(&self) -> Point {
        let Rect(x, y, w, h) = self.chart.motion().bounds();
        Point(x + w / 2., y + h / 2.)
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
    v.extend((27..120).map(|i| Duration::from_nanos(i * 1_000_000_000 / 60)));
    v
}

/// The independent expectation for keys at `starts`, each `sign * STEP`.
fn expected(starts: &[Duration], sign: f64, t: Duration) -> f64 {
    let d = Duration::from_millis(200);
    starts
        .iter()
        .filter(|s| **s <= t)
        .map(|s| {
            let u = (t - *s).as_nanos() as f64 / d.as_nanos() as f64;
            sign * STEP * Easing::EaseInOut.at(u)
        })
        .sum()
}

/// The required overlap test on one frame schedule: five relative moves of
/// 100 at 0, 50, 100, 150 and 200 ms, each 200 ms long. `key` is "m" (+100)
/// or "n" (-100, the reversed input).
fn overlap(
    measure: &dyn TextMeasure,
    name: &str,
    frames: &[Duration],
    key: &str,
) -> Result<(Value, Vec<(Duration, f64)>), String> {
    let sign = if key == "m" { 1. } else { -1. };
    let starts: Vec<Duration> = (0..5).map(|i| ms(50 * i)).collect();
    let mut rig = Rig::new(measure)?;
    let mut next = 0;
    let mut samples = Vec::new();
    let mut worst: f64 = 0.;
    let mut settled_at = None;
    let mut settle_repaint = false;
    for &now in frames {
        while next < starts.len() && starts[next] <= now {
            rig.key(key, starts[next])?;
            next += 1;
        }
        let delivered = rig.frame(now);
        if !delivered {
            if settled_at.is_some() {
                break;
            }
            continue;
        }
        let x = rig.x();
        samples.push((now, x));
        worst = worst.max((x - expected(&starts, sign, now)).abs());
        if !rig.wants && next == starts.len() && settled_at.is_none() {
            settled_at = Some(now);
            settle_repaint = rig.repaints > 0;
        }
    }
    let settled_at = settled_at.ok_or(format!("{name}: never settled"))?;
    let m = rig.chart.motion();
    let total = sign * 5. * STEP;
    // The exact sum, not approximately.
    ensure!(
        rig.x() == total,
        "{name}: displacement {} is not exactly {total}",
        rig.x()
    );
    ensure!(
        m.settled_position().0 - m.home().0 == total,
        "{name}: settled state is not {total}"
    );
    ensure!(worst <= 1e-9, "{name}: off the expected curve by {worst}");
    let first_after = *frames.iter().find(|f| **f >= ms(400)).unwrap();
    ensure!(
        settled_at == first_after,
        "{name}: settled at {settled_at:?}, not on the first repaint at or after 400 ms ({first_after:?})"
    );
    ensure!(settle_repaint, "{name}: settling frame did not repaint");
    ensure!(
        m.last_end() == Some(ms(400)),
        "{name}: finish time {:?}, expected exactly 400 ms",
        m.last_end()
    );
    let c = m.completions();
    ensure!(
        c.finished == 5 && c.total() == 5 && m.started() == 5,
        "{name}: completions {c:?} for {} started",
        m.started()
    );
    ensure!(
        m.active() == 0 && m.capacity() == 0,
        "{name}: storage not released ({} active, capacity {})",
        m.active(),
        m.capacity()
    );
    // Frame requests stop: two idle seconds deliver nothing.
    let before = rig.frames;
    for f in steady(60, 2) {
        rig.frame(settled_at + f);
    }
    ensure!(rig.frames == before, "{name}: frames requested while idle");
    let at = |t: u64| {
        samples
            .iter()
            .find(|(n, _)| *n == ms(t))
            .map(|(_, x)| r3(*x))
    };
    Ok((
        json!({
            "case": name,
            "frames": before,
            "settled_ms": as_ms(settled_at),
            "finish_ms": 400.0,
            "displacement": rig.x(),
            "completions": c.total(),
            "at_100ms": at(100), "at_200ms": at(200), "at_300ms": at(300),
            "max_error": worst,
            "idle_frames": rig.frames - before,
        }),
        samples,
    ))
}

/// Reverse mid-burst: R at 250 ms sends the four running moves back.
fn reverse_mid_burst(measure: &dyn TextMeasure) -> Result<Value, String> {
    let mut rig = Rig::new(measure)?;
    let mut done_at = None;
    for f in steady(60, 2) {
        for i in 0..5u64 {
            let s = ms(50 * i);
            if s <= f && s + Duration::from_nanos(1_000_000_000 / 60) > f {
                rig.key("m", s)?;
            }
        }
        if f >= ms(250) && f < ms(250) + Duration::from_nanos(1_000_000_000 / 60) {
            rig.key("r", ms(250))?;
        }
        if rig.frame(f) && !rig.wants {
            done_at = Some(f);
        }
    }
    let m = rig.chart.motion();
    let c = m.completions();
    ensure!(done_at.is_some(), "reverse: never settled");
    // Moves started at 0 and 50 ms had reached their ends by 250 ms (+200);
    // the other three run back for as long as they had run: the one
    // started at 100 ms ran 150 ms, so it is back at exactly 400 ms.
    ensure!(
        rig.x() == 2. * STEP,
        "reverse: ended at {} not {}",
        rig.x(),
        2. * STEP
    );
    ensure!(
        c.finished == 2 && c.returned == 3 && c.total() == 5,
        "reverse: completions {c:?}"
    );
    ensure!(
        m.last_end() == Some(ms(400)),
        "reverse: last end {:?}",
        m.last_end()
    );
    ensure!(m.capacity() == 0, "reverse: storage kept");
    Ok(
        json!({"case": "reverse-mid-burst", "displacement": rig.x(), "finished": c.finished, "returned": c.returned, "last_end_ms": as_ms(m.last_end().unwrap())}),
    )
}

/// A continuous burst: M and N alternately every 20 ms for 5 s at 60 Hz.
fn burst(measure: &dyn TextMeasure) -> Result<Value, String> {
    let mut rig = Rig::new(measure)?;
    let mut next = Duration::ZERO;
    let mut pressed = 0u64;
    let mut peak_active = 0;
    let mut peak_capacity = 0;
    let end = Duration::from_secs(5);
    let mut settled_at = None;
    for f in steady(60, 6) {
        while next <= f && next < end {
            rig.key(if pressed.is_multiple_of(2) { "m" } else { "n" }, next)?;
            pressed += 1;
            next += ms(20);
        }
        rig.frame(f);
        let m = rig.chart.motion();
        peak_active = peak_active.max(m.active());
        peak_capacity = peak_capacity.max(m.capacity());
        ensure!(rig.x().abs() <= STEP, "burst: wandered to {}", rig.x());
        if next >= end && !rig.wants && settled_at.is_none() {
            settled_at = Some(f);
        }
    }
    let m = rig.chart.motion();
    let c = m.completions();
    ensure!(pressed == 250, "burst: {pressed} presses");
    ensure!(rig.x() == 0., "burst: ended at {} not exactly 0", rig.x());
    ensure!(
        c.finished == 250 && c.total() == 250,
        "burst: completions {c:?}"
    );
    ensure!(peak_active <= 11, "burst: {peak_active} running at once");
    ensure!(
        peak_capacity <= 32,
        "burst: storage grew to {peak_capacity}"
    );
    ensure!(m.capacity() == 0, "burst: storage not released");
    let settled_at = settled_at.ok_or("burst: never settled")?;
    ensure!(
        m.last_end() == Some(ms(4980 + 200)),
        "burst: last end {:?}",
        m.last_end()
    );
    Ok(json!({
        "case": "burst-5s",
        "presses": pressed,
        "displacement": rig.x(),
        "completions": c.total(),
        "peak_active": peak_active,
        "peak_capacity": peak_capacity,
        "settled_ms": as_ms(settled_at),
        "final_capacity": m.capacity(),
    }))
}

/// Move, scale, opacity and colour at once, with their own durations.
fn properties(measure: &dyn TextMeasure) -> Result<Value, String> {
    let mut rig = Rig::new(measure)?;
    for k in ["m", "b", "o", "c"] {
        rig.key(k, ms(0))?;
    }
    let mut mid = None;
    for f in steady(60, 1) {
        rig.frame(f);
        if f == ms(100) {
            let m = rig.chart.motion();
            mid = Some((m.scale(), m.opacity(), m.color()));
        }
    }
    let m = rig.chart.motion();
    let (s, o, c) = mid.ok_or("properties: no frame at 100 ms")?;
    ensure!(s > 1. && s < 1.5, "scale mid-way {s}");
    ensure!(o < 1. && o > 0.35, "opacity mid-way {o}");
    ensure!(c != [37., 99., 235., 255.], "colour did not change mid-way");
    ensure!(
        m.scale() == 1.5 && m.opacity() == 0.35 && m.color() == [220., 38., 38., 255.],
        "properties ended at {} {} {:?}",
        m.scale(),
        m.opacity(),
        m.color()
    );
    ensure!(
        m.last_end() == Some(ms(300)),
        "properties: last end {:?}",
        m.last_end()
    );
    ensure!(
        m.completions().finished == 4,
        "properties: {:?}",
        m.completions()
    );
    // Cancel freezes: start a fade back and cancel it half-way.
    rig.key("o", ms(1100))?;
    rig.frame(ms(1225));
    let half = rig.chart.motion().opacity();
    rig.key("x", ms(1225))?;
    rig.frame(ms(1300));
    let m = rig.chart.motion();
    ensure!(m.opacity() == half, "cancel moved the value");
    ensure!(!rig.wants, "frames continue after cancel");
    ensure!(
        m.completions().cancelled == 1,
        "cancel: {:?}",
        m.completions()
    );
    // Redirect: T heads home from wherever the tile is going.
    rig.key("m", ms(1400))?;
    rig.frame(ms(1450));
    let before = rig.chart.motion().position();
    rig.key("t", ms(1450))?;
    let after = rig.chart.motion().position_at(ms(1450));
    ensure!(before == after, "redirect jumped {before:?} -> {after:?}");
    for f in steady(60, 1) {
        rig.frame(ms(1450) + f);
    }
    let m = rig.chart.motion();
    ensure!(
        m.position() == m.home(),
        "redirect ended at {:?}",
        m.position()
    );
    Ok(json!({
        "case": "properties",
        "scale": m.scale(), "opacity_after_cancel": r3(half), "color": m.color(),
        "mid_100ms": {"scale": r3(s), "opacity": r3(o), "color": c.map(r3)},
        "completions": m.completions().total(),
    }))
}

/// Drag, pause, release, throw, and catch mid-flight; both release modes.
fn drag(measure: &dyn TextMeasure, mode: Release) -> Result<Value, String> {
    let name = match mode {
        Release::Eased => "drag-eased",
        Release::Velocity => "drag-velocity",
    };
    let mut rig = Rig::new(measure)?;
    rig.key("m", ms(0))?;
    for f in steady(60, 1) {
        rig.frame(f);
    }
    if rig.chart.motion().release != mode {
        rig.key("l", ms(1000))?;
    }
    // Grab the centre, drag 60 units right over 100 ms, then hold still.
    let c = rig.centre();
    let start = rig.chart.motion().position();
    rig.pointer("down", c, ms(1100))?;
    ensure!(rig.chart.motion().dragging(), "{name}: tile not grabbed");
    for i in 1..=10u64 {
        rig.pointer("move", Point(c.0 + 6. * i as f64, c.1), ms(1100 + 10 * i))?;
    }
    let held = rig.chart.motion().position();
    ensure!(
        held == Point(start.0 + 60., start.1),
        "{name}: drag at {held:?}"
    );
    // The pause: no input for 300 ms. Nothing moves, no frame is asked for.
    let frames = rig.frames;
    for f in steady(60, 1).into_iter().take(18) {
        rig.frame(ms(1200) + f);
    }
    ensure!(
        rig.frames == frames,
        "{name}: frames requested during a paused drag"
    );
    ensure!(
        rig.chart.motion().position() == held,
        "{name}: paused drag moved"
    );
    // Release after the pause: zero velocity, so it stays put.
    rig.pointer("up", Point(c.0 + 60., c.1), ms(1500))?;
    ensure!(!rig.wants, "{name}: a still release asked for frames");
    ensure!(
        rig.chart.motion().position() == held,
        "{name}: still release moved"
    );
    // Grab again and throw: 40 units in 40 ms (1000 units/s) then release.
    let c = rig.centre();
    rig.pointer("down", c, ms(1600))?;
    ensure!(
        rig.chart.motion().position() == held,
        "{name}: regrab jumped"
    );
    for i in 1..=4u64 {
        rig.pointer("move", Point(c.0 + 10. * i as f64, c.1), ms(1600 + 10 * i))?;
    }
    let released = rig.chart.motion().position();
    rig.pointer("up", Point(c.0 + 40., c.1), ms(1640))?;
    ensure!(rig.wants, "{name}: throw asked for no frames");
    // Initial velocity of the thrown motion matches the pointer's.
    let h = ms(1);
    let v = (rig.chart.motion().position_at(ms(1640) + h).0 - released.0) / h.as_secs_f64();
    ensure!(
        (v - 1000.).abs() < 25.,
        "{name}: thrown at {v} units/s, pointer moved at 1000"
    );
    // Catch it mid-flight: no jump, then it stays.
    let mut caught = None;
    for f in steady(60, 1) {
        let now = ms(1640) + f;
        rig.frame(now);
        if f >= ms(100) {
            let at = rig.centre();
            let shown = rig.chart.motion().position();
            rig.pointer("down", at, now)?;
            let after = rig.chart.motion().position();
            ensure!(
                shown == after,
                "{name}: catch jumped {shown:?} -> {after:?}"
            );
            caught = Some((now, after));
            break;
        }
    }
    let (t, at) = caught.ok_or(format!("{name}: never caught"))?;
    ensure!(at.0 > released.0, "{name}: throw did not move");
    // The frame already requested is delivered once and asks for no more.
    rig.frame(t + ms(16));
    ensure!(!rig.wants, "{name}: frames continue while held");
    ensure!(
        rig.chart.motion().position() == at,
        "{name}: moved while held"
    );
    rig.pointer("up", rig.centre(), t + ms(300))?;
    ensure!(
        rig.chart.motion().position() == at,
        "{name}: moved after catch"
    );
    let m = rig.chart.motion();
    ensure!(m.capacity() == 0, "{name}: storage kept");
    let c = m.completions();
    ensure!(
        c.total() == m.started(),
        "{name}: {c:?} for {} started",
        m.started()
    );
    Ok(json!({
        "case": name,
        "held": [r3(held.0), r3(held.1)],
        "throw_velocity": r3(v),
        "caught_after_ms": as_ms(t - ms(1640)),
        "caught_at": [r3(at.0), r3(at.1)],
        "completions": c.total(),
    }))
}

/// Every M2 check. `Err` names the first failure.
pub fn run(measure: &dyn TextMeasure) -> Result<Value, String> {
    let mut rates = Vec::new();
    let mut reference: Option<Vec<(Duration, f64)>> = None;
    let mut schedules: Vec<(String, Vec<Duration>)> = [30u64, 60, 120, 144]
        .iter()
        .map(|hz| (format!("{hz}Hz"), steady(*hz, 1)))
        .collect();
    schedules.push(("late-frames".into(), late()));
    for (name, frames) in &schedules {
        for key in ["m", "n"] {
            let label = format!("{name}{}", if key == "n" { "-reversed" } else { "" });
            let (report, samples) = overlap(measure, &label, frames, key)?;
            // The same instant shows the same value on every schedule.
            if key == "m" {
                match &reference {
                    None => reference = Some(samples),
                    Some(r) => {
                        for (t, x) in &samples {
                            if let Some((_, rx)) = r.iter().find(|(rt, _)| rt == t) {
                                ensure!(rx == x, "{label}: {x} at {t:?}, 30 Hz showed {rx}");
                            }
                        }
                    }
                }
            }
            rates.push(report);
        }
    }
    Ok(json!({
        "schema": 1,
        "overlap": rates,
        "reverse": reverse_mid_burst(measure)?,
        "burst": burst(measure)?,
        "properties": properties(measure)?,
        "drag": [drag(measure, Release::Eased)?, drag(measure, Release::Velocity)?],
        "pass": true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    #[test]
    fn m2_acceptance_passes() {
        let book = bundled::book().unwrap();
        let report = run(&book).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(report["pass"], true);
        for case in report["overlap"].as_array().unwrap() {
            assert_eq!(case["displacement"].as_f64().unwrap().abs(), 500.);
            assert_eq!(case["idle_frames"], 0);
        }
    }
}
