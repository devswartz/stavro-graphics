//! The M2 motion tile: demo policy on top of `stavro_graphics::anim`.
//!
//! A small square on the page that moves, scales, fades and changes colour
//! with configurable durations and easing. Every animation is an additive
//! contribution on a [Track], so key presses overlap instead of restarting
//! each other. The tile can be dragged (mouse or touch with the Select
//! tool), held still, thrown, and caught again mid-flight without a jump.
//!
//! Keys (letters the ink shortcuts leave free):
//!
//! | Key | Action |
//! | --- | --- |
//! | M / N | move +100 / -100 page units (200 ms, ease-in-out); shows the tile |
//! | R | reverse every running movement |
//! | X | cancel every running animation where it is |
//! | T | redirect the tile home from wherever it is heading |
//! | B | toggle scale 1 <-> 1.5 |
//! | O | toggle opacity 1 <-> 0.35 |
//! | C | next colour |
//! | L | release policy: eased throw <-> velocity (fling) |
//!
//! The tile is hidden until the first M (or until a host shows it), so the
//! M0 print sheet and layout parity are unchanged.

use stavro_application::{
    PointerId, PointerKind, PointerPhase, PointerSample, Reply, VelocityTracker,
};
use stavro_graphics::anim::{Animatable, Completion, Easing, Fling, Outcome, Track};
use stavro_graphics::{Damage, Painter, Point, Rect, Rgba, Transform};
use std::time::Duration;

/// Side of the tile in page units.
pub const SIZE: f64 = 48.;
/// One M / N step in page units.
pub const STEP: f64 = 100.;

/// Durations and curves: the demo's motion policy in one place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Policy {
    pub move_duration: Duration,
    pub move_easing: Easing,
    pub scale_duration: Duration,
    pub scale_easing: Easing,
    pub fade_duration: Duration,
    pub fade_easing: Easing,
    pub color_duration: Duration,
    pub color_easing: Easing,
    pub home_duration: Duration,
    pub home_easing: Easing,
    /// Eased throw: how long it lasts and how far (seconds of release
    /// velocity) it carries.
    pub throw_duration: Duration,
    pub throw_carry: f64,
    /// Velocity release: deceleration rate (1/s) and rest speed (units/s).
    pub fling_rate: f64,
    pub fling_rest: f64,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            move_duration: Duration::from_millis(200),
            move_easing: Easing::EaseInOut,
            scale_duration: Duration::from_millis(250),
            scale_easing: Easing::Ease,
            fade_duration: Duration::from_millis(250),
            fade_easing: Easing::EaseOut,
            color_duration: Duration::from_millis(300),
            color_easing: Easing::Linear,
            home_duration: Duration::from_millis(400),
            home_easing: Easing::EaseInOut,
            throw_duration: Duration::from_millis(400),
            throw_carry: 0.12,
            fling_rate: 5.,
            fling_rest: 20.,
        }
    }
}

/// How a released drag continues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// An eased curve whose initial slope matches the release velocity.
    Eased,
    /// Exponential deceleration from the release velocity ([Fling]).
    Velocity,
}

const COLORS: [[f64; 4]; 4] = [
    [37., 99., 235., 255.],
    [220., 38., 38., 255.],
    [22., 163., 74., 255.],
    [202., 138., 4., 255.],
];

struct Drag {
    id: PointerId,
    /// Pointer page position minus tile position at grab.
    grab: Point,
    tracker: VelocityTracker,
}

/// Completion counters, by outcome.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Completions {
    pub finished: u64,
    pub returned: u64,
    pub cancelled: u64,
}

impl Completions {
    pub fn total(&self) -> u64 {
        self.finished + self.returned + self.cancelled
    }
}

pub struct Motion {
    pub policy: Policy,
    pub release: Release,
    visible: bool,
    home: Point,
    pos: Track<Point>,
    scale: Track<f64>,
    opacity: Track<f64>,
    color: Track<[f64; 4]>,
    color_index: usize,
    drag: Option<Drag>,
    started: u64,
    done: Completions,
    /// When the last contribution ended (scheduled end, not the frame).
    last_end: Option<Duration>,
}

fn reply(redraw: bool, next_frame: bool) -> Reply {
    Reply {
        handled: true,
        redraw,
        next_frame,
        ..Reply::default()
    }
}

impl Motion {
    pub fn new(home: Point) -> Self {
        Motion {
            policy: Policy::default(),
            release: Release::Eased,
            visible: false,
            home,
            pos: Track::new(home),
            scale: Track::new(1.),
            opacity: Track::new(1.),
            color: Track::new(COLORS[0]),
            color_index: 0,
            drag: None,
            started: 0,
            done: Completions::default(),
            last_end: None,
        }
    }

