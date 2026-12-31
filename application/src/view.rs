//! The interactive view: the [View] trait, the [Event]s a host sends it and
//! the [Reply] it answers with.

use crate::access;
#[cfg(doc)]
use crate::{text_input, PointerPhase};
use crate::{PointerId, PointerSample, TextEdit, TextTarget};
use stavro_graphics::{Damage, Image, Offscreen, OffscreenError, Painter, Point};
use std::time::Duration;

/// Each true flag requests work. False never cancels a pending request.
/// Hosts can coalesce redraw requests while preserving ordered input samples.
/// A final paint can leave next_frame false.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Reply {
    /// The view used the input.
    pub handled: bool,
    /// Something on screen changed and needs painting; [Reply::damage] says
    /// where.
    pub redraw: bool,
    /// What `redraw` repaints; meaningless without it. A view that does not
    /// say (the default) asks for all of itself.
    pub damage: Damage,
    /// Ask the host for another [Event::Frame].
    pub next_frame: bool,
    /// Meaningful on a [PointerPhase::Down]: the view claims this contact.
    /// The host keeps delivering its samples, also outside the drawing
    /// area, until up or cancel (web `setPointerCapture`, the OS's implicit
    /// grab on desktop, UIKit's touch ownership) and runs none of its own
    /// gestures (click, pan) for it.
    pub capture: bool,
}

impl Reply {
    /// A repaint of `damage` only, not handled and without another frame.
    pub fn repaint(damage: Damage) -> Reply {
        Reply {
            redraw: true,
            damage,
            ..Reply::default()
        }
    }

    /// The same reply with its damage changed by `f`, if it redraws.
    pub fn map_damage(self, f: impl FnOnce(Damage) -> Damage) -> Reply {
        let damage = if self.redraw {
            f(self.damage)
        } else {
            self.damage
        };
        Reply { damage, ..self }
    }

    /// Combine two replies: each requested flag survives, and the damage
    /// covers what both repaint.
    pub fn merge(self, other: Reply) -> Reply {
        Reply {
            damage: match (self.redraw, other.redraw) {
                (true, true) => self.damage.union(other.damage),
                (false, true) => other.damage,
                _ => self.damage,
            },
            handled: self.handled || other.handled,
            redraw: self.redraw || other.redraw,
            next_frame: self.next_frame || other.next_frame,
            capture: self.capture || other.capture,
        }
    }
}

/// Modifier keys held during a key press or pointer sample, as far as the
/// host knows them. `command` is Control on Windows and Linux and Command
/// on Apple platforms (the platform's shortcut key).
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Modifiers {
    /// Shift is held.
    pub shift: bool,
    /// Alt (Option on Apple platforms) is held.
    pub alt: bool,
    /// The platform's shortcut key is held: Control, or Command on Apple
    /// platforms.
    pub command: bool,
}

impl Modifiers {
    /// No modifiers held.
    pub const NONE: Modifiers = Modifiers {
        shift: false,
        alt: false,
        command: false,
    };
    /// Shift alone.
    pub const SHIFT: Modifiers = Modifiers {
        shift: true,
        alt: false,
        command: false,
    };
    /// Whether any modifier is held.
    pub fn any(self) -> bool {
        self.shift || self.alt || self.command
    }
}

