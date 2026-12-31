//! Interaction state shared by the M0 monospace fixture and the real chart:
//! the page viewport and the navigation policy (M3), the selection
//! highlight and its 200 ms fade. Only the demo knows what these mean; the
//! library sees plain events and supplies the [Viewport].
//!
//! Navigation policy:
//!
//! | Input | Effect |
//! |---|---|
//! | [Event::Zoom] (Ctrl + wheel, trackpad or touch pinch) | Relative zoom about the sample's anchor, eased over [EASE] (immediate in immediate mode) |
//! | [Event::Scroll] (wheel notch), arrow keys | Relative scroll, eased over [EASE] (immediate in immediate mode) |
//! | [Event::Pan] (drag, trackpad two-finger scroll) | Immediate: content follows the fingers |
//! | [Event::PanEnd] | Inertial pan from the release velocity ([FLING_RATE], [FLING_REST]) |
//! | `+` / `=`, `-` | Zoom ×1.1 / ÷1.1 about the view centre, eased |
//! | `0` | Absolute: back to 100% at the page origin, eased |
//! | `Z` | Absolute and immediate: toggle 100% / 125% (the M0 shortcut) |
//! | `I` | Switch zoom and scroll between eased and immediate |
//! | A contact going down while a fling runs | Catches it where it is shown |
//!
//! Scale stays within [MIN_SCALE] and [MAX_SCALE]: a zoom that would cross
//! a limit is shortened to reach it exactly.
//!
//! [Event::Zoom]: stavro_application::Event::Zoom
//! [Event::Scroll]: stavro_application::Event::Scroll
//! [Event::Pan]: stavro_application::Event::Pan
//! [Event::PanEnd]: stavro_application::Event::PanEnd

use stavro_application::scroll::{fling, scroll_easy};
use stavro_application::Reply;
use stavro_graphics::anim::{AnimationId, Easing, Outcome};
use stavro_graphics::viewport::Viewport;
use stavro_graphics::{Point, Rect, Transform};
use std::time::Duration;

pub const ORIGIN: Point = Point(24., 24.);
const DURATION: Duration = Duration::from_millis(200);

/// How long one eased zoom or scroll sample takes.
pub const EASE: Duration = Duration::from_millis(200);
/// The curve of eased zoom and scroll samples.
pub const EASING: Easing = Easing::EaseOut;
/// One `+` / `-` key step.
pub const ZOOM_STEP: f64 = 1.1;
/// One arrow key step, in view units.
pub const SCROLL_STEP: f64 = 40.;
pub const MIN_SCALE: f64 = 0.25;
pub const MAX_SCALE: f64 = 8.;
/// Inertial pan deceleration (1/s) and the speed it stops at (units/s).
pub const FLING_RATE: f64 = 4.;
pub const FLING_REST: f64 = 20.;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NavCounts {
    /// Navigation steps started (zooms, scrolls, pans, flings, destinations).
    pub started: u64,
    pub finished: u64,
    pub cancelled: u64,
    /// When navigation last came to rest: the end time of the completion
    /// that left the viewport with nothing running (a step's scheduled end,
    /// or the cancel time), not the time of the frame that noticed it.
    pub rested_at: Option<Duration>,
}

pub(crate) struct Interaction {
    pub viewport: Viewport,
    /// Eased (default) or immediate zoom and scroll.
    pub eased: bool,
    /// The view's size in view units, when the host told us.
    pub view: Option<Rect>,
    pub selected: bool,
    /// Highlight opacity, 0 through 1.
    pub opacity: f64,
    /// Start time and starting opacity of the running fade.
    fade: Option<(Duration, f64)>,
    fling: Option<AnimationId>,
    pub counts: NavCounts,
    /// Set by M3 input (zoom, scroll, navigation keys), so replay summaries
    /// of the older fixtures stay unchanged.
    pub navigated: bool,
    /// The last contact down caught a fling: its tap is not a click.
    pub caught: bool,
    /// The page changed on screen (it moved, a ring went) in a way no reply
    /// has reported yet, so the next repaint must cover everything.
    pub stale: bool,
}

