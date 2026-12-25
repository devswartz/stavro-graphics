//! Portable animation: easing curves and additive tracks driven only by the
//! view's monotonic `now`.
//!
//! A [Track] holds a *settled* value plus any number of running relative
//! contributions. Each contribution moves the value by a fixed `delta` along
//! an [Easing] curve over its own duration; the presented value is the
//! settled value plus every contribution's eased share. Contributions start,
//! overlap, reverse and cancel independently, so a burst of input never
//! restarts or snaps a motion that is already running.
//!
//! The value at time `t` depends only on `t`, never on how many frames ran
//! before it: a 30 Hz host, a 144 Hz host and a host that drops frames all
//! present the same number at the same instant. When a contribution reaches
//! its end it is folded into the settled value (adding exactly `delta`) and
//! its storage is released, and [Track::advance] reports its completion
//! once. When nothing is left running, [Track::is_settled] is true and the
//! view stops asking for frames.
//!
//! No wall clock is read here: every call takes `now`, the monotonic time the
//! host passed to the view.

use crate::Point;
use std::time::Duration;

/// A timing curve from progress `u` in `[0, 1]` to eased progress. Every
/// curve maps `u <= 0` to exactly `0.0` and `u >= 1` to exactly `1.0`, so a
/// finished contribution contributes its whole delta with no rounding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Easing {
    /// Constant speed: eased progress equals `u`.
    Linear,
    /// CSS `ease`: cubic-bezier(0.25, 0.1, 0.25, 1).
    Ease,
    /// CSS `ease-in`: cubic-bezier(0.42, 0, 1, 1).
    EaseIn,
    /// CSS `ease-out`: cubic-bezier(0, 0, 0.58, 1).
    EaseOut,
    /// CSS `ease-in-out`: cubic-bezier(0.42, 0, 0.58, 1).
    EaseInOut,
    /// A CSS-style cubic bezier through (0,0), (x1,y1), (x2,y2), (1,1).
    /// `x1` and `x2` are clamped to `[0, 1]` so the curve is a function of
    /// time; `y1` and `y2` may overshoot.
    CubicBezier(f64, f64, f64, f64),
    /// Exponential decay normalised to the interval:
    /// `(1 - e^(-k u)) / (1 - e^(-k))`. Used for velocity-driven release;
    /// see [Fling]. `k <= 0` is linear.
    Decay(f64),
}

impl Easing {
    /// Eased progress at `u`, clamped to the exact end points.
    pub fn at(self, u: f64) -> f64 {
        if u.is_nan() || u <= 0. {
            return 0.;
        }
        if u >= 1. {
            return 1.;
        }
        match self {
            Easing::Linear => u,
            Easing::Ease => bezier(0.25, 0.1, 0.25, 1., u),
            Easing::EaseIn => bezier(0.42, 0., 1., 1., u),
            Easing::EaseOut => bezier(0., 0., 0.58, 1., u),
            Easing::EaseInOut => bezier(0.42, 0., 0.58, 1., u),
            Easing::CubicBezier(x1, y1, x2, y2) => bezier(x1, y1, x2, y2, u),
            Easing::Decay(k) if k > 1e-9 => (-(-k * u).exp_m1()) / (-(-k).exp_m1()),
            Easing::Decay(_) => u,
        }
    }

    /// Slope of the curve at `u = 0` (eased progress per unit progress).
    pub fn initial_slope(self) -> f64 {
        fn bez(x1: f64, y1: f64) -> f64 {
            if x1 > 0. {
                y1 / x1
            } else if y1 > 0. {
                f64::INFINITY
            } else {
                0.
            }
        }
        match self {
            Easing::Linear => 1.,
            Easing::Ease => bez(0.25, 0.1),
            Easing::EaseIn => 0.,
            Easing::EaseOut => f64::INFINITY,
            Easing::EaseInOut => 0.,
            Easing::CubicBezier(x1, y1, _, _) => bez(x1.clamp(0., 1.), y1),
            Easing::Decay(k) if k > 1e-9 => k / (-(-k).exp_m1()),
            Easing::Decay(_) => 1.,
        }
    }
}