/// A deliberately small set of interactions. Native details remain in the host.
#[non_exhaustive]
#[derive(Debug, Clone, Copy)]
pub enum Event<'a> {
    /// One completed primary activation in view coordinates. Exclude cancelled drags.
    Click(Point),
    /// One unmodified logical key press, excluding auto-repeat and text composition.
    Key(&'a str),
    /// A key press with at least one modifier held (Shift+ArrowRight to
    /// extend a selection). Hosts send the modified form instead of
    /// [Event::Key], never both; keys the host keeps for itself (its own
    /// shortcuts) are not sent. Navigation keys (arrows, Home, End) repeat
    /// while held, as in a text editor.
    ModifiedKey {
        /// The logical key's name, as in [Event::Key], for example
        /// `"ArrowRight"`.
        key: &'a str,
        /// The modifiers held with it.
        modifiers: Modifiers,
    },
    /// Relative scale since the preceding sample. Preserve fractional factors
    /// and the logical anchor of each sample, including those between frames.
    Zoom {
        /// The fixed point of the zoom, in view units.
        anchor: Point,
        /// Scale relative to the previous sample; above 1 zooms in.
        factor: f64,
    },
    /// A drag or two-finger scroll by `delta` view units. Positive x moves
    /// the content right, positive y moves it down.
    Pan {
        /// Movement of the content in view units.
        delta: Point,
    },
    /// A discrete scroll step (a mouse-wheel notch, a line or page step) by
    /// `delta` view units. Positive y scrolls toward the end of the
    /// document (the content moves up), as a wheel's delta. Continuous,
    /// direct-manipulation scrolling (a trackpad's pixel deltas) is
    /// [Event::Pan]. A view may ease scroll steps.
    Scroll {
        /// Scroll distance in view units.
        delta: Point,
    },
    /// The end of a pan gesture (the drag or two-finger scroll lifted) with
    /// the release velocity in view units per second, in the direction of
    /// [Event::Pan]. A view may continue the motion (inertial panning).
    /// Hosts whose OS already sends momentum as more pans report zero.
    PanEnd {
        /// Release velocity in view units per second.
        velocity: Point,
    },
    /// One committed pointer sample (mouse, touch or pen). Coalesced
    /// samples are sent one by one, in order, each at its own time.
    Pointer(PointerSample),
    /// Opt-in: the OS's predicted continuation of contact `id`, newest last,
    /// in view coordinates. Display only; it replaces any earlier prediction
    /// for the contact and is never part of the committed input. Hosts
    /// without predictions never send it.
    Predicted {
        /// The contact being predicted.
        id: PointerId,
        /// Predicted positions in view units, newest last.
        points: &'a [Point],
    },
    /// A change from an input method: composed, committed or replaced text
    /// (see [text_input]). Hosts send it only while [View::text_target] is
    /// `Some`; a key an input method consumed is not also sent as a key.
    Text(TextEdit<'a>),
    /// An animation tick a view asked for with [Reply::next_frame]; its time is
    /// the `now` it is dispatched with.
    Frame,
}

/// A view borrows a [Painter] for the duration of each render call.
/// Rendering reads a snapshot. Only callbacks update state.
/// A static view can implement render alone.
pub trait View {
    /// Draw the current state in view units. It must not change state.
    fn render(&self, painter: &mut dyn Painter);
    /// A completed primary activation at `_at` in view units. `_now` is the
    /// host's monotonic time, as in every callback. The default ignores it.
    fn on_click(&mut self, _at: Point, _now: Duration) -> Reply {
        Reply::default()
    }
    /// An unmodified key press ([Event::Key]). The default ignores it.
    fn on_key(&mut self, _key: &str, _now: Duration) -> Reply {
        Reply::default()
    }
    /// A key press with modifiers ([Event::ModifiedKey]). The default ignores
    /// it.
    fn on_modified_key(&mut self, _key: &str, _modifiers: Modifiers, _now: Duration) -> Reply {
        Reply::default()
    }
    /// Zoom by the relative `_factor` about `_anchor` in view units
    /// ([Event::Zoom]). The default ignores it.
    fn on_zoom(&mut self, _anchor: Point, _factor: f64, _now: Duration) -> Reply {
        Reply::default()
    }
    /// A direct-manipulation pan by `_delta` view units ([Event::Pan]). The
    /// default ignores it.
    fn on_pan(&mut self, _delta: Point, _now: Duration) -> Reply {
        Reply::default()
    }
    /// A discrete scroll step of `_delta` view units ([Event::Scroll]). The
    /// default ignores it.
    fn on_scroll(&mut self, _delta: Point, _now: Duration) -> Reply {
        Reply::default()
    }
    /// The end of a pan with the release `_velocity` in view units per second
    /// ([Event::PanEnd]). The default ignores it.
    fn on_pan_end(&mut self, _velocity: Point, _now: Duration) -> Reply {
        Reply::default()
    }
    /// One committed pointer sample ([Event::Pointer]). The default ignores it.
    fn on_pointer(&mut self, _sample: PointerSample, _now: Duration) -> Reply {
        Reply::default()
    }
    /// Predicted positions of a contact, for display only ([Event::Predicted]).
    /// The default ignores them.
    fn on_predicted(&mut self, _id: PointerId, _points: &[Point], _now: Duration) -> Reply {
        Reply::default()
    }
    /// A change from an input method ([Event::Text]). The default ignores it.
    fn on_text(&mut self, _edit: TextEdit<'_>, _now: Duration) -> Reply {
        Reply::default()
    }
    /// The text an input method edits now, or `None` while the view wants
    /// none. A host enables its input method (and an on-screen keyboard)
    /// only for `Some`, and asks again after each input it delivers.
    fn text_target(&self) -> Option<TextTarget> {
        None
    }
    /// Advance animations to `_now` ([Event::Frame]). The default does nothing
    /// and asks for no more frames.
    fn on_frame(&mut self, _now: Duration) -> Reply {
        Reply::default()
    }
    /// Describe the content for assistive technology (M11): append nodes
    /// to `tree` in reading order, root first, bounds in view units. The
    /// default describes nothing.
    fn access(&self, _tree: &mut access::AccessTree) {}
    /// An assistive technology's request on node `id` of the latest
    /// [View::access] tree. The default handles nothing.
    fn on_access_action(
        &mut self,
        _id: access::AccessId,
        _action: access::AccessAction,
        _now: Duration,
    ) -> Reply {
        Reply::default()
    }
}

/// Both native input and headless tests use this synchronous entry point.
/// Pass each input's monotonic sample time (or receipt time if unavailable).
/// Preserve delivery order for equal timestamps. Frames use the same time base.
pub fn dispatch(view: &mut dyn View, event: Event<'_>, now: Duration) -> Reply {
    match event {
        Event::Click(p) => view.on_click(p, now),
        Event::Key(k) => view.on_key(k, now),
        Event::ModifiedKey { key, modifiers } => view.on_modified_key(key, modifiers, now),
        Event::Zoom { anchor, factor } => view.on_zoom(anchor, factor, now),
        Event::Pan { delta } => view.on_pan(delta, now),
        Event::Scroll { delta } => view.on_scroll(delta, now),
        Event::PanEnd { velocity } => view.on_pan_end(velocity, now),
        Event::Pointer(sample) => view.on_pointer(sample, now),
        Event::Predicted { id, points } => view.on_predicted(id, points, now),
        Event::Text(edit) => view.on_text(edit, now),
        Event::Frame => view.on_frame(now),
    }
}

/// Render `view` once into an image: [Offscreen::paint] with the view's
/// [View::render] as the drawing.
pub fn render_offscreen(
    offscreen: &mut dyn Offscreen,
    view: &dyn View,
    width: f64,
    height: f64,
    scale: f64,
    recycle: Option<Image>,
) -> Result<Image, OffscreenError> {
    offscreen.paint(width, height, scale, recycle, &mut |p| view.render(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PointerKind, PointerPhase};
    use stavro_graphics::recording::{self, picture, Op};
    use stavro_graphics::Rect;

    struct Static;
    impl View for Static {
        fn render(&self, _: &mut dyn Painter) {}
    }

    #[derive(Default)]
    struct Log(Vec<String>);
    impl View for Log {
        fn render(&self, _: &mut dyn Painter) {}
        fn on_pan(&mut self, d: Point, now: Duration) -> Reply {
            self.0
                .push(format!("pan {} {} @{}", d.0, d.1, now.as_micros()));
            Reply::default()
        }
        fn on_pointer(&mut self, s: PointerSample, now: Duration) -> Reply {
            self.0.push(format!(
                "pointer {:?} {:?} {:?} @{}",
                s.kind,
                s.phase,
                s.pressure,
                now.as_micros()
            ));
            Reply::default()
        }
    }

    #[test]
    fn pan_and_pointer_default_to_unhandled_and_dispatch_in_order() {
        let sample = PointerSample::new(
            PointerId(1),
            PointerKind::Pen,
            PointerPhase::Down,
            Point(1., 2.),
        )
        .with_pressure(0.25);
        let t = Duration::from_micros(7);
        assert_eq!(
            dispatch(
                &mut Static,
                Event::Pan {
                    delta: Point(1., 1.)
                },
                t
            ),
            Reply::default()
        );
        assert_eq!(
            dispatch(&mut Static, Event::Pointer(sample), t),
            Reply::default()
        );
        assert_eq!(
            dispatch(
                &mut Static,
                Event::Predicted {
                    id: PointerId(1),
                    points: &[Point(3., 3.)]
                },
                t
            ),
            Reply::default()
        );
        let mut log = Log::default();
        dispatch(&mut log, Event::Pointer(sample), t);
        dispatch(
            &mut log,
            Event::Pan {
                delta: Point(-3., 0.5),
            },
            t,
        );
        assert_eq!(log.0, ["pointer Pen Down Some(0.25) @7", "pan -3 0.5 @7"]);
    }

    #[test]
    fn modified_keys_default_to_unhandled_and_reach_the_view() {
        struct Keys(Vec<(String, Modifiers)>);
        impl View for Keys {
            fn render(&self, _: &mut dyn Painter) {}
            fn on_modified_key(&mut self, key: &str, m: Modifiers, _: Duration) -> Reply {
                self.0.push((key.to_owned(), m));
                Reply {
                    handled: true,
                    ..Reply::default()
                }
            }
        }
        let e = Event::ModifiedKey {
            key: "ArrowRight",
            modifiers: Modifiers::SHIFT,
        };
        assert_eq!(dispatch(&mut Static, e, Duration::ZERO), Reply::default());
        let mut k = Keys(Vec::new());
        assert!(dispatch(&mut k, e, Duration::ZERO).handled);
        assert_eq!(k.0, [("ArrowRight".to_owned(), Modifiers::SHIFT)]);
        assert!(Modifiers::SHIFT.any() && !Modifiers::NONE.any());
    }

    #[test]
    fn merged_replies_keep_every_request() {
        let a = Reply {
            redraw: true,
            ..Reply::default()
        };
        let b = Reply {
            capture: true,
            next_frame: true,
            ..Reply::default()
        };
        let m = a.merge(b);
        assert!(m.redraw && m.capture && m.next_frame && !m.handled);
    }

    const A: Damage = Damage::Rects([Rect(10., 10., 5., 5.), Rect(0., 0., 0., 0.)]);
    const B: Damage = Damage::Rects([Rect(20., 0., 10., 4.), Rect(0., 0., 0., 0.)]);

    #[test]
    fn replies_merge_the_damage_of_those_that_redraw() {
        let quiet = Reply {
            handled: true,
            ..Reply::default()
        };
        assert_eq!(quiet.merge(Reply::repaint(A)).damage, A);
        assert_eq!(Reply::repaint(A).merge(quiet).damage, A);
        let both = Reply::repaint(A).merge(Reply::repaint(B));
        assert_eq!(both.damage, A.union(B));
        let old_style = Reply {
            redraw: true,
            ..Reply::default()
        };
        assert_eq!(both.merge(old_style).damage, Damage::All);
    }

    /// Like a backend that measures first: it draws `passes` times.
    struct Old {
        inner: recording::Offscreen,
        passes: u32,
    }

    impl Offscreen for Old {
        fn paint(
            &mut self,
            width: f64,
            height: f64,
            scale: f64,
            recycle: Option<Image>,
            draw: &mut dyn FnMut(&mut dyn Painter),
        ) -> Result<Image, OffscreenError> {
            for _ in 1..self.passes {
                draw(&mut recording::Surface::default().painter());
            }
            self.inner.paint(width, height, scale, recycle, draw)
        }
    }

    // The name is from when `paint` had a default body.
    #[test]
    fn painting_offscreen_equals_rendering_a_view_with_and_without_the_default() {
        const R: Rect = Rect(1., 2., 3., 4.);
        struct Fill;
        impl View for Fill {
            fn render(&self, p: &mut dyn Painter) {
                p.fill(R, [9; 4]);
            }
        }
        fn check(o: &mut dyn Offscreen, passes: u32) {
            let mut calls = 0;
            let mut paint = |o: &mut dyn Offscreen, w, recycle| {
                o.paint(w, 5., 2., recycle, &mut |p| {
                    calls += 1;
                    p.fill(R, [9; 4]);
                })
            };
            let viewed = render_offscreen(o, &Fill, 10., 5., 2., None).unwrap();
            let painted = paint(o, 10., None).unwrap();
            assert_eq!(picture(&painted).unwrap().ops, [Op::Fill(R, [9; 4])]);
            assert_eq!(picture(&painted), picture(&viewed));
            assert_eq!((painted.pixel_size(), painted.scale()), ((20, 10), 2.));
            // The old handle goes back to the backend, and errors come out.
            let id = painted.id();
            let again = paint(o, 10., Some(painted)).unwrap();
            assert_ne!(again.id(), id);
            assert_eq!(picture(&again), picture(&viewed));
            let bad = paint(o, -1., None);
            assert_eq!(bad, Err(OffscreenError::BadSize(-1., 5., 2.)));
            assert_eq!(calls, 2 * passes + (passes - 1), "one draw per pass");
        }
        let mut new = recording::Offscreen::default();
        check(&mut new, 1);
        for passes in [1, 2] {
            let mut old = Old {
                inner: recording::Offscreen::default(),
                passes,
            };
            check(&mut old, passes);
            assert_eq!(old.inner, new, "the same renders and reuse");
        }
        assert_eq!((new.renders, new.surfaces_reused), (3, 1));
    }
}
