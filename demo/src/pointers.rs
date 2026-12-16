//! The capture rule the demo's hosts share (winit window, web page, FFI
//! engine). The library only defines [Reply::capture]; this module is the
//! host-side bookkeeping that acts on it, kept here so it is tested once.

use stavro_graphics::{
    dispatch, Event, Point, PointerId, PointerKind, PointerPhase, PointerSample, Rect, Reply, View,
};
use std::time::Duration;

/// Movement in view units below which an unclaimed contact still counts as
/// a tap (a click) when it lifts.
pub const TAP_SLOP: f64 = 4.;

#[derive(Debug, Clone, Copy)]
struct Track {
    id: PointerId,
    kind: PointerKind,
    claimed: bool,
    start: Point,
    last: Point,
    moved: bool,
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
///   ([Event::Pan]). Further samples of an unclaimed contact are not sent to
///   the view. A host whose native gestures already do this (UIKit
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
                self.active.push(Track {
                    id: sample.id,
                    kind: sample.kind,
                    claimed: reply.capture,
                    start: sample.at,
                    last: sample.at,
                    moved: false,
                });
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
                    self.active[i]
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
        let single = self.active.iter().all(|t| t.id == track.id);
        let far = {
            let (dx, dy) = (sample.at.0 - track.start.0, sample.at.1 - track.start.1);
            dx.hypot(dy) > TAP_SLOP
        };
        match sample.phase {
            PointerPhase::Move => {
                let moved = track.moved || far;
                let t = &mut self.active[i];
                t.moved = moved;
                let delta = Point(sample.at.0 - t.last.0, sample.at.1 - t.last.1);
                t.last = sample.at;
                if self.fallback && moved && single && delta != Point(0., 0.) {
                    dispatch(view, Event::Pan { delta }, now)
                } else {
                    Reply::default()
                }
            }
            PointerPhase::Up => {
                let tap = !(track.moved || far) && self.bounds.contains(sample.at);
                if self.fallback && tap && single {
                    dispatch(view, Event::Click(sample.at), now)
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
                "pan 5 2"
            ]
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