/// Solve a unit cubic bezier for `y` at time `x` (Newton, then bisection).
fn bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    let (x1, x2) = (x1.clamp(0., 1.), x2.clamp(0., 1.));
    // Polynomial coefficients of B(s) = ((a s + b) s + c) s.
    let cx = 3. * x1;
    let bx = 3. * (x2 - x1) - cx;
    let ax = 1. - cx - bx;
    let cy = 3. * y1;
    let by = 3. * (y2 - y1) - cy;
    let ay = 1. - cy - by;
    let sx = |s: f64| ((ax * s + bx) * s + cx) * s;
    let dx = |s: f64| (3. * ax * s + 2. * bx) * s + cx;
    const EPS: f64 = 1e-12;
    let mut s = x;
    let mut solved = false;
    for _ in 0..8 {
        let err = sx(s) - x;
        if err.abs() < EPS {
            solved = true;
            break;
        }
        let d = dx(s);
        if d.abs() < 1e-9 {
            break;
        }
        s -= err / d;
    }
    if !solved || !(0. ..=1.).contains(&s) {
        let (mut lo, mut hi) = (0., 1.);
        s = x;
        for _ in 0..64 {
            let v = sx(s);
            if (v - x).abs() < EPS {
                break;
            }
            if v < x {
                lo = s;
            } else {
                hi = s;
            }
            s = 0.5 * (lo + hi);
        }
    }
    ((ay * s + by) * s + cy) * s
}

/// A value a [Track] can animate: a vector space over `f64`.
pub trait Animatable: Copy + PartialEq + std::fmt::Debug {
    /// The additive identity: no change.
    fn zero() -> Self;
    /// `self + other`.
    fn add(self, other: Self) -> Self;
    /// `self - other`.
    fn sub(self, other: Self) -> Self;
    /// `self` multiplied by the factor `by`.
    fn scale(self, by: f64) -> Self;
}

impl Animatable for f64 {
    fn zero() -> Self {
        0.
    }
    fn add(self, o: Self) -> Self {
        self + o
    }
    fn sub(self, o: Self) -> Self {
        self - o
    }
    fn scale(self, by: f64) -> Self {
        self * by
    }
}

impl Animatable for Point {
    fn zero() -> Self {
        Point(0., 0.)
    }
    fn add(self, o: Self) -> Self {
        Point(self.0 + o.0, self.1 + o.1)
    }
    fn sub(self, o: Self) -> Self {
        Point(self.0 - o.0, self.1 - o.1)
    }
    fn scale(self, by: f64) -> Self {
        Point(self.0 * by, self.1 * by)
    }
}

/// Four channels, e.g. a colour as unpremultiplied RGBA in `0.0..=255.0`.
impl Animatable for [f64; 4] {
    fn zero() -> Self {
        [0.; 4]
    }
    fn add(self, o: Self) -> Self {
        std::array::from_fn(|i| self[i] + o[i])
    }
    fn sub(self, o: Self) -> Self {
        std::array::from_fn(|i| self[i] - o[i])
    }
    fn scale(self, by: f64) -> Self {
        self.map(|c| c * by)
    }
}

/// Names one contribution on one track. Unique within its track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AnimationId(pub u64);

/// How a contribution ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Ran to its end; its whole delta is now settled.
    Finished,
    /// Was reversed and ran back to its start; it added nothing.
    Returned,
    /// Stopped early; its presented share at that instant was settled.
    Cancelled,
}

/// One completion notification. Each contribution produces exactly one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Completion {
    /// The contribution that ended.
    pub id: AnimationId,
    /// How it ended.
    pub outcome: Outcome,
    /// When it ended: its scheduled end time for [Outcome::Finished] and
    /// [Outcome::Returned] (even if the frame that noticed came later), or
    /// the cancel time.
    pub at: Duration,
}

#[derive(Debug, Clone, Copy)]
enum Run {
    /// Progress `(now - start) / duration`.
    Forward { start: Duration },
    /// Progress `(zero_at - now) / duration`: running back to the start.
    Back { zero_at: Duration },
}

#[derive(Debug, Clone, Copy)]
struct Contribution<T> {
    id: AnimationId,
    delta: T,
    duration: Duration,
    easing: Easing,
    run: Run,
}

