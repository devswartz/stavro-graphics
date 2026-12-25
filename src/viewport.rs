//! An optional, reusable viewport: a page-to-view [Transform] (uniform
//! scale plus translation) that zooms, pans and scrolls immediately or
//! eased, on the [anim](crate::anim) core.
//!
//! Every navigation request is one *step*: the map
//!
//! ```text
//! v  ->  anchor + g^e (v - anchor) + e * pan        (view units)
//! ```
//!
//! where `g` is the step's zoom factor and `e` its eased progress from
//! `0` to `1`. Progress comes from one contribution of a [Track] per step,
//! so durations, easing curves, the monotonic clock and completions are the
//! M2 animation core. The displayed transform is the settled transform with
//! every step applied *in input order*, the latest outermost:
//!
//! - **Relative zoom multiplies.** A zoom step scales about its own anchor
//!   in view units; scales of successive steps multiply. While a step runs,
//!   its anchor stays fixed (the zoom is `g^e` about the anchor), so a burst
//!   of zooms at one cursor keeps the same document point under the cursor
//!   at every sample, not only at the end.
//! - **Relative pans and scrolls add.** A pan step adds `e * pan` view
//!   units of displacement; two overlapping pans present the sum of their
//!   eased shares.
//! - **Absolute destinations retarget from the displayed state.**
//!   [Viewport::animate_to] (and [Viewport::zoom_to_easy],
//!   [Viewport::scroll_to_easy]) freeze whatever is running where it is
//!   displayed and add one step from there to the destination.
//! - **Exact at rest.** A finished step is applied with its exact factor
//!   `g` (never `exp(ln g)`), and a finished absolute step lands on its
//!   destination bit for bit. Five ×1.1 zooms therefore settle at the
//!   floating-point product `1.1 * 1.1 * 1.1 * 1.1 * 1.1` taken in input
//!   order (`1.6105100000000008`, within 1e-15 of 1.61051).
//!
//! Finished steps fold into the settled transform in input order as soon as
//! every earlier step has finished, and their storage is released. Folding
//! is the same left-to-right computation as presenting, so the presented
//! transform at a given instant does not depend on the frame schedule.
//!
//! Policy (which input zooms, by how much, eased or not, limits) belongs to
//! the view that owns the viewport.

use crate::anim::{AnimationId, Completion, Easing, Fling, Outcome, Track};
use crate::{Point, Rect, Transform};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Map {
    /// Zoom factor about `anchor` at full progress. Always finite and > 0.
    factor: f64,
    anchor: Point,
    /// View units of displacement at full progress, after the zoom.
    pan: Point,
    /// For an absolute step: the exact transform it lands on.
    target: Option<Transform>,
}

