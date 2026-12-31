//! Wheel scrolling and inertia for a [Viewport]: which way a scroll goes and
//! how a released drag runs on. The viewport itself only pans and zooms.

use stavro_graphics::anim::{AnimationId, Easing, Fling};
use stavro_graphics::viewport::Viewport;
use stavro_graphics::Point;
use std::time::Duration;

/// Scroll the document by `delta` view units, eased: positive y shows more of
/// the document below (the content moves up), as a wheel's delta. The same as
/// panning by `-delta`.
pub fn scroll_easy(
    viewport: &mut Viewport,
    delta: Point,
    now: Duration,
    duration: Duration,
    easing: Easing,
) -> Option<AnimationId> {
    viewport.pan_easy(Point(-delta.0, -delta.1), now, duration, easing)
}

/// Scroll the document by `delta` view units immediately.
pub fn scroll_by(viewport: &mut Viewport, delta: Point, now: Duration) -> Option<AnimationId> {
    scroll_easy(viewport, delta, now, Duration::ZERO, Easing::Linear)
}

/// Inertial pan: continue a released drag at `velocity` (view units per
/// second), decaying at `rate` (1/s) until the speed is `rest`. The motion
/// leaves the finger at the release velocity. `None` when the release is
/// slower than `rest`.
pub fn fling(
    viewport: &mut Viewport,
    velocity: Point,
    rate: f64,
    rest: f64,
    now: Duration,
) -> Option<AnimationId> {
    let f = Fling::new(velocity, rate, rest)?;
    viewport.pan_easy(f.delta, now, f.duration, f.easing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics::anim::Outcome;
    use stavro_graphics::Transform;

    const START: Transform = Transform {
        offset: Point(24., 24.),
        scale: 1.,
    };

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_scroll_moves_the_content_the_other_way() {
        let mut v = Viewport::new(START);
        scroll_by(&mut v, Point(4., 8.), ms(0));
        assert_eq!(v.transform().offset, Point(20., 16.));
        scroll_easy(&mut v, Point(0., 100.), ms(0), ms(200), Easing::Linear);
        v.advance(ms(100));
        assert_eq!(v.transform().offset, Point(20., -34.));
        v.advance(ms(200));
        assert_eq!(v.transform().offset, Point(20., -84.));
    }

    #[test]
    fn a_catch_freezes_a_fling_where_it_is_shown() {
        let mut v = Viewport::new(START);
        let id = fling(&mut v, Point(0., -1200.), 5., 20., ms(0)).unwrap();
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
        assert!(fling(&mut v, Point(1., 0.), 5., 20., ms(2000)).is_none());
    }
}