impl<T: Animatable> Contribution<T> {
    /// When it ends, and whether it ends at its full delta.
    fn end(&self) -> (Duration, bool) {
        match self.run {
            Run::Forward { start } => (start.saturating_add(self.duration), true),
            Run::Back { zero_at } => (zero_at, false),
        }
    }

    fn progress(&self, now: Duration) -> f64 {
        // Integer nanoseconds over integer nanoseconds: one rounding, so
        // the same instant gives the same progress on every path.
        let d = self.duration.as_nanos() as f64;
        match self.run {
            Run::Forward { start } => {
                if now >= start.saturating_add(self.duration) {
                    1.
                } else {
                    now.saturating_sub(start).as_nanos() as f64 / d
                }
            }
            Run::Back { zero_at } => {
                if now >= zero_at {
                    0.
                } else {
                    (zero_at - now).as_nanos() as f64 / d
                }
            }
        }
    }

    fn share(&self, now: Duration) -> T {
        let e = self.easing.at(self.progress(now));
        if e == 1. {
            self.delta
        } else if e == 0. {
            T::zero()
        } else {
            self.delta.scale(e)
        }
    }

    /// Elapsed progress time at `now`, as if it were running forward.
    fn elapsed(&self, now: Duration) -> Duration {
        match self.run {
            Run::Forward { start } => now.saturating_sub(start).min(self.duration),
            Run::Back { zero_at } => zero_at.saturating_sub(now).min(self.duration),
        }
    }
}

/// An animated value: settled state plus running relative contributions.
///
/// Call [Track::advance] once per frame with the view's `now` before reading
/// [Track::value]. Times that go backwards are treated as the latest time
/// seen, so a late or duplicated frame can never move a value backwards in
/// time.
#[derive(Debug, Clone)]
pub struct Track<T> {
    settled: T,
    items: Vec<Contribution<T>>,
    next_id: u64,
    now: Duration,
}

impl<T: Animatable> Track<T> {
    /// A settled track at `value` with nothing running.
    pub fn new(value: T) -> Self {
        Track {
            settled: value,
            items: Vec::new(),
            next_id: 0,
            now: Duration::ZERO,
        }
    }

    /// The settled value: everything that has finished or was cancelled.
    pub fn settled(&self) -> T {
        self.settled
    }

    /// The presented value at the latest `now` this track has seen.
    pub fn value(&self) -> T {
        self.value_at(self.now)
    }

    /// The presented value at `t` without folding anything (read-only).
    pub fn value_at(&self, t: Duration) -> T {
        self.items
            .iter()
            .fold(self.settled, |v, c| v.add(c.share(t)))
    }

    /// Where the value comes to rest if nothing else is added.
    pub fn target(&self) -> T {
        self.items.iter().fold(self.settled, |v, c| match c.run {
            Run::Forward { .. } => v.add(c.delta),
            Run::Back { .. } => v,
        })
    }

    /// One running contribution's presented share at `t` (read-only), or
    /// `None` if it is not running. Lets a caller compose contributions
    /// itself instead of summing them (see [crate::viewport]).
    pub fn share_of(&self, id: AnimationId, t: Duration) -> Option<T> {
        self.items.iter().find(|c| c.id == id).map(|c| c.share(t))
    }

    /// Where one running contribution comes to rest: its delta if it runs
    /// forward, zero if it was reversed. `None` if it is not running.
    pub fn heading_of(&self, id: AnimationId) -> Option<T> {
        self.items.iter().find(|c| c.id == id).map(|c| match c.run {
            Run::Forward { .. } => c.delta,
            Run::Back { .. } => T::zero(),
        })
    }

    /// No contribution is running: the view needs no further frames for it.
    pub fn is_settled(&self) -> bool {
        self.items.is_empty()
    }

    /// Running contributions.
    pub fn active(&self) -> usize {
        self.items.len()
    }

    /// Contributions the track has room for without allocating. Zero once
    /// settled: finished storage is released, not kept.
    pub fn capacity(&self) -> usize {
        self.items.capacity()
    }

    fn clock(&mut self, now: Duration) -> Duration {
        self.now = self.now.max(now);
        self.now
    }