impl Map {
    fn apply(&self, e: f64, t: Transform) -> Transform {
        if e == 0. {
            return t;
        }
        if e == 1. {
            if let Some(target) = self.target {
                return target;
            }
        }
        let g = if e == 1. {
            self.factor
        } else {
            self.factor.powf(e)
        };
        let Point(ax, ay) = self.anchor;
        Transform {
            offset: Point(
                ax + g * (t.offset.0 - ax) + e * self.pan.0,
                ay + g * (t.offset.1 - ay) + e * self.pan.1,
            ),
            scale: t.scale * g,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Step {
    id: AnimationId,
    map: Map,
    /// Final progress once the step has ended (1 finished, 0 returned, or
    /// its share when cancelled); `None` while running.
    done: Option<f64>,
}

/// A page-to-view transform with immediate and eased navigation.
///
/// Call [Viewport::advance] with the view's `now` before reading
/// [Viewport::transform] (once per frame, and before each input's hit test,
/// so hits use the transform displayed at the input's own time). Times that
/// go backwards count as the latest time seen.
#[derive(Debug, Clone)]
pub struct Viewport {
    settled: Transform,
    steps: Vec<Step>,
    progress: Track<f64>,
    now: Duration,
    /// Completions produced inside an immediate request, reported by the
    /// next [Viewport::advance] or [Viewport::stop].
    pending: Vec<Completion>,
}

fn finite(p: Point) -> bool {
    p.0.is_finite() && p.1.is_finite()
}

fn valid(t: Transform) -> bool {
    finite(t.offset) && t.scale.is_finite() && t.scale > 0.
}

impl Viewport {
    /// A viewport settled at `transform`, with nothing animating.
    pub fn new(transform: Transform) -> Self {
        Viewport {
            settled: transform,
            steps: Vec::new(),
            progress: Track::new(0.),
            now: Duration::ZERO,
            pending: Vec::new(),
        }
    }

    fn clock(&mut self, now: Duration) -> Duration {
        self.now = self.now.max(now);
        self.now
    }

    /// Progress of a step at `t`.
    fn e(&self, s: &Step, t: Duration) -> f64 {
        s.done
            .or_else(|| self.progress.share_of(s.id, t))
            .unwrap_or(1.)
    }

    /// The displayed transform at the latest `now` seen.
    pub fn transform(&self) -> Transform {
        self.transform_at(self.now)
    }

    /// The displayed transform at `t`, read-only (nothing is folded).
    pub fn transform_at(&self, t: Duration) -> Transform {
        self.steps
            .iter()
            .fold(self.settled, |acc, s| s.map.apply(self.e(s, t), acc))
    }

    /// Where the viewport comes to rest if nothing else is added.
    pub fn target(&self) -> Transform {
        self.steps.iter().fold(self.settled, |acc, s| {
            let e = s
                .done
                .or_else(|| self.progress.heading_of(s.id))
                .unwrap_or(1.);
            s.map.apply(e, acc)
        })
    }

    /// The settled transform: every step that has finished and been folded.
    pub fn settled(&self) -> Transform {
        self.settled
    }

    /// No step is running: no further frames are needed for navigation.
    pub fn is_settled(&self) -> bool {
        self.steps.is_empty()
    }

    /// Take the completions of immediate steps now, rather than from the
    /// next [Viewport::advance]: an immediate step is folded at once (the
    /// viewport is settled and asks for no frame), so a caller that counts
    /// completions reports it at the request itself. Each completion is
    /// still reported once.
    pub fn take_unreported(&mut self) -> Vec<Completion> {
        std::mem::take(&mut self.pending)
    }

    /// Steps not yet folded (running, or finished behind a running one).
    pub fn active(&self) -> usize {
        self.steps.len()
    }

    /// Steps the viewport has room for without allocating; zero once settled.
    pub fn capacity(&self) -> usize {
        self.steps.capacity()
    }

    /// The end of the last running step, if any.
    pub fn finishes_at(&self) -> Option<Duration> {
        self.progress.finishes_at()
    }

    /// Map a view point to the page under the displayed transform.
    pub fn to_page(&self, v: Point) -> Point {
        self.transform().to_page(v)
    }

    /// Map a page point to the view under the displayed transform.
    pub fn to_view(&self, p: Point) -> Point {
        self.transform().to_view(p)
    }

    /// The page rectangle visible in `view` (view units) under the displayed
    /// transform. A view draws only what intersects it.
    pub fn visible(&self, view: Rect) -> Rect {
        let t = self.transform();
        let Point(x, y) = t.to_page(Point(view.0, view.1));
        Rect(x, y, view.2 / t.scale, view.3 / t.scale)
    }

    fn push(&mut self, map: Map, now: Duration, duration: Duration, easing: Easing) -> AnimationId {
        let now = self.clock(now);
        let id = self.progress.add(1., now, duration, easing);
        self.steps.push(Step {
            id,
            map,
            done: None,
        });
        if duration.is_zero() {
            // Immediate: shown now, folded now if nothing runs before it.
            let done = self.advance(now);
            self.pending = done;
        }
        id
    }

    /// Zoom by `factor` about `anchor` (view units), eased over `duration`.
    /// `None` (and nothing changes) for a factor that is not finite and
    /// positive, or a non-finite anchor; a factor of exactly 1 is a no-op.
    pub fn zoom_easy(
        &mut self,
        factor: f64,
        anchor: Point,
        now: Duration,
        duration: Duration,
        easing: Easing,
    ) -> Option<AnimationId> {
        if !(factor.is_finite() && factor > 0. && factor != 1. && finite(anchor)) {
            return None;
        }
        let map = Map {
            factor,
            anchor,
            pan: Point(0., 0.),
            target: None,
        };
        Some(self.push(map, now, duration, easing))
    }

    /// Zoom by `factor` about `anchor` immediately.
    pub fn zoom_by(&mut self, factor: f64, anchor: Point, now: Duration) -> Option<AnimationId> {
        self.zoom_easy(factor, anchor, now, Duration::ZERO, Easing::Linear)
    }

    /// Move the content by `delta` view units, eased. Positive x moves the
    /// content right (as [crate::Event::Pan]).
    pub fn pan_easy(
        &mut self,
        delta: Point,
        now: Duration,
        duration: Duration,
        easing: Easing,
    ) -> Option<AnimationId> {
        if !finite(delta) || delta == Point(0., 0.) {
            return None;
        }
        let map = Map {
            factor: 1.,
            anchor: Point(0., 0.),
            pan: delta,
            target: None,
        };
        Some(self.push(map, now, duration, easing))
    }

    /// Move the content by `delta` view units immediately.
    pub fn pan_by(&mut self, delta: Point, now: Duration) -> Option<AnimationId> {
        self.pan_easy(delta, now, Duration::ZERO, Easing::Linear)
    }

    /// Scroll the document by `delta` view units, eased: positive y shows
    /// more of the document below (the content moves up), as a wheel's
    /// delta and [crate::Event::Scroll]. The same as panning by `-delta`.
    pub fn scroll_easy(
        &mut self,
        delta: Point,
        now: Duration,
        duration: Duration,
        easing: Easing,
    ) -> Option<AnimationId> {
        self.pan_easy(Point(-delta.0, -delta.1), now, duration, easing)
    }

    /// Scroll the document by `delta` view units immediately.
    pub fn scroll_by(&mut self, delta: Point, now: Duration) -> Option<AnimationId> {
        self.scroll_easy(delta, now, Duration::ZERO, Easing::Linear)
    }

    /// Inertial pan: continue a released drag at `velocity` (view units per
    /// second), decaying at `rate` (1/s) until the speed is `rest`. The
    /// motion leaves the finger at the release velocity. `None` when the
    /// release is slower than `rest`.
    pub fn fling(
        &mut self,
        velocity: Point,
        rate: f64,
        rest: f64,
        now: Duration,
    ) -> Option<AnimationId> {
        let f = Fling::new(velocity, rate, rest)?;
        self.pan_easy(f.delta, now, f.duration, f.easing)
    }

    /// Head for an absolute `target`: freeze whatever is running where it is
    /// displayed at `now`, then move from there to `target` over `duration`.
    /// The zoom part runs about the one view point that both transforms map
    /// alike when there is one (so a pure zoom keeps that point still), the
    /// rest is a straight pan. It lands exactly on `target`.
    pub fn animate_to(
        &mut self,
        target: Transform,
        now: Duration,
        duration: Duration,
        easing: Easing,
    ) -> Option<AnimationId> {
        if !valid(target) {
            return None;
        }
        let now = self.clock(now);
        self.stop(now);
        let from = self.transform();
        if from == target {
            return None;
        }
        // target = g * from + c in view units (per axis).
        let g = target.scale / from.scale;
        if !(g.is_finite() && g > 0.) {
            return None;
        }
        let c = Point(
            target.offset.0 - g * from.offset.0,
            target.offset.1 - g * from.offset.1,
        );
        // Zoom about the fixed point c / (1 - g) when it is a sensible view
        // point; otherwise about the view origin plus a pan for the rest.
        let fixed = Point(c.0 / (1. - g), c.1 / (1. - g));
        let anchor = if g != 1. && finite(fixed) && fixed.0.abs().max(fixed.1.abs()) < 1e6 {
            fixed
        } else {
            Point(0., 0.)
        };
        let pan = Point(c.0 - (1. - g) * anchor.0, c.1 - (1. - g) * anchor.1);
        let map = Map {
            factor: g,
            anchor,
            pan,
            target: Some(target),
        };
        Some(self.push(map, now, duration, easing))
    }

    /// Jump to `target` immediately (cancelling anything running).
    pub fn set(&mut self, target: Transform, now: Duration) -> Option<AnimationId> {
        self.animate_to(target, now, Duration::ZERO, Easing::Linear)
    }

    /// Absolute zoom: reach `scale` keeping the page point displayed at
    /// `anchor` (view units) where it is, from the displayed state.
    pub fn zoom_to_easy(
        &mut self,
        scale: f64,
        anchor: Point,
        now: Duration,
        duration: Duration,
        easing: Easing,
    ) -> Option<AnimationId> {
        if !(scale.is_finite() && scale > 0. && finite(anchor)) {
            return None;
        }
        let now = self.clock(now);
        let from = self.transform_at(now);
        let p = from.to_page(anchor);
        let target = Transform {
            offset: Point(anchor.0 - scale * p.0, anchor.1 - scale * p.1),
            scale,
        };
        self.animate_to(target, now, duration, easing)
    }

    /// Absolute scroll: bring page point `page` to view point `at`, keeping
    /// the displayed scale.
    pub fn scroll_to_easy(
        &mut self,
        page: Point,
        at: Point,
        now: Duration,
        duration: Duration,
        easing: Easing,
    ) -> Option<AnimationId> {
        if !(finite(page) && finite(at)) {
            return None;
        }
        let now = self.clock(now);
        let scale = self.transform_at(now).scale;
        let target = Transform {
            offset: Point(at.0 - scale * page.0, at.1 - scale * page.1),
            scale,
        };
        self.animate_to(target, now, duration, easing)
    }

    /// Freeze every running step where it is displayed at `now` (a finger
    /// catching an inertial pan). Returns the completions, each once.
    pub fn stop(&mut self, now: Duration) -> Vec<Completion> {
        let mut done = self.advance(now);
        let now = self.now;
        for s in &mut self.steps {
            if s.done.is_none() {
                s.done = Some(self.progress.share_of(s.id, now).unwrap_or(1.));
            }
        }
        done.extend(self.progress.cancel_all(now));
        self.fold();
        done
    }

    /// Move to `now`: steps that have ended stop running, finished steps fold
    /// into the settled transform in input order, and storage is released.
    /// Each completion is reported once.
    pub fn advance(&mut self, now: Duration) -> Vec<Completion> {
        let now = self.clock(now);
        let mut done = std::mem::take(&mut self.pending);
        let fresh = self.progress.advance(now);
        for c in &fresh {
            if let Some(s) = self.steps.iter_mut().find(|s| s.id == c.id) {
                s.done = Some(match c.outcome {
                    Outcome::Finished => 1.,
                    Outcome::Returned => 0.,
                    // Cancelled only through `stop`, which records the share.
                    Outcome::Cancelled => s.done.unwrap_or(1.),
                });
            }
        }
        done.extend(fresh);
        self.fold();
        if done.is_empty() {
            done = Vec::new();
        }
        done
    }

    fn fold(&mut self) {
        let n = self.steps.iter().take_while(|s| s.done.is_some()).count();
        if n == 0 {
            return;
        }
        for s in self.steps.drain(..n) {
            self.settled = s.map.apply(s.done.unwrap_or(1.), self.settled);
        }
        if self.steps.is_empty() {
            self.steps = Vec::new();
        } else if self.steps.capacity() > 4 * self.steps.len().max(4) {
            self.steps.shrink_to(2 * self.steps.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    type Action<'a> = &'a dyn Fn(&mut Viewport, Duration);
    type Input<'a> = (Duration, Action<'a>);
    type Owned = Box<dyn Fn(&mut Viewport, Duration)>;

    const START: Transform = Transform {
        offset: Point(24., 24.),
        scale: 1.,
    };
    const CURSOR: Point = Point(300., 200.);
    const EASE: Easing = Easing::EaseOut;

    fn close(a: Point, b: Point, tol: f64) -> bool {
        (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol
    }

    fn frames(hz: u64, until: Duration) -> Vec<Duration> {
        (0..)
            .map(|i| Duration::from_nanos(i * 1_000_000_000 / hz))
            .take_while(|t| *t <= until)
            .collect()
    }

    /// Run `inputs` (time, action) on a host delivering `frames`: inputs
    /// arrive with their own times before the first frame at or after them.
    /// Returns the transform at every frame, the frame that first showed
    /// the viewport at rest, and the rest time itself: the latest
    /// completion time reported by that frame's `advance`.
    fn run(
        inputs: &[Input<'_>],
        frames: &[Duration],
        mut each: impl FnMut(&Viewport, Duration),
    ) -> Run {
        let mut v = Viewport::new(START);
        let mut next = 0;
        let mut out = Vec::new();
        let mut settled_at = None;
        let mut rested_at = None;
        for &now in frames {
            while next < inputs.len() && inputs[next].0 <= now {
                (inputs[next].1)(&mut v, inputs[next].0);
                next += 1;
            }
            let done = v.advance(now);
            each(&v, now);
            out.push((now, v.transform()));
            if next == inputs.len() && v.is_settled() && settled_at.is_none() {
                settled_at = Some(now);
                rested_at = done.iter().map(|c| c.at).max();
            }
        }
        (v, out, settled_at, rested_at)
    }

    type Run = (
        Viewport,
        Vec<(Duration, Transform)>,
        Option<Duration>,
        Option<Duration>,
    );

    fn five_zooms() -> Vec<Input<'static>> {
        (0..5)
            .map(|i| {
                let f: Action<'static> = &|v, t| {
                    v.zoom_easy(1.1, CURSOR, t, ms(200), EASE);
                };
                (ms(50 * i), f)
            })
            .collect()
    }

    #[test]
    fn five_ten_percent_zooms_reach_161_051_with_the_cursor_point_fixed() {
        let doc = START.to_page(CURSOR);
        let product = 1.1 * 1.1 * 1.1 * 1.1 * 1.1;
        let mut shared: Vec<Vec<(Duration, Transform)>> = Vec::new();
        for hz in [30, 60, 120, 144] {
            let inputs = five_zooms();
            let (v, out, at, rested) = run(&inputs, &frames(hz, ms(600)), |v, _| {
                // The anchor invariant holds at every sample.
                assert!(close(v.to_page(CURSOR), doc, 1e-9), "{hz} Hz");
            });
            assert_eq!(v.transform().scale, product, "{hz} Hz");
            assert!((v.transform().scale - 1.61051).abs() < 1e-15);
            assert!(close(v.to_page(CURSOR), doc, 1e-12));
            assert_eq!(v.capacity(), 0, "storage released");
            let first = *frames(hz, ms(600)).iter().find(|f| **f >= ms(400)).unwrap();
            assert_eq!(
                at,
                Some(first),
                "{hz} Hz settles on the first frame at 400 ms"
            );
            assert_eq!(rested, Some(ms(400)), "{hz} Hz rests at exactly 400 ms");
            shared.push(out);
        }
        // Frame-rate independent: 30 and 120 Hz share instants (every 4th).
        for (t, x) in &shared[0] {
            let y = shared[2].iter().find(|(u, _)| u == t).unwrap().1;
            assert_eq!(*x, y, "at {t:?}");
        }
    }

    #[test]
    fn immediate_zooms_are_exact_and_fold_at_once() {
        let mut v = Viewport::new(START);
        for i in 0..5 {
            v.zoom_by(1.1, CURSOR, ms(i));
            assert!(v.is_settled());
        }
        assert_eq!(v.transform().scale, 1.1 * 1.1 * 1.1 * 1.1 * 1.1);
        assert!(close(v.to_page(CURSOR), START.to_page(CURSOR), 1e-12));
        assert_eq!(v.capacity(), 0);
        // Their completions are reported once, by the next advance.
        let done = v.advance(ms(10));
        assert_eq!(done.len(), 5);
        assert!(done.iter().all(|c| c.outcome == Outcome::Finished));
        assert!(v.advance(ms(20)).is_empty());
    }

    #[test]
    fn immediate_completions_can_be_taken_at_the_request() {
        let mut v = Viewport::new(START);
        v.zoom_by(1.1, CURSOR, ms(0));
        let done = v.take_unreported();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].outcome, Outcome::Finished);
        assert!(v.take_unreported().is_empty());
        assert!(v.advance(ms(10)).is_empty(), "reported once");
    }

    /// Continuous input: a pinch-like stream of fractional factors and
    /// moving anchors every 7 ms for 0.5 s, each eased over 200 ms.
    #[test]
    fn continuous_input_settles_200_ms_after_the_last_sample_at_any_rate() {
        let samples: Vec<(Duration, f64, Point)> = (0..72u64)
            .map(|i| {
                let t = Duration::from_micros(7_000 * i + 300);
                let f = 1. + 0.013 * ((i as f64) * 0.37).sin();
                (t, f, Point(200. + i as f64 * 1.5, 180. - i as f64 * 0.75))
            })
            .collect();
        let last = samples.last().unwrap().0;
        // The same requests applied immediately, in order: the end state.
        let mut exact = Viewport::new(START);
        for (t, f, a) in &samples {
            exact.zoom_by(*f, *a, *t);
        }
        let mut late: Vec<Duration> = [0, 16, 35, 49, 66, 349, 366, 381, 399, 416, 433]
            .map(ms)
            .to_vec();
        late.extend((27..120).map(|i| Duration::from_nanos(i * 1_000_000_000 / 60)));
        let mut results = Vec::new();
        for schedule in [
            frames(30, ms(1500)),
            frames(60, ms(1500)),
            frames(90, ms(1500)),
            frames(120, ms(1500)),
            frames(144, ms(1500)),
            frames(240, ms(1500)),
            late,
        ] {
            let inputs: Vec<(Duration, Owned)> = samples
                .iter()
                .map(|&(t, f, a)| {
                    let b: Owned = Box::new(move |v, t| {
                        v.zoom_easy(f, a, t, ms(200), Easing::EaseOut);
                    });
                    (t, b)
                })
                .collect();
            let refs: Vec<Input<'_>> = inputs.iter().map(|(t, b)| (*t, b.as_ref())).collect();
            let mut finish = None;
            let (v, out, at, rested) = run(&refs, &schedule, |v, _| {
                if let Some(f) = v.finishes_at() {
                    finish = Some(f);
                }
            });
            assert_eq!(
                finish,
                Some(last + ms(200)),
                "settles 200 ms after the last sample"
            );
            // The completion time is exactly 200 ms after the last sample;
            // the first frame at or after it is the one that shows it.
            assert_eq!(rested, Some(last + ms(200)), "rest time");
            let first = *schedule.iter().find(|f| **f >= last + ms(200)).unwrap();
            assert_eq!(at, Some(first));
            // At rest it equals the immediate, in-order application exactly.
            assert_eq!(v.transform(), exact.transform());
            results.push(out);
        }
        // Every schedule presents the same transform at the same instant.
        for (t, x) in &results[0] {
            for other in &results[1..] {
                if let Some((_, y)) = other.iter().find(|(u, _)| u == t) {
                    assert_eq!(x, y, "at {t:?}");
                }
            }
        }
    }

    #[test]
    fn changing_anchors_apply_each_zoom_about_its_own_anchor_in_order() {
        let (a, b) = (Point(100., 100.), Point(500., 300.));
        let mut v = Viewport::new(START);
        v.zoom_easy(2., a, ms(0), ms(200), EASE);
        v.zoom_easy(0.75, b, ms(100), ms(200), EASE);
        // Mid-flight: exactly the composition of the partial zooms in order.
        v.advance(ms(150));
        let ea = EASE.at(0.75);
        let eb = EASE.at(0.25);
        let mut want = Viewport::new(START);
        want.zoom_by(2f64.powf(ea), a, ms(0));
        want.zoom_by(0.75f64.powf(eb), b, ms(0));
        assert!(close(v.transform().offset, want.transform().offset, 1e-9));
        assert!((v.transform().scale - want.transform().scale).abs() < 1e-12);
        v.advance(ms(300));
        let mut seq = Viewport::new(START);
        seq.zoom_by(2., a, ms(0));
        seq.zoom_by(0.75, b, ms(0));
        assert_eq!(v.transform(), seq.transform());
        // Order matters: the other order lands elsewhere.
        let mut other = Viewport::new(START);
        other.zoom_by(0.75, b, ms(0));
        other.zoom_by(2., a, ms(0));
        assert_ne!(other.transform().offset, seq.transform().offset);
        assert_eq!(v.capacity(), 0);
    }

    #[test]
    fn reversing_direction_returns_with_the_anchor_fixed() {
        let doc = START.to_page(CURSOR);
        let mut v = Viewport::new(START);
        for i in 0..3 {
            v.zoom_easy(1.1, CURSOR, ms(40 * i), ms(200), EASE);
        }
        for i in 3..6 {
            v.zoom_easy(1. / 1.1, CURSOR, ms(40 * i), ms(200), EASE);
        }
        let mut peak: f64 = 0.;
        for f in 0..=60 {
            v.advance(ms(10 * f));
            peak = peak.max(v.transform().scale);
            assert!(close(v.to_page(CURSOR), doc, 1e-9), "at {f}");
        }
        assert!(peak > 1.1, "it zoomed in before coming back");
        assert!((v.transform().scale - 1.).abs() < 1e-12);
        assert!(v.is_settled());
    }

    #[test]
    fn scrolling_adds_displacement_also_while_zoomed() {
        let mut v = Viewport::new(START);
        v.zoom_by(2., Point(0., 0.), ms(0));
        // Two overlapping eased scrolls of 100 and 60 view units down.
        v.scroll_easy(Point(0., 100.), ms(0), ms(200), EASE);
        v.scroll_easy(Point(0., 60.), ms(50), ms(200), Easing::Linear);
        v.advance(ms(100));
        let want = 48. - 100. * EASE.at(0.5) - 60. * 0.25;
        assert!((v.transform().offset.1 - want).abs() < 1e-12);
        v.advance(ms(250));
        assert_eq!(v.transform().offset, Point(48., 48. - 160.));
        assert_eq!(v.transform().scale, 2.);
        // 160 view units at 200% is 80 page units (the top edge was at
        // page y = -24 after the zoom).
        assert_eq!(v.to_page(Point(0., 0.)).1, -24. + 80.);
        // A scroll while a zoom runs: its displacement adds in view units on
        // top of the zoom about its anchor.
        let mut z = Viewport::new(START);
        z.zoom_easy(1.5, CURSOR, ms(0), ms(200), EASE);
        z.pan_easy(Point(30., -20.), ms(50), ms(100), Easing::Linear);
        z.advance(ms(100));
        let mut want = Viewport::new(START);
        want.zoom_by(1.5f64.powf(EASE.at(0.5)), CURSOR, ms(0));
        want.pan_by(Point(15., -10.), ms(0));
        assert!(close(z.transform().offset, want.transform().offset, 1e-9));
    }

    #[test]
    fn absolute_destinations_retarget_from_the_displayed_state() {
        let mut v = Viewport::new(START);
        v.zoom_easy(3., CURSOR, ms(0), ms(400), EASE);
        v.scroll_easy(Point(0., 200.), ms(0), ms(400), EASE);
        v.advance(ms(120));
        let shown = v.transform();
        let target = Transform {
            offset: Point(-10., 5.),
            scale: 0.8,
        };
        v.animate_to(target, ms(120), ms(200), Easing::EaseInOut);
        assert_eq!(v.transform_at(ms(120)), shown, "no jump");
        assert_eq!(v.target(), target);
        v.advance(ms(200));
        let mid = v.transform();
        assert!(mid.scale < shown.scale && mid.scale > target.scale);
        v.advance(ms(320));
        assert_eq!(v.transform(), target, "lands exactly");
        assert_eq!(v.capacity(), 0);
        // Absolute zoom about an anchor keeps that page point there.
        let p = v.to_page(CURSOR);
        v.zoom_to_easy(2.5, CURSOR, ms(400), ms(200), EASE);
        for t in [450, 500, 550, 600] {
            v.advance(ms(t));
            assert!(close(v.to_page(CURSOR), p, 1e-9));
        }
        assert_eq!(v.transform().scale, 2.5);
        // Absolute scroll keeps the scale.
        v.scroll_to_easy(Point(0., 0.), Point(24., 24.), ms(600), ms(200), EASE);
        v.advance(ms(800));
        assert_eq!(v.transform().scale, 2.5);
        assert_eq!(v.to_view(Point(0., 0.)), Point(24., 24.));
    }

    #[test]
    fn a_catch_freezes_a_fling_where_it_is_shown() {
        let mut v = Viewport::new(START);
        let id = v.fling(Point(0., -1200.), 5., 20., ms(0)).unwrap();
        // Leaves at the release velocity.
        let h = ms(1);
        v.advance(h);
        let dy = v.transform().offset.1 - 24.;
        assert!((dy / 0.001 + 1200.).abs() < 15., "{dy}");
        v.advance(ms(150));
        let shown = v.transform();
        let done = v.stop(ms(150));
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].id, id);
        assert_eq!(done[0].outcome, Outcome::Cancelled);
        assert_eq!(v.transform(), shown, "no jump");
        assert!(v.is_settled());
        v.advance(ms(2000));
        assert_eq!(v.transform(), shown, "stays");
        assert!(v.fling(Point(1., 0.), 5., 20., ms(2000)).is_none());
    }

    #[test]
    fn invalid_requests_change_nothing() {
        let mut v = Viewport::new(START);
        assert!(v.zoom_by(f64::NAN, CURSOR, ms(0)).is_none());
        assert!(v.zoom_by(0., CURSOR, ms(0)).is_none());
        assert!(v.zoom_by(-1., CURSOR, ms(0)).is_none());
        assert!(v.zoom_by(1., CURSOR, ms(0)).is_none());
        assert!(v.zoom_by(2., Point(f64::INFINITY, 0.), ms(0)).is_none());
        assert!(v.pan_by(Point(f64::NAN, 0.), ms(0)).is_none());
        assert!(v
            .set(
                Transform {
                    offset: Point(0., 0.),
                    scale: 0.
                },
                ms(0)
            )
            .is_none());
        assert_eq!(v.transform(), START);
    }

    #[test]
    fn visible_region_follows_the_displayed_transform() {
        let mut v = Viewport::new(Transform {
            offset: Point(0., 0.),
            scale: 1.,
        });
        v.zoom_by(4., Point(0., 0.), ms(0));
        v.scroll_by(Point(400., 800.), ms(0));
        assert_eq!(
            v.visible(Rect(0., 0., 800., 600.)),
            Rect(100., 200., 200., 150.)
        );
    }
}
