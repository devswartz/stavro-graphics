//! Interaction state shared by the M0 monospace fixture and the real chart:
//! page transform, zoom policy, selection highlight and its 200 ms fade.
//! Only the demo knows what these mean; the library sees plain events.

use stavro_graphics::{Point, Reply, Transform};
use std::time::Duration;

pub(crate) const ORIGIN: Point = Point(24., 24.);
const DURATION: Duration = Duration::from_millis(200);

pub(crate) struct Interaction {
    pub transform: Transform,
    pub selected: bool,
    /// Highlight opacity, 0 through 1.
    pub opacity: f64,
    /// Start time and starting opacity of the running fade.
    fade: Option<(Duration, f64)>,
}

impl Interaction {
    pub fn new() -> Self {
        Self {
            transform: Transform {
                offset: ORIGIN,
                scale: 1.,
            },
            selected: false,
            opacity: 0.,
            fade: None,
        }
    }

    pub fn sample(&mut self, now: Duration) {
        if let Some((start, from)) = self.fade {
            let t = (now.saturating_sub(start).as_secs_f64() / DURATION.as_secs_f64()).min(1.);
            let target = if self.selected { 1. } else { 0. };
            self.opacity = from + (target - from) * t;
            if t >= 1. {
                self.fade = None;
            }
        }
    }

    /// Flip the selection and fade from the current opacity.
    pub fn toggle(&mut self, now: Duration) -> Reply {
        self.sample(now);
        self.selected = !self.selected;
        self.fade = Some((now, self.opacity));
        Reply {
            handled: true,
            redraw: true,
            next_frame: true,
            capture: false,
        }
    }

    /// Select a different target: the highlight restarts from zero.
    pub fn reselect(&mut self, now: Duration) -> Reply {
        self.selected = true;
        self.opacity = 0.;
        self.fade = Some((now, 0.));
        Reply {
            handled: true,
            redraw: true,
            next_frame: true,
            capture: false,
        }
    }

    pub fn key(&mut self, key: &str, now: Duration) -> Reply {
        if !key.eq_ignore_ascii_case("z") {
            return Reply::default();
        }
        let scale = if self.transform.scale == 1. { 1.25 } else { 1. };
        self.zoom(self.transform.offset, scale / self.transform.scale, now)
    }

    /// Scale about `anchor` (view coordinates), keeping its page point fixed.
    pub fn zoom(&mut self, anchor: Point, factor: f64, _now: Duration) -> Reply {
        let old = self.transform;
        let scale = old.scale * factor;
        if !scale.is_finite() || scale <= 0. {
            return Reply::default();
        }
        let p = old.to_page(anchor);
        let offset = Point(anchor.0 - scale * p.0, anchor.1 - scale * p.1);
        if !offset.0.is_finite() || !offset.1.is_finite() {
            return Reply::default();
        }
        self.transform = Transform { offset, scale };
        Reply {
            handled: true,
            redraw: old != self.transform,
            next_frame: false,
            capture: false,
        }
    }

    /// Move the page by `delta` view units. Rejects non-finite deltas.
    pub fn pan(&mut self, delta: Point, _now: Duration) -> Reply {
        if !(delta.0.is_finite() && delta.1.is_finite()) {
            return Reply::default();
        }
        let old = self.transform;
        self.transform.offset = Point(old.offset.0 + delta.0, old.offset.1 + delta.1);
        Reply {
            handled: true,
            redraw: old != self.transform,
            next_frame: false,
            capture: false,
        }
    }

    pub fn frame(&mut self, now: Duration) -> Reply {
        let redraw = self.fade.is_some();
        self.sample(now);
        Reply {
            handled: false,
            redraw,
            next_frame: self.fade.is_some(),
            capture: false,
        }
    }

    /// True while a fade is running (the host should keep requesting frames).
    pub fn animating(&self) -> bool {
        self.fade.is_some()
    }
}
