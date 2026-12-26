//! Where a window's create time went (report only, docs/M11-BUDGETS.md).
//!
//! [Laps] is a lap timer: each [Laps::mark] names the time since the mark
//! before it, so steps cannot overlap. It reads the monotonic clock into a
//! fixed array and allocates nothing. A [Create] puts the laps next to the
//! judged total, which is measured without them; what no step covers is
//! reported as `other_ms`.

use serde_json::{json, Value};
use std::time::{Duration, Instant};

const MAX: usize = 16;

/// Laps of one create. Off (every mark a no-op) until [Laps::start].
#[derive(Debug, Clone, Copy, Default)]
pub struct Laps {
    last: Option<Instant>,
    laps: [(&'static str, Duration); MAX],
    len: usize,
}

impl Laps {
    /// The create began `at`, the judged time's own start.
    pub fn start(at: Instant) -> Self {
        Self {
            last: Some(at),
            ..Self::default()
        }
    }

    /// The step `name` ends now. Past [MAX] steps the time goes to "other".
    pub fn mark(&mut self, name: &'static str) {
        if let Some(last) = self.last {
            let now = Instant::now();
            if let Some(slot) = self.laps.get_mut(self.len) {
                *slot = (name, now.saturating_duration_since(last));
                self.len += 1;
            }
            self.last = Some(now);
        }
    }
}

/// One create: its judged total and its steps, whole microseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Create {
    /// The judged time.
    pub total_us: u64,
    steps: Vec<(&'static str, u64)>,
}

impl Create {
    /// `inside`: the steps of lap `outer`, as measured by the call it timed;
    /// they take that lap's place, and what they leave of it is "other".
    /// Without any, the lap stays as one step.
    pub fn new(
        total_us: u64,
        laps: &Laps,
        outer: &str,
        inside: &[(&'static str, Duration)],
    ) -> Self {
        let mut steps = Vec::new();
        for lap in &laps.laps[..laps.len] {
            let parts = if lap.0 == outer && !inside.is_empty() {
                inside
            } else {
                std::slice::from_ref(lap)
            };
            steps.extend(parts.iter().map(|(n, d)| (*n, d.as_micros() as u64)));
        }
        Self { total_us, steps }
    }

    /// `{total_ms, steps: [{step, ms}], other_ms}`, steps in the order they
    /// ran. `other_ms` is negative if steps overlap.
    pub fn report(&self) -> Value {
        let ms = |us: i64| us as f64 / 1000.;
        let named: u64 = self.steps.iter().map(|s| s.1).sum();
        let steps: Vec<Value> = self
            .steps
            .iter()
            .map(|(n, us)| json!({"step": n, "ms": ms(*us as i64)}))
            .collect();
        json!({
            "total_ms": ms(self.total_us as i64),
            "steps": steps,
            "other_ms": ms(self.total_us as i64 - named as i64),
        })
    }
}

/// Whether a [Create::report] accounts for exactly `judged_us`: nothing
/// negative, and steps plus other are the judged total.
pub fn adds_up(report: &Value, judged_us: u64) -> bool {
    let us = |v: &Value| v.as_f64().map(|ms| (ms * 1000.).round() as i64);
    let Some(steps) = report["steps"].as_array().filter(|s| !s.is_empty()) else {
        return false;
    };
    let parts: Option<Vec<i64>> = steps
        .iter()
        .map(|s| us(&s["ms"]))
        .chain([us(&report["other_ms"])])
        .collect();
    let judged = judged_us as i64;
    parts.is_some_and(|p| p.iter().all(|v| *v >= 0) && p.iter().sum::<i64>() == judged)
        && us(&report["total_ms"]) == Some(judged)
}

#[cfg(test)]
mod tests {
    use super::*;

    const US: fn(u64) -> Duration = Duration::from_micros;

    fn laps(of: &[(&'static str, u64)]) -> Laps {
        let mut l = Laps::default();
        for (i, (n, us)) in of.iter().enumerate() {
            l.laps[i] = (n, US(*us));
        }
        l.len = of.len();
        l
    }

    #[test]
    fn real_laps_and_other_add_up_to_the_judged_total() {
        let began = Instant::now();
        let mut l = Laps::start(began);
        for name in ["a", "b", "c"] {
            std::thread::sleep(Duration::from_millis(2));
            l.mark(name);
        }
        std::thread::sleep(Duration::from_millis(2));
        let total = began.elapsed().as_micros() as u64;
        let r = Create::new(total, &l, "", &[]).report();
        assert!(adds_up(&r, total), "{r}");
        assert_eq!(r["steps"].as_array().map(Vec::len), Some(3));
        assert!(r["other_ms"].as_f64() >= Some(1.), "the tail: {r}");
        // Negative control: the same report against another total.
        assert!(!adds_up(&r, total + 1));
    }

    #[test]
    fn a_wrong_breakdown_is_caught() {
        let good = Create::new(100, &laps(&[("a", 60), ("b", 30)]), "", &[]).report();
        assert!(adds_up(&good, 100), "{good}");
        // Overlapping steps, a step without its time, no "other", no steps.
        let overlap = Create::new(100, &laps(&[("a", 60), ("b", 60)]), "", &[]).report();
        assert_eq!(overlap["other_ms"], json!(-0.02));
        assert!(!adds_up(&overlap, 100));
        let mut lost = good.clone();
        lost["steps"][0]["ms"] = json!(0.);
        assert!(!adds_up(&lost, 100));
        let mut without = good.clone();
        without.as_object_mut().unwrap().remove("other_ms");
        assert!(!adds_up(&without, 100));
        assert!(!adds_up(
            &json!({"total_ms": 0.1, "steps": [], "other_ms": 0.1}),
            100
        ));
    }

    #[test]
    fn inner_steps_replace_their_lap_and_leave_the_rest_to_other() {
        let l = laps(&[("gl", 50), ("paint", 30)]);
        let c = Create::new(100, &l, "gl", &[("display", US(20)), ("context", US(25))]);
        assert_eq!(c.steps, [("display", 20), ("context", 25), ("paint", 30)]);
        assert_eq!(c.report()["other_ms"], json!(0.025));
        // The call reported no steps: its lap stays.
        assert_eq!(
            Create::new(100, &l, "gl", &[]).steps,
            [("gl", 50), ("paint", 30)]
        );
    }

    #[test]
    fn marks_outside_a_create_or_past_the_last_slot_record_nothing() {
        let mut off = Laps::default();
        off.mark("x");
        assert_eq!(off.len, 0);
        let mut full = Laps::start(Instant::now());
        for _ in 0..MAX + 3 {
            full.mark("x");
        }
        assert_eq!(full.len, MAX);
    }
}
