//! The capture rule every host shares (a window, a web page, an embedded
//! control). The core crate only defines [Reply::capture]; this module is the
//! host-side bookkeeping that acts on it, kept here so it is tested once.

use crate::{
    dispatch, Event, PointerId, PointerKind, PointerPhase, PointerSample, Reply, VelocityTracker,
    View,
};
use stavro_graphics::{Point, Rect};
use std::time::Duration;

/// Movement in view units below which an unclaimed contact still counts as
/// a tap (a click) when it lifts.
pub const TAP_SLOP: f64 = 4.;

#[derive(Debug, Clone)]
struct Track {
    id: PointerId,
    kind: PointerKind,
    claimed: bool,
    start: Point,
    last: Point,
    moved: bool,
    /// Pan velocity of an unclaimed single contact, from its timestamps.
    velocity: VelocityTracker,
    /// Shared the screen with another contact: once alone again it neither
    /// taps, pans nor flings.
    pinched: bool,
}

/// The capture rule every host shares.
///
/// - A contact that goes down outside the drawing `bounds` is ignored.
/// - The view sees the down. If its reply sets [Reply::capture], the view has
///   claimed the contact: every later sample of that contact reaches the
///   view, inside the bounds or not, until up or cancel. The host must keep
///   native capture for it (`setPointerCapture`, the OS's implicit grab).
/// - An unclaimed contact keeps the host's ordinary behaviour: a single
///   contact that lifts within [TAP_SLOP] of where it went down, inside the
///   bounds, is an [Event::Click]; a single dragged contact pans
///   ([Event::Pan]) and, when it lifts, ends the pan with its release
///   velocity ([Event::PanEnd], from a [VelocityTracker] over the sample
///   timestamps). Two unclaimed contacts pinch: each move pans by the
///   midpoint's movement and zooms about the new midpoint by the change in
///   their distance ([Event::Zoom]); one of them lifting ends the pinch
///   (the other does not start panning). Further samples of an unclaimed
///   contact are not sent to the view. A host whose native gestures already do this (UIKit
///   recognizers) can turn the fallback off.
/// - [PointerRouter::cancel_all] cancels every claimed contact (focus loss,
///   the window hidden) so no stroke is left open.
/// - Moves of a contact the router never saw go down (hover) are dropped.
#[derive(Debug, Clone)]
pub struct PointerRouter {
    bounds: Rect,
    fallback: bool,
    active: Vec<Track>,
}

impl PointerRouter {
    /// A router for a drawing area, with the tap and pan fallback on.
    pub fn new(bounds: Rect) -> Self {
        Self {
            bounds,
            fallback: true,
            active: Vec::new(),
        }
    }

    /// Turn the tap-to-click and drag-to-pan fallback on or off.
    pub fn with_fallback(mut self, on: bool) -> Self {
        self.fallback = on;
        self
    }

    /// The drawing area in view coordinates. Claimed contacts are not
    /// affected by a change.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    /// The bounds set last.
    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Contacts currently down.
    pub fn active(&self) -> usize {
        self.active.len()
    }

    /// True if `id` is down and claimed by the view.
    pub fn is_claimed(&self, id: PointerId) -> bool {
        self.active.iter().any(|t| t.id == id && t.claimed)
    }