    pub fn visible(&self) -> bool {
        self.visible
    }
    pub fn show(&mut self) {
        self.visible = true;
    }
    pub fn home(&self) -> Point {
        self.home
    }
    /// Presented position (top left, page units) at the last frame.
    pub fn position(&self) -> Point {
        self.pos.value()
    }
    pub fn position_at(&self, t: Duration) -> Point {
        self.pos.value_at(t)
    }
    pub fn settled_position(&self) -> Point {
        self.pos.settled()
    }
    pub fn scale(&self) -> f64 {
        self.scale.value()
    }
    pub fn opacity(&self) -> f64 {
        self.opacity.value()
    }
    pub fn color(&self) -> [f64; 4] {
        self.color.value()
    }
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub fn started(&self) -> u64 {
        self.started
    }
    pub fn completions(&self) -> Completions {
        self.done
    }
    pub fn last_end(&self) -> Option<Duration> {
        self.last_end
    }
    /// Running contributions over every track.
    pub fn active(&self) -> usize {
        self.pos.active() + self.scale.active() + self.opacity.active() + self.color.active()
    }
    /// Reserved contribution storage over every track; 0 when settled.
    pub fn capacity(&self) -> usize {
        self.pos.capacity()
            + self.scale.capacity()
            + self.opacity.capacity()
            + self.color.capacity()
    }
    pub fn animating(&self) -> bool {
        self.active() > 0
    }

    fn count(&mut self, done: Vec<Completion>) {
        for c in done {
            match c.outcome {
                Outcome::Finished => self.done.finished += 1,
                Outcome::Returned => self.done.returned += 1,
                Outcome::Cancelled => self.done.cancelled += 1,
            }
            self.last_end = Some(self.last_end.map_or(c.at, |t| t.max(c.at)));
        }
    }

    /// Move by `delta` page units with the move policy.
    pub fn nudge(&mut self, delta: Point, now: Duration) -> Reply {
        self.visible = true;
        self.pos.add(
            delta,
            now,
            self.policy.move_duration,
            self.policy.move_easing,
        );
        self.started += 1;
        reply(true, true)
    }

    /// The tile as drawn, in page units.
    fn drawn(&self) -> Damage {
        match self.visible {
            true => Damage::rect(self.bounds(), 0.),
            false => Damage::NONE,
        }
    }

    /// Run `f`, whose repaint covers the tile before and after it.
    fn tracked(&mut self, f: impl FnOnce(&mut Self) -> Reply) -> Reply {
        let before = self.drawn();
        let r = f(self);
        r.map_damage(|_| before.union(self.drawn()))
    }

    /// A key of the tile's. The reply's damage is in page units, like that
    /// of [Motion::pointer] and [Motion::frame].
    pub fn key(&mut self, key: &str, now: Duration) -> Reply {
        self.tracked(|m| m.press(key, now))
    }

    fn press(&mut self, key: &str, now: Duration) -> Reply {
        let p = self.policy;
        let k = key.to_ascii_lowercase();
        if !matches!(k.as_str(), "m" | "n") && !self.visible {
            return Reply::default();
        }
        match k.as_str() {
            "m" => self.nudge(Point(STEP, 0.), now),
            "n" => self.nudge(Point(-STEP, 0.), now),
            "r" => {
                let n = self.pos.reverse_all(now);
                reply(n > 0, n > 0)
            }
            "x" => {
                let mut done = self.pos.cancel_all(now);
                done.extend(self.scale.cancel_all(now));
                done.extend(self.opacity.cancel_all(now));
                done.extend(self.color.cancel_all(now));
                let any = !done.is_empty();
                self.count(done);
                reply(any, false)
            }
            "t" => {
                let started = self
                    .pos
                    .animate_to(self.home, now, p.home_duration, p.home_easing);
                self.started += u64::from(started.is_some());
                reply(true, started.is_some())
            }
            "b" => {
                let to = if self.scale.target() > 1.25 { 1. } else { 1.5 };
                let s = self
                    .scale
                    .animate_to(to, now, p.scale_duration, p.scale_easing);
                self.started += u64::from(s.is_some());
                reply(true, true)
            }
            "o" => {
                let to = if self.opacity.target() > 0.7 {
                    0.35
                } else {
                    1.
                };
                let s = self
                    .opacity
                    .animate_to(to, now, p.fade_duration, p.fade_easing);
                self.started += u64::from(s.is_some());
                reply(true, true)
            }
            "c" => {
                self.color_index = (self.color_index + 1) % COLORS.len();
                let s = self.color.animate_to(
                    COLORS[self.color_index],
                    now,
                    p.color_duration,
                    p.color_easing,
                );
                self.started += u64::from(s.is_some());
                reply(true, true)
            }
            "l" => {
                self.release = match self.release {
                    Release::Eased => Release::Velocity,
                    Release::Velocity => Release::Eased,
                };
                reply(false, false)
            }
            _ => Reply::default(),
        }
    }