    /// Start moving by `delta` from `now`, on top of whatever is running.
    pub fn add(
        &mut self,
        delta: T,
        now: Duration,
        duration: Duration,
        easing: Easing,
    ) -> AnimationId {
        let now = self.clock(now);
        let id = AnimationId(self.next_id);
        self.next_id += 1;
        self.items.push(Contribution {
            id,
            delta,
            duration,
            easing,
            run: Run::Forward { start: now },
        });
        id
    }

    /// Redirect: head for `target` from wherever the motion is going now,
    /// without a jump. Adds `target - self.target()` as a new contribution;
    /// running ones continue, so the velocity stays continuous.
    pub fn animate_to(
        &mut self,
        target: T,
        now: Duration,
        duration: Duration,
        easing: Easing,
    ) -> Option<AnimationId> {
        let delta = target.sub(self.target());
        (delta != T::zero()).then(|| self.add(delta, now, duration, easing))
    }

    /// Reverse one contribution: it runs back to its start along the same
    /// curve, mirrored in time, taking as long as it had run. Reversing a
    /// reversed one sends it forward again. No-op (false) if it is not running
    /// or has already reached its end at `now`.
    pub fn reverse(&mut self, id: AnimationId, now: Duration) -> bool {
        let now = self.clock(now);
        let Some(c) = self.items.iter_mut().find(|c| c.id == id) else {
            return false;
        };
        // Already at its end: it finishes (next advance), it does not turn.
        if c.end().0 <= now {
            return false;
        }
        let e = c.elapsed(now);
        c.run = match c.run {
            Run::Forward { .. } => Run::Back {
                zero_at: now.saturating_add(e),
            },
            Run::Back { .. } => Run::Forward {
                start: now.saturating_sub(e),
            },
        };
        true
    }

    /// Reverse every running contribution.
    pub fn reverse_all(&mut self, now: Duration) -> usize {
        let ids: Vec<_> = self.items.iter().map(|c| c.id).collect();
        ids.iter().filter(|id| self.reverse(**id, now)).count()
    }

    /// Stop one contribution where it is: its presented share at `now` is
    /// settled and it reports [Outcome::Cancelled].
    pub fn cancel(&mut self, id: AnimationId, now: Duration) -> Option<Completion> {
        let now = self.clock(now);
        let i = self.items.iter().position(|c| c.id == id)?;
        let c = self.items.remove(i);
        self.settled = self.settled.add(c.share(now));
        self.release();
        Some(Completion {
            id,
            outcome: Outcome::Cancelled,
            at: now,
        })
    }

    /// Freeze the whole track at its presented value (e.g. on a grab).
    /// Contributions already past their end at `now` finish normally.
    pub fn cancel_all(&mut self, now: Duration) -> Vec<Completion> {
        let mut done = self.advance(now);
        let now = self.now;
        for c in std::mem::take(&mut self.items) {
            self.settled = self.settled.add(c.share(now));
            done.push(Completion {
                id: c.id,
                outcome: Outcome::Cancelled,
                at: now,
            });
        }
        self.release();
        done
    }

    /// Cancel everything and jump to `value` (a drag moving the object).
    pub fn set(&mut self, value: T, now: Duration) -> Vec<Completion> {
        let done = self.cancel_all(now);
        self.settled = value;
        done
    }

    /// Move to `now`: fold every contribution that has ended into the
    /// settled value, release its storage, and report each completion once,
    /// in order of end time.
    ///
    /// Folding runs in (end time, id) order whatever the frame schedule, so
    /// the settled value is the same sum on every host.
    pub fn advance(&mut self, now: Duration) -> Vec<Completion> {
        let now = self.clock(now);
        if !self.items.iter().any(|c| c.end().0 <= now) {
            return Vec::new();
        }
        let mut ended: Vec<Contribution<T>> = Vec::new();
        self.items.retain(|c| {
            let done = c.end().0 <= now;
            if done {
                ended.push(*c);
            }
            !done
        });
        ended.sort_by_key(|c| (c.end().0, c.id));
        let done = ended
            .iter()
            .map(|c| {
                let (at, full) = c.end();
                if full {
                    self.settled = self.settled.add(c.delta);
                }
                Completion {
                    id: c.id,
                    outcome: if full {
                        Outcome::Finished
                    } else {
                        Outcome::Returned
                    },
                    at,
                }
            })
            .collect();
        self.release();
        done
    }