    /// Route one native sample, dispatched at `now`.
    pub fn route(&mut self, view: &mut dyn View, sample: PointerSample, now: Duration) -> Reply {
        let finite = sample.at.0.is_finite() && sample.at.1.is_finite();
        let index = self.active.iter().position(|t| t.id == sample.id);
        match (sample.phase, index) {
            (PointerPhase::Down, existing) => {
                if let Some(i) = existing {
                    // A down for a contact we think is still down: the up was
                    // lost. Close the old one first.
                    let old = self.active.remove(i);
                    if old.claimed {
                        let mut cancel = sample;
                        cancel.phase = PointerPhase::Cancel;
                        cancel.at = old.last;
                        dispatch(view, Event::Pointer(cancel), now);
                    }
                }
                if !finite || !self.bounds.contains(sample.at) {
                    return Reply::default();
                }
                let reply = dispatch(view, Event::Pointer(sample), now);
                let mut velocity = VelocityTracker::new();
                velocity.push(sample.at, now);
                self.active.push(Track {
                    id: sample.id,
                    kind: sample.kind,
                    claimed: reply.capture,
                    start: sample.at,
                    last: sample.at,
                    moved: false,
                    velocity,
                    pinched: false,
                });
                if self.active.len() > 1 {
                    // A contact that ever shared the screen is part of a
                    // gesture (a pinch, or a second finger on a stroke): it
                    // no longer taps, pans alone or flings.
                    for t in self.active.iter_mut().filter(|t| !t.claimed) {
                        t.moved = true;
                        t.pinched = true;
                    }
                }
                reply
            }
            (_, None) => Reply::default(),
            (phase, Some(i)) => {
                if !finite {
                    return Reply::default();
                }
                let ends = matches!(phase, PointerPhase::Up | PointerPhase::Cancel);
                let track = if ends {
                    self.active.remove(i)
                } else {
                    self.active[i].clone()
                };
                if track.claimed {
                    if !ends {
                        self.active[i].last = sample.at;
                    }
                    return dispatch(view, Event::Pointer(sample), now);
                }
                self.unclaimed(view, track, i, sample, now)
            }
        }
    }

    fn unclaimed(
        &mut self,
        view: &mut dyn View,
        track: Track,
        i: usize,
        sample: PointerSample,
        now: Duration,
    ) -> Reply {
        let others: Vec<usize> = (0..self.active.len())
            .filter(|&j| self.active[j].id != track.id)
            .collect();
        let single = others.is_empty();
        let far = {
            let (dx, dy) = (sample.at.0 - track.start.0, sample.at.1 - track.start.1);
            dx.hypot(dy) > TAP_SLOP
        };
        match sample.phase {
            PointerPhase::Move => {
                let moved = track.moved || far;
                // The partner of a two-finger pinch: the one other
                // unclaimed contact.
                let partner = match others[..] {
                    [j] if !self.active[j].claimed => Some(self.active[j].last),
                    _ => None,
                };
                let t = &mut self.active[i];
                t.moved = moved;
                let delta = Point(sample.at.0 - t.last.0, sample.at.1 - t.last.1);
                let before = t.last;
                t.last = sample.at;
                t.velocity.push(sample.at, now);
                if !self.fallback || delta == Point(0., 0.) {
                    return Reply::default();
                }
                if let Some(q) = partner {
                    return pinch(view, before, sample.at, q, now);
                }
                if moved && single && !track.pinched {
                    dispatch(view, Event::Pan { delta }, now)
                } else {
                    Reply::default()
                }
            }
            PointerPhase::Up => {
                let tap = !(track.moved || far || track.pinched) && self.bounds.contains(sample.at);
                if self.fallback && tap && single {
                    dispatch(view, Event::Click(sample.at), now)
                } else if self.fallback && single && !track.pinched && (track.moved || far) {
                    let mut v = track.velocity;
                    v.push(sample.at, now);
                    dispatch(
                        view,
                        Event::PanEnd {
                            velocity: v.velocity(),
                        },
                        now,
                    )
                } else {
                    Reply::default()
                }
            }
            _ => Reply::default(),
        }
    }

    /// Cancel every contact (focus loss, window hidden). Claimed contacts
    /// get a [PointerPhase::Cancel] at their last position; unclaimed ones
    /// are forgotten without a click. Returns the merged reply.
    pub fn cancel_all(&mut self, view: &mut dyn View, now: Duration) -> Reply {
        let mut merged = Reply::default();
        for t in std::mem::take(&mut self.active) {
            if t.claimed {
                let s = PointerSample::new(t.id, t.kind, PointerPhase::Cancel, t.last);
                merged = merged.merge(dispatch(view, Event::Pointer(s), now));
            }
        }
        merged
    }
}

