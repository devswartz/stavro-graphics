//! Clock-injected scalar tracks. Sampling never calls into the host.
#[derive(Default)]
pub struct Track {
    settled: f64,
    origin: f64,
    completed: u32,
    active: Vec<Move>,
    last: Option<u32>,
}
struct Move {
    start: u32,
    duration: u32,
    delta: f64,
    curve: u32,
}
impl Track {
    fn sample(&mut self, now: u32) -> f64 {
        let mut pending = 0.;
        self.active.retain(|m| {
            let elapsed = now.wrapping_sub(m.start);
            if elapsed >= m.duration {
                self.settled += m.delta;
                self.completed = self.completed.saturating_add(1);
                return false;
            }
            let t = elapsed as f64 / m.duration as f64;
            let weight = weight(t, m.curve);
            pending += weight * m.delta;
            true
        });
        if self.active.is_empty() {
            self.active = Vec::new()
        }
        self.settled + pending
    }
    pub fn apply(&mut self, op: u32, ms: u32, value: f64, duration: u32, curve: u32) -> f64 {
        if op > 8
            || !value.is_finite()
            || value.abs() > 1e12
            || ((2..=4).contains(&op) && (!(1..=600_000).contains(&duration) || curve > 2))
        {
            return f64::NAN;
        }
        if op == 1 {
            *self = Self {
                settled: value,
                origin: value,
                last: Some(ms),
                ..Self::default()
            };
            return value;
        }
        // Ignore stale timestamps, including an earlier frame timestamp after an input.
        let now = self
            .last
            .filter(|t| ms.wrapping_sub(*t) > i32::MAX as u32)
            .unwrap_or(ms);
        self.last = Some(now);
        let current = self.sample(now);
        match op {
            0 => current,
            6 => self.active.len() as f64,
            7 => std::mem::take(&mut self.completed) as f64,
            8 => self.active.capacity() as f64,
            5 => {
                self.settled = current;
                self.active = Vec::new();
                current
            }
            _ => {
                let delta = if op == 2 {
                    if self.active.len() >= 4096 {
                        return f64::NAN;
                    }
                    if self.active.is_empty() {
                        self.origin = current;
                    }
                    value
                } else {
                    let target = if op == 4 { self.origin } else { value };
                    self.active.clear();
                    self.settled = current;
                    self.origin = current;
                    target - current
                };
                self.active.push(Move {
                    start: now,
                    duration,
                    delta,
                    curve,
                });
                current
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_cancel_redirect_reverse_and_wrap() {
        let mut t = Track::default();
        assert!(t.apply(2, 0, 0., 0, 1).is_nan());
        assert!(t.apply(3, 0, f64::NAN, 100, 1).is_nan());
        t.apply(1, u32::MAX - 9, 0., 0, 0);
        t.apply(2, u32::MAX - 9, 100., 40, 0);
        assert_eq!(t.apply(3, 10, 150., 100, 0), 50.);
        assert_eq!(t.apply(4, 60, 0., 100, 0), 100.);
        assert_eq!(t.apply(5, 110, 0., 0, 0), 75.);
        assert_eq!(t.apply(0, 900, 0., 0, 0), 75.);
        assert_eq!(t.apply(7, 900, 0., 0, 0), 0.);
        assert_eq!(t.apply(8, 900, 0., 0, 0), 0.);
    }
}

fn weight(t: f64, curve: u32) -> f64 {
    match curve {
        0 => t,
        1 => t * t * (3. - 2. * t),
        _ => 1. - (1. - t) * (1. - t) * (1. - t),
    }
}

/// Sample an independent span. Out-of-order seeks never mutate a track.
pub fn effect(ms: f64, start: f64, duration: u32, curve: u32, from: f64, to: f64) -> f64 {
    if ![ms, start, from, to].iter().all(|v| v.is_finite()) || curve > 2 || start < 0. {
        return f64::NAN;
    }
    if ms < start {
        return from;
    }
    if ms - start >= duration as f64 {
        return to;
    }
    let w = weight((ms - start) / duration as f64, curve);
    (1. - w) * from + w * to
}