fn handled(redraw: bool, next_frame: bool) -> Reply {
    Reply {
        handled: true,
        redraw,
        next_frame,
        ..Reply::default()
    }
}

impl Interaction {
    pub fn new() -> Self {
        Self {
            viewport: Viewport::new(Transform {
                offset: ORIGIN,
                scale: 1.,
            }),
            eased: true,
            view: None,
            selected: false,
            opacity: 0.,
            fade: None,
            fling: None,
            counts: NavCounts::default(),
            navigated: false,
            caught: false,
            stale: false,
        }
    }

    /// The transform displayed at the latest time seen.
    pub fn transform(&self) -> Transform {
        self.viewport.transform()
    }

    /// Jump to `t` with nothing running (print sheet, tests).
    pub fn place(&mut self, t: Transform) {
        self.viewport = Viewport::new(t);
        self.fling = None;
        self.stale = true;
    }

    /// Bring the viewport to `now` before an input is hit-tested, so every
    /// hit uses the transform displayed at the input's own time.
    pub fn sync(&mut self, now: Duration) {
        let before = self.transform();
        let done = self.viewport.advance(now);
        self.stale |= self.transform() != before;
        self.count(&done);
    }

    fn count(&mut self, done: &[stavro_graphics::anim::Completion]) {
        for c in done {
            match c.outcome {
                Outcome::Cancelled => self.counts.cancelled += 1,
                _ => self.counts.finished += 1,
            }
            if Some(c.id) == self.fling {
                self.fling = None;
            }
        }
        if self.viewport.is_settled() {
            if let Some(at) = done.iter().map(|c| c.at).max() {
                self.counts.rested_at = Some(at);
            }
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
        handled(true, true)
    }

    /// Select a different target: the highlight restarts from zero.
    pub fn reselect(&mut self, now: Duration) -> Reply {
        self.selected = true;
        self.opacity = 0.;
        self.fade = Some((now, 0.));
        handled(true, true)
    }

    fn duration(&self) -> Duration {
        if self.eased {
            EASE
        } else {
            Duration::ZERO
        }
    }

    fn started(&mut self, id: Option<AnimationId>) -> Reply {
        // An immediate step finished with the request: count it now, as
        // immediate mode asks for no frame that would report it.
        let done = self.viewport.take_unreported();
        self.count(&done);
        match id {
            Some(_) => {
                self.counts.started += 1;
                // This reply repaints everything.
                self.stale = false;
                handled(true, !self.viewport.is_settled())
            }
            None => handled(false, !self.viewport.is_settled()),
        }
    }

    /// Where keyboard zooms are anchored: the view centre if known.
    fn centre(&self) -> Point {
        match self.view {
            Some(Rect(x, y, w, h)) => Point(x + w / 2., y + h / 2.),
            None => self.transform().offset,
        }
    }

    pub fn key(&mut self, key: &str, now: Duration) -> Reply {
        self.sync(now);
        let arrow = |dx: f64, dy: f64| Some(Point(dx * SCROLL_STEP, dy * SCROLL_STEP));
        let scroll = match key {
            "ArrowDown" => arrow(0., 1.),
            "ArrowUp" => arrow(0., -1.),
            "ArrowRight" => arrow(1., 0.),
            "ArrowLeft" => arrow(-1., 0.),
            _ => None,
        };
        if let Some(d) = scroll {
            return self.scroll(d, now);
        }
        match key {
            "+" | "=" => self.zoom(self.centre(), ZOOM_STEP, now),
            "-" | "_" => self.zoom(self.centre(), 1. / ZOOM_STEP, now),
            "0" => {
                self.navigated = true;
                let target = Transform {
                    offset: ORIGIN,
                    scale: 1.,
                };
                let id = self
                    .viewport
                    .animate_to(target, now, self.duration(), EASING);
                self.started(id)
            }
            k if k.eq_ignore_ascii_case("i") => {
                self.navigated = true;
                self.eased = !self.eased;
                handled(false, !self.viewport.is_settled())
            }
            k if k.eq_ignore_ascii_case("z") => {
                let t = self.transform();
                let scale = if t.scale == 1. { 1.25 } else { 1. };
                let id = self
                    .viewport
                    .zoom_to_easy(scale, t.offset, now, Duration::ZERO, EASING);
                self.started(id)
            }
            _ => Reply::default(),
        }
    }

    /// Ease (or jump, in immediate mode) to 100% with page point `page` at
    /// the view's top-left content origin.
    pub fn go_to(&mut self, page: Point, now: Duration) -> Reply {
        self.sync(now);
        self.navigated = true;
        let target = Transform {
            offset: Point(ORIGIN.0 - page.0, ORIGIN.1 - page.1),
            scale: 1.,
        };
        let id = self
            .viewport
            .animate_to(target, now, self.duration(), EASING);
        self.started(id)
    }

    /// Relative zoom about `anchor` (view coordinates), clamped to the scale
    /// limits; eased unless immediate mode is on.
    pub fn zoom(&mut self, anchor: Point, factor: f64, now: Duration) -> Reply {
        if !(factor.is_finite() && factor > 0. && anchor.0.is_finite() && anchor.1.is_finite()) {
            return Reply::default();
        }
        self.sync(now);
        self.navigated = true;
        let target = self.viewport.target().scale;
        let factor = (target * factor).clamp(MIN_SCALE, MAX_SCALE) / target;
        let id = self
            .viewport
            .zoom_easy(factor, anchor, now, self.duration(), EASING);
        self.started(id)
    }

    /// A discrete scroll step (wheel notch, arrow key), eased.
    pub fn scroll(&mut self, delta: Point, now: Duration) -> Reply {
        if !(delta.0.is_finite() && delta.1.is_finite()) {
            return Reply::default();
        }
        self.sync(now);
        self.navigated = true;
        let duration = self.duration();
        let id = scroll_easy(&mut self.viewport, delta, now, duration, EASING);
        self.started(id)
    }

    /// Move the page by `delta` view units at once (direct manipulation).
    pub fn pan(&mut self, delta: Point, now: Duration) -> Reply {
        if !(delta.0.is_finite() && delta.1.is_finite()) {
            return Reply::default();
        }
        self.sync(now);
        self.caught = false;
        let id = self.viewport.pan_by(delta, now);
        self.started(id)
    }

    /// A released pan: continue it with inertia.
    pub fn pan_end(&mut self, velocity: Point, now: Duration) -> Reply {
        if !(velocity.0.is_finite() && velocity.1.is_finite()) {
            return Reply::default();
        }
        self.sync(now);
        let id = fling(&mut self.viewport, velocity, FLING_RATE, FLING_REST, now);
        if id.is_some() {
            self.fling = id;
        }
        self.started(id)
    }

    /// A contact went down: catch a running fling where it is shown.
    pub fn catch(&mut self, now: Duration) -> bool {
        self.sync(now);
        if self.fling.is_none() {
            return false;
        }
        let done = self.viewport.stop(now);
        self.count(&done);
        self.fling = None;
        true
    }

    /// True while an inertial pan runs.
    pub fn flinging(&self) -> bool {
        self.fling.is_some()
    }

    pub fn frame(&mut self, now: Duration) -> Reply {
        let moving = !self.viewport.is_settled();
        self.sync(now);
        if moving {
            // This reply repaints everything.
            self.stale = false;
        }
        let redraw = self.fade.is_some() || moving;
        self.sample(now);
        Reply {
            handled: false,
            redraw,
            next_frame: self.animating(),
            ..Reply::default()
        }
    }

    /// True while a fade or a navigation step runs (the host should keep
    /// requesting frames).
    pub fn animating(&self) -> bool {
        self.fade.is_some() || !self.viewport.is_settled()
    }
}