/// One finger of a pinch moved from `from` to `to` while the other stays
/// at `other`: pan by the midpoint's movement, then zoom about the new
/// midpoint by the ratio of the distances.
fn pinch(view: &mut dyn View, from: Point, to: Point, other: Point, now: Duration) -> Reply {
    let mid = |a: Point| Point((a.0 + other.0) / 2., (a.1 + other.1) / 2.);
    let dist = |a: Point| (a.0 - other.0).hypot(a.1 - other.1);
    let (m0, m1) = (mid(from), mid(to));
    let mut reply = Reply::default();
    let delta = Point(m1.0 - m0.0, m1.1 - m0.1);
    if delta != Point(0., 0.) {
        reply = reply.merge(dispatch(view, Event::Pan { delta }, now));
    }
    let (d0, d1) = (dist(from), dist(to));
    if d0 > 1e-6 && d1 > 1e-6 && d0 != d1 {
        reply = reply.merge(dispatch(
            view,
            Event::Zoom {
                anchor: m1,
                factor: d1 / d0,
            },
            now,
        ));
    }
    reply
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics::Painter;

    #[derive(Default)]
    struct Log {
        claim: bool,
        seen: Vec<String>,
    }
    impl View for Log {
        fn render(&self, _: &mut dyn Painter) {}
        fn on_pointer(&mut self, s: PointerSample, _: Duration) -> Reply {
            self.seen
                .push(format!("{:?} {:?} {} {}", s.id.0, s.phase, s.at.0, s.at.1));
            Reply {
                handled: self.claim,
                capture: self.claim,
                ..Reply::default()
            }
        }
        fn on_click(&mut self, at: Point, _: Duration) -> Reply {
            self.seen.push(format!("click {} {}", at.0, at.1));
            Reply::default()
        }
        fn on_pan(&mut self, d: Point, _: Duration) -> Reply {
            self.seen.push(format!("pan {} {}", d.0, d.1));
            Reply::default()
        }
        fn on_pan_end(&mut self, v: Point, _: Duration) -> Reply {
            self.seen
                .push(format!("panend {} {}", v.0.round(), v.1.round()));
            Reply::default()
        }
        fn on_zoom(&mut self, at: Point, f: f64, _: Duration) -> Reply {
            self.seen.push(format!("zoom {} {} {}", at.0, at.1, f));
            Reply::default()
        }
    }

    fn s(id: u64, phase: PointerPhase, x: f64, y: f64) -> PointerSample {
        PointerSample::new(PointerId(id), PointerKind::Mouse, phase, Point(x, y))
    }
    const T: Duration = Duration::ZERO;

    #[test]
    fn a_claimed_contact_is_followed_outside_the_bounds_and_back() {
        let mut r = PointerRouter::new(Rect(0., 0., 100., 100.));
        let mut v = Log {
            claim: true,
            ..Log::default()
        };
        r.route(&mut v, s(1, PointerPhase::Down, 50., 50.), T);
        assert!(r.is_claimed(PointerId(1)));
        r.route(&mut v, s(1, PointerPhase::Move, 150., 50.), T);
        r.route(&mut v, s(1, PointerPhase::Move, 60., 50.), T);
        r.route(&mut v, s(1, PointerPhase::Up, 200., 50.), T);
        r.route(&mut v, s(1, PointerPhase::Move, 70., 50.), T);
        assert_eq!(
            v.seen,
            [
                "1 Down 50 50",
                "1 Move 150 50",
                "1 Move 60 50",
                "1 Up 200 50"
            ]
        );
        assert_eq!(r.active(), 0);
    }

    #[test]
    fn an_unclaimed_contact_falls_back_to_click_and_pan() {
        let mut r = PointerRouter::new(Rect(0., 0., 100., 100.));
        let mut v = Log::default();
        r.route(&mut v, s(1, PointerPhase::Down, 10., 10.), T);
        r.route(&mut v, s(1, PointerPhase::Move, 12., 10.), T);
        r.route(&mut v, s(1, PointerPhase::Up, 12., 11.), T);
        r.route(&mut v, s(2, PointerPhase::Down, 10., 10.), T);
        r.route(&mut v, s(2, PointerPhase::Move, 20., 10.), T);
        r.route(&mut v, s(2, PointerPhase::Move, 25., 12.), T);
        r.route(&mut v, s(2, PointerPhase::Up, 25., 12.), T);
        // Down outside the bounds is never seen.
        r.route(&mut v, s(3, PointerPhase::Down, 110., 10.), T);
        r.route(&mut v, s(3, PointerPhase::Up, 110., 10.), T);
        assert_eq!(
            v.seen,
            [
                "1 Down 10 10",
                "click 12 11",
                "2 Down 10 10",
                "pan 10 0",
                "pan 5 2",
                "panend 0 0"
            ]
        );
    }

    fn at(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_released_pan_carries_its_velocity() {
        let mut r = PointerRouter::new(Rect(0., 0., 400., 400.));
        let mut v = Log::default();
        r.route(&mut v, s(1, PointerPhase::Down, 100., 100.), at(0));
        for i in 1..=5u32 {
            let x = 100. + 10. * f64::from(i);
            r.route(
                &mut v,
                s(1, PointerPhase::Move, x, 100.),
                at(u64::from(i) * 10),
            );
        }
        r.route(&mut v, s(1, PointerPhase::Up, 160., 100.), at(60));
        assert_eq!(v.seen.last().unwrap(), "panend 1000 0", "{:?}", v.seen);
    }

    #[test]
    fn two_unclaimed_contacts_pinch_about_their_midpoint() {
        let mut r = PointerRouter::new(Rect(0., 0., 400., 400.));
        let mut v = Log::default();
        r.route(&mut v, s(1, PointerPhase::Down, 100., 100.), at(0));
        r.route(&mut v, s(2, PointerPhase::Down, 200., 100.), at(5));
        // Finger 2 moves out: distance 100 -> 150, midpoint 150 -> 175.
        r.route(&mut v, s(2, PointerPhase::Move, 250., 100.), at(10));
        // Finger 1 moves in step: distance 150 -> 160, midpoint 175 -> 180.
        r.route(&mut v, s(1, PointerPhase::Move, 110., 100.), at(20));
        r.route(&mut v, s(2, PointerPhase::Up, 250., 100.), at(30));
        // The remaining finger neither taps nor flings.
        r.route(&mut v, s(1, PointerPhase::Move, 112., 100.), at(40));
        r.route(&mut v, s(1, PointerPhase::Up, 112., 100.), at(50));
        assert_eq!(
            v.seen,
            [
                "1 Down 100 100",
                "2 Down 200 100",
                "pan 25 0",
                "zoom 175 100 1.5",
                "pan 5 0",
                "zoom 180 100 0.9333333333333333",
            ],
        );
    }

    #[test]
    fn focus_loss_cancels_claimed_contacts_at_their_last_point() {
        let mut r = PointerRouter::new(Rect(0., 0., 100., 100.));
        let mut v = Log {
            claim: true,
            ..Log::default()
        };
        r.route(&mut v, s(4, PointerPhase::Down, 5., 5.), T);
        r.route(&mut v, s(4, PointerPhase::Move, 7., 8.), T);
        r.cancel_all(&mut v, T);
        r.route(&mut v, s(4, PointerPhase::Move, 9., 9.), T);
        assert_eq!(v.seen, ["4 Down 5 5", "4 Move 7 8", "4 Cancel 7 8"]);
        assert_eq!(r.active(), 0);
    }
}