    /// The end of the last running contribution, if any.
    pub fn finishes_at(&self) -> Option<Duration> {
        self.items.iter().map(|c| c.end().0).max()
    }

    fn release(&mut self) {
        if self.items.is_empty() {
            self.items = Vec::new();
        } else if self.items.capacity() > 4 * self.items.len().max(4) {
            self.items.shrink_to(2 * self.items.len());
        }
    }
}

impl<T: Animatable + Default> Default for Track<T> {
    fn default() -> Self {
        Track::new(T::default())
    }
}

/// A velocity-driven release: exponential deceleration from `velocity`
/// (units per second) at `rate` (1/s) until the speed falls to `rest`.
///
/// Add it to a track with `track.add(f.delta, now, f.duration, f.easing)`:
/// the motion's initial slope equals the release velocity, so a thrown
/// object leaves the pointer without a kink.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fling {
    /// Total displacement to add, in the velocity's units.
    pub delta: Point,
    /// How long the motion runs, in whole milliseconds.
    pub duration: Duration,
    /// The [Easing::Decay] curve that gives the deceleration.
    pub easing: Easing,
}

impl Fling {
    /// `None` when the release is slower than `rest` (nothing to throw).
    pub fn new(velocity: Point, rate: f64, rest: f64) -> Option<Fling> {
        let speed = velocity.0.hypot(velocity.1);
        if !(speed > rest && rest > 0. && rate > 0.) {
            return None;
        }
        let secs = (speed / rest).ln() / rate;
        // Whole milliseconds: the end time is an exact Duration and does
        // not depend on the last digits of a platform's `ln`.
        let duration = Duration::from_millis((secs * 1e3).round().max(1.) as u64);
        let k = rate * duration.as_secs_f64();
        let travelled = -(-k).exp_m1() / rate;
        Some(Fling {
            delta: velocity.scale(travelled),
            duration,
            easing: Easing::Decay(k),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    const CURVES: [Easing; 8] = [
        Easing::Linear,
        Easing::Ease,
        Easing::EaseIn,
        Easing::EaseOut,
        Easing::EaseInOut,
        Easing::CubicBezier(0.3, 1.4, 0.6, -0.2),
        Easing::Decay(4.),
        Easing::Decay(0.),
    ];

    #[test]
    fn every_curve_hits_its_end_points_exactly() {
        for e in CURVES {
            assert_eq!(e.at(0.), 0., "{e:?}");
            assert_eq!(e.at(-1.), 0., "{e:?}");
            assert_eq!(e.at(1.), 1., "{e:?}");
            assert_eq!(e.at(7.), 1., "{e:?}");
            assert_eq!(e.at(f64::NAN), 0., "{e:?}");
        }
    }

    #[test]
    fn standard_curves_match_known_values() {
        // Reference values of the CSS curves (e.g. Chromium's UnitBezier).
        let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(close(Easing::Linear.at(0.25), 0.25));
        assert!(close(Easing::EaseInOut.at(0.5), 0.5));
        assert!(close(Easing::Ease.at(0.5), 0.8024033877399112));
        assert!(close(Easing::EaseIn.at(0.5), 0.3153568125725058));
        assert!(close(Easing::EaseOut.at(0.5), 0.6846431874274942));
        // Monotonic where the control points are.
        for e in [
            Easing::Ease,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseInOut,
            Easing::Decay(3.),
        ] {
            let mut last = 0.;
            for i in 1..=1000 {
                let v = e.at(i as f64 / 1000.);
                assert!(v >= last, "{e:?} at {i}");
                last = v;
            }
        }
        // A bezier with y outside [0,1] overshoots.
        assert!(Easing::CubicBezier(0.3, 1.6, 0.6, 1.).at(0.5) > 1.);
    }

    #[test]
    fn decay_slope_matches_its_formula() {
        let e = Easing::Decay(3.);
        let h = 1e-7;
        let numeric = e.at(h) / h;
        assert!((numeric - e.initial_slope()).abs() < 1e-4);
        let b = Easing::CubicBezier(0.2, 0.6, 0.4, 1.);
        assert!((b.at(h) / h - b.initial_slope()).abs() < 1e-3);
    }

    /// The required overlap test: five +100 moves at 0, 50, 100, 150 and
    /// 200 ms, each 200 ms long.
    fn burst(easing: Easing) -> Track<f64> {
        let mut t = Track::new(0.);
        for i in 0..5 {
            t.add(100., ms(50 * i), ms(200), easing);
        }
        t
    }

    /// Run the burst on a host at `frames`: each move arrives with its own
    /// timestamp before the first frame at or after it. Checks every frame
    /// against the read-only truth and returns (track, completions, frames
    /// until settled, settle time).
    fn run_burst(easing: Easing, frames: &[Duration]) -> (Track<f64>, usize, Duration) {
        let truth = burst(easing);
        let mut t = Track::new(0.);
        let mut next = 0u64;
        let mut done = 0;
        for &now in frames {
            while next < 5 && ms(50 * next) <= now {
                t.add(100., ms(50 * next), ms(200), easing);
                next += 1;
            }
            done += t.advance(now).len();
            assert_eq!(t.value(), truth.value_at(now), "{easing:?} at {now:?}");
            if next == 5 && t.is_settled() {
                return (t, done, now);
            }
        }
        panic!("did not settle");
    }

    #[test]
    fn five_overlapping_moves_settle_at_exactly_500() {
        for e in CURVES {
            // Start each move at its own time, as input would arrive.
            let mut t = Track::new(0.);
            let mut done = 0;
            for f in 0..=40u64 {
                let now = ms(f * 10);
                if f % 5 == 0 && f <= 20 {
                    t.add(100., now, ms(200), e);
                }
                done += t.advance(now).len();
            }
            assert_eq!(t.value(), 500., "{e:?}");
            assert_eq!(t.settled(), 500.);
            assert!(t.is_settled());
            assert_eq!(t.capacity(), 0, "storage released");
            assert_eq!(done, 5, "each completion once");
        }
    }

    #[test]
    fn same_values_at_any_frame_rate() {
        for e in CURVES {
            for hz in [30u64, 60, 120, 144] {
                let frames: Vec<_> = (0..200)
                    .map(|i| Duration::from_nanos(i * 1_000_000_000 / hz))
                    .collect();
                let (t, done, at) = run_burst(e, &frames);
                assert_eq!(t.value(), 500., "{e:?} {hz} Hz");
                assert_eq!(done, 5);
                // Settled on the first frame at or after 400 ms.
                let first = frames.iter().find(|f| **f >= ms(400)).unwrap();
                assert_eq!(at, *first, "{hz} Hz");
            }
        }
    }

    #[test]
    fn late_frame_lands_where_it_should() {
        // 60 Hz, then a 283 ms stall, then 60 Hz again.
        let frames = [0, 16, 33, 316, 333, 350, 366, 383, 400, 416].map(ms);
        let (t, done, at) = run_burst(Easing::Ease, &frames);
        assert_eq!((t.value(), done, at), (500., 5, ms(400)));
        // The late frame reports what ended during the stall, with the
        // scheduled end times.
        let mut t = Track::new(0.);
        for i in 0..5 {
            t.add(100., ms(50 * i), ms(200), Easing::Ease);
        }
        let done = t.advance(ms(316));
        assert_eq!(
            done.iter().map(|c| c.at).collect::<Vec<_>>(),
            [ms(200), ms(250), ms(300)]
        );
        let shown = t.value();
        // A stale frame cannot move time back.
        assert!(t.advance(ms(100)).is_empty());
        assert_eq!(t.value(), shown);
        t.advance(ms(400));
        assert_eq!(t.value(), 500.);
    }

    #[test]
    fn reverse_runs_back_along_the_same_curve() {
        let mut t = Track::new(0.);
        let id = t.add(100., ms(0), ms(200), Easing::EaseOut);
        t.advance(ms(80));
        let at80 = t.value();
        assert!(t.reverse(id, ms(80)));
        // Mirrored: 40 ms later it shows the value it had at 40 ms.
        t.advance(ms(120));
        assert_eq!(t.value(), 100. * Easing::EaseOut.at(40. / 200.));
        let done = t.advance(ms(160));
        assert_eq!(t.value(), 0.);
        assert_eq!(
            done,
            [Completion {
                id,
                outcome: Outcome::Returned,
                at: ms(160)
            }]
        );
        assert!(at80 > 0.);
        // Re-reverse in flight goes forward again from the same point.
        let id = t.add(100., ms(200), ms(200), Easing::Linear);
        t.reverse(id, ms(300));
        t.reverse(id, ms(350));
        t.advance(ms(350));
        assert_eq!(t.value(), 0. + 100. * (50. / 200.));
        t.advance(ms(500));
        assert_eq!(t.value(), 100.);
    }

    #[test]
    fn cancel_freezes_and_redirect_does_not_jump() {
        let mut t = Track::new(Point(0., 0.));
        let a = t.add(Point(100., 0.), ms(0), ms(200), Easing::Linear);
        t.advance(ms(50));
        let c = t.cancel(a, ms(50)).unwrap();
        assert_eq!(c.outcome, Outcome::Cancelled);
        assert_eq!(t.value(), Point(25., 0.));
        assert!(t.cancel(a, ms(60)).is_none(), "only once");
        t.add(Point(0., 100.), ms(50), ms(100), Easing::Linear);
        t.advance(ms(100));
        let before = t.value();
        t.animate_to(Point(0., 0.), ms(100), ms(100), Easing::EaseInOut);
        assert_eq!(t.value_at(ms(100)), before, "redirect is continuous");
        assert_eq!(t.target(), Point(0., 0.));
        t.advance(ms(200));
        assert_eq!(t.value(), Point(0., 0.));
        assert!(t.is_settled());
    }

    #[test]
    fn grab_and_set_keep_the_presented_value() {
        let mut t = Track::new(Point(0., 0.));
        t.add(Point(100., 40.), ms(0), ms(300), Easing::Ease);
        t.advance(ms(120));
        let shown = t.value();
        let done = t.cancel_all(ms(120));
        assert_eq!(done.len(), 1);
        assert_eq!(t.value(), shown, "grab: no jump");
        assert_eq!(t.settled(), shown);
        t.set(Point(5., 5.), ms(130));
        assert_eq!(t.value(), Point(5., 5.));
        assert_eq!(t.capacity(), 0);
    }

    #[test]
    fn long_burst_keeps_storage_bounded() {
        // One +1 move every 10 ms for 5 s, each 200 ms long, at 60 Hz.
        let mut t = Track::new(0.);
        let mut done = 0;
        let mut peak = 0;
        let mut f = 0u64;
        let mut next_add = Duration::ZERO;
        let mut added = 0;
        loop {
            let now = Duration::from_nanos(f * 1_000_000_000 / 60);
            while next_add <= now && next_add < Duration::from_secs(5) {
                t.add(1., next_add, ms(200), Easing::EaseOut);
                next_add += ms(10);
                added += 1;
            }
            done += t.advance(now).len();
            peak = peak.max(t.capacity());
            if t.is_settled() && next_add >= Duration::from_secs(5) {
                break;
            }
            f += 1;
        }
        assert_eq!(added, 500);
        assert_eq!(done, 500);
        assert_eq!(t.value(), 500.);
        assert!(peak <= 64, "peak capacity {peak}");
        assert_eq!(t.capacity(), 0);
    }

    #[test]
    fn fling_starts_at_the_release_velocity() {
        let f = Fling::new(Point(600., -800.), 5., 20.).unwrap();
        let d = f.duration.as_secs_f64();
        let slope = f.easing.initial_slope() / d;
        assert!((f.delta.0 * slope - 600.).abs() < 1e-6);
        assert!((f.delta.1 * slope + 800.).abs() < 1e-6);
        // Speed at the end is `rest`.
        let h = 1e-6;
        let end = (f.easing.at(1.) - f.easing.at(1. - h)) / h / d;
        // Within the whole-millisecond rounding of the duration.
        assert!((f.delta.0.hypot(f.delta.1) * end - 20.).abs() < 0.1);
        assert!(Fling::new(Point(5., 0.), 5., 20.).is_none());
    }
}
