//! Portable pointer input: one sample type for mouse, touch and pen, and a
//! velocity estimate for later gestures. Capture is a [crate::Reply] flag
//! the host acts on with its native mechanism.
//!
//! A host translates every native sample into a [PointerSample] and
//! dispatches it with its own timestamp. Samples the OS coalesced between two
//! frames are dispatched one by one, in order, each with its own time, so the
//! view sees the same sequence whether the host draws after every sample or
//! once per frame. Predicted samples never become [PointerSample]s; a host
//! that has them may offer them through [crate::Event::Predicted].

use crate::Modifiers;
use stavro_graphics::Point;
use std::time::Duration;

/// Identifies one contact (one finger, the pen, the mouse) from its down to
/// its up or cancel. A host may reuse an id after the contact ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PointerId(pub u64);

/// What kind of device produced a sample, as far as the OS reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerKind {
    /// A mouse or other indirect pointer.
    Mouse,
    /// A finger on a touch surface.
    Touch,
    /// A pen or stylus.
    Pen,
}

/// Where a sample falls in its contact's life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerPhase {
    /// The contact touched down, or a mouse button was pressed.
    Down,
    /// The contact moved or changed (pressure, tilt).
    Move,
    /// The contact lifted normally.
    Up,
    /// The OS or the host took the contact back (palm rejection, a system
    /// gesture, focus loss). The view should drop what the contact started.
    Cancel,
}

/// Pen orientation where the device reports it, in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tilt {
    /// 0 lies flat on the surface, π/2 is perpendicular to it.
    pub altitude: f64,
    /// Direction the pen points across the surface, clockwise from +x.
    pub azimuth: f64,
}

/// One committed pointer sample in view coordinates. The sample's time is
/// the `now` it is dispatched with.
///
/// Optional fields are native capabilities some hosts have: `None` means the
/// device or OS does not report it, never zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerSample {
    /// Which contact this sample belongs to.
    pub id: PointerId,
    /// The kind of device.
    pub kind: PointerKind,
    /// Down, move, up or cancel.
    pub phase: PointerPhase,
    /// Position in view coordinates.
    pub at: Point,
    /// Normalized force, 0 through 1 (1 is the device's maximum).
    pub pressure: Option<f64>,
    /// Pen orientation.
    pub tilt: Option<Tilt>,
    /// The pen's eraser end or eraser button, where the OS reports it.
    pub eraser: bool,
    /// Modifier keys held (Shift+click extends a selection). Hosts without
    /// a keyboard report none.
    pub modifiers: Modifiers,
}

impl PointerSample {
    /// A sample with no optional data.
    pub fn new(id: PointerId, kind: PointerKind, phase: PointerPhase, at: Point) -> Self {
        Self {
            id,
            kind,
            phase,
            at,
            pressure: None,
            tilt: None,
            eraser: false,
            modifiers: Modifiers::NONE,
        }
    }

    /// The same sample with these modifiers.
    pub fn with_modifiers(mut self, modifiers: Modifiers) -> Self {
        self.modifiers = modifiers;
        self
    }

    /// The same sample with this pressure, 0 through 1 (not clamped).
    pub fn with_pressure(mut self, pressure: f64) -> Self {
        self.pressure = Some(pressure);
        self
    }
}

/// Velocity from timestamped positions: a least-squares line through the
/// samples of the last [VelocityTracker::WINDOW], per axis. Coalesced samples
/// with their own timestamps make it accurate even when a frame carries many.
#[derive(Debug, Clone, Default)]
pub struct VelocityTracker {
    samples: Vec<(Point, Duration)>,
}

impl VelocityTracker {
    /// How far back samples count towards the velocity: 100 ms.
    pub const WINDOW: Duration = Duration::from_millis(100);

    /// A tracker with no samples.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forget all samples, for a new gesture.
    pub fn reset(&mut self) {
        self.samples.clear();
    }

    /// Add one sample. Samples must arrive in time order; an older one is
    /// ignored.
    pub fn push(&mut self, at: Point, time: Duration) {
        if self.samples.last().is_some_and(|&(_, t)| time < t) {
            return;
        }
        self.samples.push((at, time));
        let cutoff = time.saturating_sub(Self::WINDOW);
        let keep_from = self.samples.iter().position(|&(_, t)| t >= cutoff);
        if let Some(k) = keep_from {
            self.samples.drain(..k);
        }
    }

    /// Units per second, or zero with fewer than two distinct times.
    pub fn velocity(&self) -> Point {
        let n = self.samples.len() as f64;
        let Some(&(_, t0)) = self.samples.first() else {
            return Point(0., 0.);
        };
        let ts: Vec<f64> = self
            .samples
            .iter()
            .map(|(_, t)| t.saturating_sub(t0).as_secs_f64())
            .collect();
        let mean_t = ts.iter().sum::<f64>() / n;
        let var: f64 = ts.iter().map(|t| (t - mean_t).powi(2)).sum();
        if var <= f64::EPSILON * 1e-6 || var == 0. {
            return Point(0., 0.);
        }
        let axis = |f: fn(&Point) -> f64| {
            let mean = self.samples.iter().map(|(p, _)| f(p)).sum::<f64>() / n;
            let cov: f64 = self
                .samples
                .iter()
                .zip(&ts)
                .map(|((p, _), t)| (t - mean_t) * (f(p) - mean))
                .sum();
            cov / var
        };
        Point(axis(|p| p.0), axis(|p| p.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn velocity_of_steady_motion_is_exact_and_ignores_old_samples() {
        let mut v = VelocityTracker::new();
        assert_eq!(v.velocity(), Point(0., 0.));
        // An old slow sample outside the window must not count.
        v.push(Point(0., 0.), Duration::from_millis(0));
        for i in 0..10u64 {
            let t = 500 + i * 8;
            v.push(
                Point(i as f64 * 4., -(i as f64) * 2.),
                Duration::from_millis(t),
            );
        }
        let vel = v.velocity();
        assert!((vel.0 - 500.).abs() < 1e-6, "{vel:?}");
        assert!((vel.1 + 250.).abs() < 1e-6, "{vel:?}");
        // Coalesced samples sharing one time do not divide by zero.
        let mut same = VelocityTracker::new();
        same.push(Point(1., 1.), Duration::from_millis(3));
        same.push(Point(2., 1.), Duration::from_millis(3));
        assert_eq!(same.velocity(), Point(0., 0.));
    }
}
