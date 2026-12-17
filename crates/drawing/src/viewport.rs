//! Uniform affine map, composed in event order, independent of frame cadence.
use std::collections::VecDeque;
#[derive(Clone, Copy)]
struct Map {
    x: f64,
    y: f64,
    k: f64,
}
impl Default for Map {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            k: 1.,
        }
    }
}
struct Change {
    start: u32,
    duration: u32,
    curve: u32,
    map: Map,
}
impl Change {
    fn progress(&self, ms: u32) -> f64 {
        let elapsed = ms.wrapping_sub(self.start);
        if elapsed >= self.duration {
            return 1.;
        }
        let t = elapsed as f64 / self.duration as f64;
        match self.curve {
            0 => t,
            1 => t * t * (3. - 2. * t),
            _ => 1. - (1. - t).powi(3),
        }
    }
    fn compose(&self, base: Map, t: f64) -> Map {
        let k = 1. + (self.map.k - 1.) * t;
        Map {
            x: base.x * k + t * self.map.x,
            y: base.y * k + t * self.map.y,
            k: base.k * k,
        }
    }
}
#[derive(Default)]
pub struct Viewport {
    base: Map,
    pending: VecDeque<Change>,
    last: Option<u32>,
}
impl Viewport {
    fn sample(&mut self, ms: u32) -> Map {
        // A later short tween must not be folded ahead of an unfinished earlier zoom.
        while self
            .pending
            .front()
            .is_some_and(|c| ms.wrapping_sub(c.start) >= c.duration)
        {
            self.base = self.pending.pop_front().unwrap().compose(self.base, 1.);
        }
        if self.pending.is_empty() {
            self.pending = VecDeque::new();
        }
        self.pending
            .iter()
            .fold(self.base, |m, c| c.compose(m, c.progress(ms)))
    }
    pub fn pan_easy(&mut self, ms: u32, x: f64, y: f64, duration: u32, curve: u32) -> f64 {
        self.apply(5, ms, x, y, 1., duration, curve)
    }
    pub fn scroll_easy(&mut self, ms: u32, dy: f64, duration: u32, curve: u32) -> f64 {
        self.pan_easy(ms, 0., -dy, duration, curve)
    }
    pub fn zoom_easy(&mut self, ms: u32, x: f64, y: f64, k: f64, duration: u32, curve: u32) -> f64 {
        self.apply(4, ms, x, y, k, duration, curve)
    }
    pub fn apply(
        &mut self,
        op: u32,
        time: u32,
        x: f64,
        y: f64,
        k: f64,
        duration: u32,
        curve: u32,
    ) -> f64 {
        if op > 10
            || duration > 600000
            || curve > 2
            || !x.is_finite()
            || !y.is_finite()
            || x.abs() > 1e9
            || y.abs() > 1e9
            || !k.is_finite()
            || k <= 0.
        {
            return f64::NAN;
        }
        let ms = self
            .last
            .filter(|v| time.wrapping_sub(*v) > i32::MAX as u32)
            .unwrap_or(time);
        self.last = Some(ms);
        let now = self.sample(ms);
        let destination = || self.pending.iter().fold(self.base.k, |s, c| s * c.map.k);
        let map = match op {
            0 => return now.x,
            1 => return now.y,
            2 => return now.k,
            6 => return self.pending.len() as f64,
            7 => {
                self.base = now;
                self.pending = VecDeque::new();
                return now.k;
            }
            8 => return (x - now.x) / now.k,
            9 => return (y - now.y) / now.k,
            10 => return destination(),
            3 => {
                if !(0.0625..=32.).contains(&k) {
                    return f64::NAN;
                }
                self.pending.clear();
                self.base = now;
                if duration == 0 {
                    self.base = Map { x, y, k };
                    self.last = Some(time);
                    return k;
                }
                let ratio = k / now.k;
                Map {
                    x: x - now.x * ratio,
                    y: y - now.y * ratio,
                    k: ratio,
                }
            }
            4 => {
                if !(0.0625..=32.).contains(&(destination() * k)) {
                    return f64::NAN;
                }
                Map {
                    x: x * (1. - k),
                    y: y * (1. - k),
                    k,
                }
            }
            _ => Map { x, y, k: 1. },
        };
        if self.pending.len() >= 8192 {
            return f64::NAN;
        }
        self.pending.push_back(Change {
            start: ms,
            duration,
            curve,
            map,
        });
        self.sample(ms).k
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order_and_interrupt() {
        let mut v = Viewport::default();
        v.zoom_easy(0, 10., 0., 2., 200, 0);
        v.pan_easy(50, 3.25, 2., 0, 0);
        v.zoom_easy(50, 20., 0., 0.5, 0, 0);
        assert_eq!(v.apply(0, 100, 0., 0., 1., 0, 0), 9.125);
        v.apply(3, 100, 40., 0., 1., 100, 0);
        assert_eq!(v.apply(0, 150, 0., 0., 1., 0, 0), 24.5625);
        v.scroll_easy(200, 0.125, 0, 0);
        assert_eq!(v.apply(1, 200, 0., 0., 1., 0, 0), -0.125);
        assert!(v.zoom_easy(201, 0., 0., 0., 1, 1).is_nan());
        assert_eq!(v.apply(6, 201, 0., 0., 1., 0, 0), 0.);
    }
}