    /// The tile's bounds on the page at `t` (scaled about its centre).
    pub fn bounds_at(&self, t: Duration) -> Rect {
        square(self.pos.value_at(t), self.scale.value_at(t))
    }

    /// The bounds as presented at the last frame.
    pub fn bounds(&self) -> Rect {
        square(self.pos.value(), self.scale.value())
    }

    /// A mouse or touch contact in view coordinates (`t` maps page to view).
    /// Claims a contact that lands on the tile; returns `None` for anything
    /// that is not the tile's, so ink and the host gestures get it.
    pub fn pointer(&mut self, s: PointerSample, t: Transform, now: Duration) -> Option<Reply> {
        let before = self.drawn();
        let r = self.contact(s, t, now)?;
        Some(r.map_damage(|_| before.union(self.drawn())))
    }

    fn contact(&mut self, s: PointerSample, t: Transform, now: Duration) -> Option<Reply> {
        let at = t.to_page(s.at);
        if !(at.0.is_finite() && at.1.is_finite()) {
            return None;
        }
        match s.phase {
            PointerPhase::Down => {
                if !self.visible || s.kind == PointerKind::Pen || self.drag.is_some() {
                    return None;
                }
                if !self.bounds_at(now).contains(at) {
                    return None;
                }
                // Catch: freeze where it is now. No jump.
                let done = self.pos.cancel_all(now);
                self.count(done);
                let mut tracker = VelocityTracker::new();
                tracker.push(at, now);
                self.drag = Some(Drag {
                    id: s.id,
                    grab: at.sub(self.pos.value()),
                    tracker,
                });
                Some(Reply {
                    handled: true,
                    redraw: true,
                    capture: true,
                    ..Reply::default()
                })
            }
            PointerPhase::Move | PointerPhase::Up | PointerPhase::Cancel => {
                let d = self.drag.as_mut().filter(|d| d.id == s.id)?;
                if s.phase == PointerPhase::Cancel {
                    self.drag = None;
                    return Some(reply(true, false));
                }
                d.tracker.push(at, now);
                let to = at.sub(d.grab);
                let velocity = d.tracker.velocity();
                let moved = to != self.pos.value();
                let done = self.pos.set(to, now);
                self.count(done);
                if s.phase == PointerPhase::Move {
                    return Some(reply(moved, false));
                }
                self.drag = None;
                Some(self.throw(velocity, now))
            }
        }
    }

    /// Release with `velocity` (page units per second).
    fn throw(&mut self, velocity: Point, now: Duration) -> Reply {
        let p = self.policy;
        let speed = velocity.0.hypot(velocity.1);
        if !speed.is_finite() || speed < p.fling_rest {
            return reply(true, false);
        }
        match self.release {
            Release::Velocity => {
                let Some(f) = Fling::new(velocity, p.fling_rate, p.fling_rest) else {
                    return reply(true, false);
                };
                self.pos.add(f.delta, now, f.duration, f.easing);
            }
            Release::Eased => {
                // Initial slope y1/x1 = speed * T / distance = T / carry.
                let secs = p.throw_duration.as_secs_f64();
                let x1 = 0.15;
                let easing = Easing::CubicBezier(x1, x1 * secs / p.throw_carry, 0.4, 1.);
                self.pos
                    .add(velocity.scale(p.throw_carry), now, p.throw_duration, easing);
            }
        }
        self.started += 1;
        reply(true, true)
    }

    pub fn frame(&mut self, now: Duration) -> Reply {
        self.tracked(|m| m.advance(now))
    }

    fn advance(&mut self, now: Duration) -> Reply {
        if !self.animating() {
            return Reply::default();
        }
        let mut done = self.pos.advance(now);
        done.extend(self.scale.advance(now));
        done.extend(self.opacity.advance(now));
        done.extend(self.color.advance(now));
        self.count(done);
        Reply {
            handled: false,
            redraw: true,
            next_frame: self.animating(),
            ..Reply::default()
        }
    }

    pub fn render(&self, p: &mut dyn Painter) {
        if !self.visible {
            return;
        }
        let r = self.bounds();
        let c = self.color.value();
        let a = (c[3] * self.opacity.value().clamp(0., 1.)).round();
        let byte = |v: f64| v.round().clamp(0., 255.) as u8;
        let fill: Rgba = [byte(c[0]), byte(c[1]), byte(c[2]), byte(a)];
        p.fill(r, fill);
        // A centre mark, so motion is visible at any colour.
        let (cx, cy) = (r.0 + r.2 / 2., r.1 + r.3 / 2.);
        p.line(
            Point(cx - r.2 / 6., cy),
            Point(cx + r.2 / 6., cy),
            2.,
            [255, 255, 255, byte(a)],
        );
    }
}

fn square(p: Point, s: f64) -> Rect {
    let half = SIZE / 2.;
    let side = SIZE * s;
    Rect(p.0 + half - side / 2., p.1 + half - side / 2., side, side)
}
