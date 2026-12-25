//! Nested views (M6): a parent [View] that draws child views, each in its
//! own coordinates and clip, and routes input to them.
//!
//! There is no view tree, widget toolkit or event bus. A parent owns its
//! children as ordinary fields and keeps two small things beside them:
//!
//! - a [Placement] per child: the map from the child's coordinates to the
//!   parent's, and the child's clip in its own coordinates.
//!   [render_child] draws a child under it, so the child inherits the
//!   parent's transform and clip and adds its own (a child can never draw
//!   outside its parent). [Placement::hit] inverts the map for hit testing.
//! - a [Router]: which child holds each captured pointer, which child has
//!   keyboard focus and which children asked to be redrawn since the parent
//!   last looked. [Router::route] decides the child for one event, maps the
//!   event into the child's coordinates and delivers it through a callback
//!   the parent supplies (so the parent keeps ownership of its children).
//!
//! Routing rules:
//!
//! - A pointer `Down`, a [Event::Click] and a [Event::Zoom] go to the
//!   topmost child (the last in paint order) whose placement hits the
//!   point. A `Down` or click that the child handles gives it focus.
//! - A `Down` whose reply sets [Reply::capture] binds that contact to the
//!   child: its later samples (and [Event::Predicted] points) reach that
//!   child, mapped into its coordinates, wherever they are (outside its
//!   clip, over other children, outside the parent) until `Up` or
//!   `Cancel`. The reply passes the capture on to the parent's host.
//! - [Event::Key], [Event::ModifiedKey], [Event::Text], [Event::Scroll], [Event::Pan] and
//!   [Event::PanEnd] carry no position: they go to the focused child, deltas
//!   mapped by the linear part of the placement. The parent answers
//!   [View::text_target] with the focused child's, [crate::TextTarget::mapped].
//! - [Event::Frame] goes to every child, in paint order, and the replies
//!   merge.
//! - Anything no child receives, or that the child leaves unhandled, is
//!   returned with `child: None` or `handled: false` for the parent to act
//!   on; the router never handles input itself.
//!
//! A child's [Damage] rectangle is mapped into the parent's coordinates and
//! clipped to the child ([Placement::damage_to_parent]).
//!
//! Each child's `redraw` or `next_frame` request is kept per child
//! ([Router::take_dirty]), so a parent that caches children (an M5
//! [crate::Offscreen] image each) re-renders only those that changed.

use crate::{
    dispatch, Affine, Damage, Event, Painter, Point, PointerId, PointerPhase, PointerSample, Rect,
    Reply, View,
};
use std::time::Duration;

/// Where a child sits in its parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Child coordinates to parent coordinates.
    pub to_parent: Affine,
    /// The child's clip, in the child's own coordinates.
    pub clip: Rect,
}

impl Placement {
    /// A placement from its map and clip.
    pub fn new(to_parent: Affine, clip: Rect) -> Placement {
        Placement { to_parent, clip }
    }

    /// A child of `size` whose origin sits at `origin` in the parent, clipped
    /// to its own bounds.
    pub fn at(origin: Point, size: (f64, f64)) -> Placement {
        Placement {
            to_parent: Affine::translate(origin.0, origin.1),
            clip: Rect(0., 0., size.0, size.1),
        }
    }

    /// The same placement moved by `(dx, dy)` parent units.
    pub fn moved(self, dx: f64, dy: f64) -> Placement {
        Placement {
            to_parent: self.to_parent.then(Affine::translate(dx, dy)),
            ..self
        }
    }

    /// A parent point in child coordinates (inside the clip or not), or
    /// `None` for a singular map.
    pub fn to_child(&self, p: Point) -> Option<Point> {
        self.to_parent.invert().map(|m| m.apply(p))
    }

    /// A parent vector (a pan delta, a velocity) in child coordinates.
    pub fn vector_to_child(&self, v: Point) -> Option<Point> {
        self.to_parent.invert().map(|m| m.apply_vector(v))
    }

    /// A child point in parent coordinates.
    pub fn to_parent(&self, p: Point) -> Point {
        self.to_parent.apply(p)
    }

    /// The parent point in child coordinates if it falls inside the child's
    /// clip.
    pub fn hit(&self, p: Point) -> Option<Point> {
        self.to_child(p).filter(|c| self.clip.contains(*c))
    }

    /// The clip's bounding box in parent coordinates.
    pub fn bounds(&self) -> Rect {
        let Rect(x, y, w, h) = self.clip;
        let pts = [
            Point(x, y),
            Point(x + w, y),
            Point(x, y + h),
            Point(x + w, y + h),
        ]
        .map(|p| self.to_parent.apply(p));
        let (mut x0, mut y0, mut x1, mut y1) = (pts[0].0, pts[0].1, pts[0].0, pts[0].1);
        for p in &pts[1..] {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        Rect(x0, y0, x1 - x0, y1 - y0)
    }

    /// A child's damage in parent coordinates: a rectangle is mapped and
    /// clipped to the child. [Damage::All] stays all of the parent, which may
    /// draw something around the child that changed with it (a focus ring).
    pub fn damage_to_parent(&self, damage: Damage) -> Damage {
        damage.mapped(self.to_parent).within(self.bounds())
    }

    /// Enter the child's coordinates and clip on `p`: `concat` then `clip`.
    /// The caller brackets it with `save` / `restore` (see [render_child]).
    pub fn enter(&self, p: &mut dyn Painter) {
        p.concat(self.to_parent);
        p.clip(self.clip);
    }
}

/// Draw `child` under `placement`: save, enter the child's coordinates and
/// clip (composed with whatever is current), render, restore.
pub fn render_child(p: &mut dyn Painter, placement: &Placement, child: &dyn View) {
    p.save();
    placement.enter(p);
    child.render(p);
    p.restore();
}

/// What [Router::route] did with one event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Routed<K> {
    /// The child the event was delivered to (the last one for a frame), or
    /// `None` if it went to no child.
    pub child: Option<K>,
    /// The child's reply (merged over all children for a frame), its damage
    /// in parent coordinates.
    pub reply: Reply,
}

impl<K> Routed<K> {
    fn none() -> Self {
        Routed {
            child: None,
            reply: Reply::default(),
        }
    }
}

/// Capture, focus and redraw bookkeeping for one parent's children. `K` is
/// whatever the parent uses to name a child (usually a small enum).
#[derive(Debug, Clone)]
pub struct Router<K> {
    captures: Vec<(PointerId, K)>,
    focus: Option<K>,
    dirty: Vec<K>,
}

impl<K> Default for Router<K> {
    fn default() -> Self {
        Router {
            captures: Vec::new(),
            focus: None,
            dirty: Vec::new(),
        }
    }
}

impl<K: Copy + PartialEq> Router<K> {
    /// A router with no captures, no focus and nothing dirty.
    pub fn new() -> Self {
        Self::default()
    }

    /// The child with keyboard focus.
    pub fn focus(&self) -> Option<K> {
        self.focus
    }

    /// Move focus (the parent's policy, e.g. Tab or a click on itself).
    pub fn set_focus(&mut self, focus: Option<K>) {
        self.focus = focus;
    }

    /// The child holding contact `id`, if captured.
    pub fn captured(&self, id: PointerId) -> Option<K> {
        self.captures
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, k)| *k)
    }

    /// Contacts currently captured, with their children.
    pub fn captures(&self) -> &[(PointerId, K)] {
        &self.captures
    }

    /// Children that asked for a redraw or a frame since the last call.
    pub fn take_dirty(&mut self) -> Vec<K> {
        std::mem::take(&mut self.dirty)
    }

    /// Children that asked for a redraw or a frame (without clearing).
    pub fn dirty(&self) -> &[K] {
        &self.dirty
    }

    /// Mark a child dirty (the parent changed it directly).
    pub fn mark_dirty(&mut self, child: K) {
        if !self.dirty.contains(&child) {
            self.dirty.push(child);
        }
    }

    fn note(&mut self, child: K, reply: Reply) {
        if reply.redraw || reply.next_frame {
            self.mark_dirty(child);
        }
    }

    /// The topmost child in `children` (back to front) whose placement hits
    /// parent point `p`, and `p` in its coordinates.
    pub fn hit(children: &[(K, Placement)], p: Point) -> Option<(K, Point)> {
        children
            .iter()
            .rev()
            .find_map(|(k, pl)| pl.hit(p).map(|c| (*k, c)))
    }

    /// Route one event in parent coordinates to a child. `children` lists
    /// each child and its placement in paint order (back to front);
    /// `deliver` dispatches the mapped event to the named child and returns
    /// its reply. See the module documentation for the rules.
    pub fn route(
        &mut self,
        event: Event<'_>,
        children: &[(K, Placement)],
        now: Duration,
        mut deliver: impl FnMut(K, Event<'_>, Duration) -> Reply,
    ) -> Routed<K> {
        let placement = |k: K| children.iter().find(|(c, _)| *c == k).map(|(_, p)| *p);
        let to_parent = |k: K, d: Damage| placement(k).map_or(d, |pl| pl.damage_to_parent(d));
        let mut send = |this: &mut Self, k: K, e: Event<'_>| {
            let reply = deliver(k, e, now);
            this.note(k, reply);
            let reply = reply.map_damage(|d| to_parent(k, d));
            Routed {
                child: Some(k),
                reply,
            }
        };
        match event {
            Event::Pointer(sample) => {
                if let Some(k) = self.captured(sample.id) {
                    let Some(at) = placement(k).and_then(|pl| pl.to_child(sample.at)) else {
                        // The child is gone: forget the contact.
                        self.captures.retain(|(i, _)| *i != sample.id);
                        return Routed::none();
                    };
                    let mapped = PointerSample { at, ..sample };
                    let r = send(self, k, Event::Pointer(mapped));
                    if matches!(sample.phase, PointerPhase::Up | PointerPhase::Cancel) {
                        self.captures.retain(|(i, _)| *i != sample.id);
                    }
                    return r;
                }
                if sample.phase != PointerPhase::Down {
                    // Hover, or the tail of a contact no child claimed:
                    // the child under it sees it, uncaptured.
                    return match Self::hit(children, sample.at) {
                        Some((k, at)) => {
                            send(self, k, Event::Pointer(PointerSample { at, ..sample }))
                        }
                        None => Routed::none(),
                    };
                }
                let Some((k, at)) = Self::hit(children, sample.at) else {
                    return Routed::none();
                };
                let r = send(self, k, Event::Pointer(PointerSample { at, ..sample }));
                if r.reply.handled || r.reply.capture {
                    self.focus = Some(k);
                }
                if r.reply.capture {
                    self.captures.retain(|(i, _)| *i != sample.id);
                    self.captures.push((sample.id, k));
                }
                r
            }
            Event::Predicted { id, points } => {
                let Some(k) = self.captured(id) else {
                    return Routed::none();
                };
                let Some(m) = placement(k).and_then(|pl| pl.to_parent.invert()) else {
                    return Routed::none();
                };
                let mapped: Vec<Point> = points.iter().map(|p| m.apply(*p)).collect();
                send(
                    self,
                    k,
                    Event::Predicted {
                        id,
                        points: &mapped,
                    },
                )
            }
            Event::Click(at) => match Self::hit(children, at) {
                Some((k, c)) => {
                    let r = send(self, k, Event::Click(c));
                    if r.reply.handled {
                        self.focus = Some(k);
                    }
                    r
                }
                None => Routed::none(),
            },
            Event::Zoom { anchor, factor } => match Self::hit(children, anchor) {
                Some((k, c)) => send(self, k, Event::Zoom { anchor: c, factor }),
                None => Routed::none(),
            },
            Event::Key(_) | Event::ModifiedKey { .. } | Event::Text(_) => match self.focus {
                Some(k) if placement(k).is_some() => send(self, k, event),
                _ => Routed::none(),
            },
            Event::Scroll { delta } | Event::Pan { delta } | Event::PanEnd { velocity: delta } => {
                let Some(k) = self.focus else {
                    return Routed::none();
                };
                let Some(d) = placement(k).and_then(|pl| pl.vector_to_child(delta)) else {
                    return Routed::none();
                };
                let e = match event {
                    Event::Scroll { .. } => Event::Scroll { delta: d },
                    Event::Pan { .. } => Event::Pan { delta: d },
                    _ => Event::PanEnd { velocity: d },
                };
                send(self, k, e)
            }
            Event::Frame => {
                let mut out = Routed::none();
                for (k, _) in children {
                    let r = send(self, *k, Event::Frame);
                    out.child = Some(*k);
                    out.reply = out.reply.merge(r.reply);
                }
                out
            }
        }
    }

    /// Cancel every captured contact: each owner receives a `Cancel` sample
    /// for it (at `at`, in parent coordinates, mapped into the child) and the
    /// captures are released. Use on focus loss or when the parent itself
    /// takes the contact back.
    pub fn cancel_all(
        &mut self,
        template: PointerSample,
        children: &[(K, Placement)],
        now: Duration,
        mut deliver: impl FnMut(K, Event<'_>, Duration) -> Reply,
    ) -> Reply {
        let mut out = Reply::default();
        for (id, k) in std::mem::take(&mut self.captures) {
            let placement = children.iter().find(|(c, _)| *c == k).map(|(_, pl)| *pl);
            let at = placement
                .and_then(|pl| pl.to_child(template.at))
                .unwrap_or(template.at);
            let s = PointerSample {
                id,
                phase: PointerPhase::Cancel,
                at,
                ..template
            };
            let r = deliver(k, Event::Pointer(s), now);
            self.note(k, r);
            out = out.merge(r.map_damage(|d| placement.map_or(d, |pl| pl.damage_to_parent(d))));
        }
        out
    }

    /// Forget a child (removed by the parent): its captures and focus go.
    pub fn forget(&mut self, child: K) {
        self.captures.retain(|(_, k)| *k != child);
        self.dirty.retain(|k| *k != child);
        if self.focus == Some(child) {
            self.focus = None;
        }
    }
}

/// Deliver `event` to `view` through [dispatch]; a convenience for the
/// `deliver` callback when children are reachable as `&mut dyn View`.
pub fn deliver(view: &mut dyn View, event: Event<'_>, now: Duration) -> Reply {
    dispatch(view, event, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::{states, Clip, Op, Surface};
    use crate::{PointerKind, Rgba};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Kid {
        Back,
        Front,
    }

    /// A child that fills its bounds and claims every contact.
    #[derive(Default)]
    struct Probe {
        log: Vec<String>,
        capture: bool,
    }
    impl View for Probe {
        fn render(&self, p: &mut dyn Painter) {
            p.fill(Rect(-10., -10., 1000., 1000.), [1, 2, 3, 255] as Rgba);
        }
        fn on_click(&mut self, at: Point, _: Duration) -> Reply {
            self.log.push(format!("click {} {}", at.0, at.1));
            Reply {
                handled: true,
                redraw: true,
                ..Reply::default()
            }
        }
        fn on_key(&mut self, k: &str, _: Duration) -> Reply {
            self.log.push(format!("key {k}"));
            Reply {
                handled: true,
                ..Reply::default()
            }
        }
        fn on_text(&mut self, e: crate::TextEdit<'_>, _: Duration) -> Reply {
            self.log.push(format!("{e:?}"));
            Reply::default()
        }
        fn on_pan(&mut self, d: Point, _: Duration) -> Reply {
            self.log.push(format!("pan {} {}", d.0, d.1));
            Reply::default()
        }
        fn on_pointer(&mut self, s: PointerSample, _: Duration) -> Reply {
            self.log
                .push(format!("{:?} {} {}", s.phase, s.at.0, s.at.1));
            Reply {
                handled: true,
                capture: self.capture && s.phase == PointerPhase::Down,
                redraw: true,
                ..Reply::default()
            }
        }
    }

    fn kids() -> [(Kid, Placement); 2] {
        [
            (Kid::Back, Placement::at(Point(10., 10.), (100., 100.))),
            (
                Kid::Front,
                Placement::new(
                    Affine::scale(2., 2.).then(Affine::translate(80., 80.)),
                    Rect(0., 0., 20., 20.),
                ),
            ),
        ]
    }

    fn sample(phase: PointerPhase, at: Point) -> PointerSample {
        PointerSample::new(PointerId(7), PointerKind::Mouse, phase, at)
    }

    struct Pair {
        back: Probe,
        front: Probe,
    }
    impl Pair {
        fn get(&mut self, k: Kid) -> &mut Probe {
            match k {
                Kid::Back => &mut self.back,
                Kid::Front => &mut self.front,
            }
        }
    }

    #[test]
    fn a_child_inherits_the_parent_transform_and_clip() {
        let mut s = Surface::default();
        {
            let mut p = s.painter();
            p.save();
            p.concat(Affine::translate(5., 0.));
            p.clip(Rect(0., 0., 50., 50.));
            render_child(&mut p, &kids()[1].1, &Probe::default());
            p.restore();
        }
        let st = states(&s.ops);
        let fill = s
            .ops
            .iter()
            .position(|o| matches!(o, Op::Fill(..)))
            .unwrap();
        let at = &st[fill];
        // Child point (1, 1) -> scale 2, + 80, + 5.
        assert_eq!(at.matrix.apply(Point(1., 1.)), Point(87., 82.));
        assert_eq!(at.clips.len(), 2);
        assert!(matches!(at.clips[0], Clip::Rect(_, Rect(0., 0., 50., 50.))));
        assert!(matches!(at.clips[1], Clip::Rect(_, Rect(0., 0., 20., 20.))));
        assert_eq!(s.ops.last(), Some(&Op::Restore));
    }

    #[test]
    fn a_childs_damage_reaches_the_parent_in_its_coordinates() {
        let kids = kids();
        let mut r = Router::new();
        let mut click = |damage: Damage| {
            let e = Event::Click(Point(90., 90.));
            let o = r.route(e, &kids, Duration::ZERO, |_, _, _| Reply::repaint(damage));
            assert_eq!(o.child, Some(Kid::Front));
            o.reply.damage
        };
        let at = |x, y, w, h| Damage::rect(Rect(x, y, w, h), 0.);
        // Scale 2, + 80; what sticks out of the child is clipped.
        assert_eq!(click(at(5., 5., 5., 5.)), at(90., 90., 10., 10.));
        assert_eq!(click(at(15., -5., 90., 10.)), at(110., 80., 10., 10.));
        assert!(click(at(30., 30., 5., 5.)).is_none());
        assert_eq!(click(Damage::All), Damage::All);
    }

    #[test]
    fn topmost_child_gets_clicks_and_focus_follows() {
        let kids = kids();
        let mut r = Router::new();
        let mut pair = Pair {
            back: Probe::default(),
            front: Probe::default(),
        };
        // Overlap (90, 90): front is topmost.
        let o = r.route(
            Event::Click(Point(90., 90.)),
            &kids,
            Duration::ZERO,
            |k, e, t| dispatch(pair.get(k), e, t),
        );
        assert_eq!(o.child, Some(Kid::Front));
        assert_eq!(pair.front.log, ["click 5 5"]);
        assert_eq!(r.focus(), Some(Kid::Front));
        // Back only.
        r.route(
            Event::Click(Point(20., 30.)),
            &kids,
            Duration::ZERO,
            |k, e, t| dispatch(pair.get(k), e, t),
        );
        assert_eq!(pair.back.log, ["click 10 20"]);
        assert_eq!(r.focus(), Some(Kid::Back));
        r.route(Event::Key("+"), &kids, Duration::ZERO, |k, e, t| {
            dispatch(pair.get(k), e, t)
        });
        assert_eq!(pair.back.log.last().unwrap(), "key +");
        // Outside everything: nobody.
        let o = r.route(
            Event::Click(Point(500., 5.)),
            &kids,
            Duration::ZERO,
            |k, e, t| dispatch(pair.get(k), e, t),
        );
        assert_eq!(o.child, None);
        let mut dirty = r.take_dirty();
        dirty.sort_by_key(|k| *k as u8);
        assert_eq!(dirty, [Kid::Back, Kid::Front]);
        assert!(r.take_dirty().is_empty());
    }

    #[test]
    fn a_captured_drag_crosses_children_and_cancel_ends_it() {
        let kids = kids();
        let mut r = Router::new();
        let mut pair = Pair {
            back: Probe {
                capture: true,
                ..Probe::default()
            },
            front: Probe::default(),
        };
        let mut go = |r: &mut Router<Kid>, e: Event<'_>| {
            r.route(e, &kids, Duration::ZERO, |k, e, t| {
                dispatch(pair.get(k), e, t)
            })
        };
        let d = go(
            &mut r,
            Event::Pointer(sample(PointerPhase::Down, Point(20., 20.))),
        );
        assert!(d.reply.capture);
        assert_eq!(r.captured(PointerId(7)), Some(Kid::Back));
        // Over the front child, then outside the parent entirely.
        go(
            &mut r,
            Event::Pointer(sample(PointerPhase::Move, Point(90., 90.))),
        );
        go(
            &mut r,
            Event::Pointer(sample(PointerPhase::Move, Point(-50., 400.))),
        );
        go(
            &mut r,
            Event::Pointer(sample(PointerPhase::Cancel, Point(-50., 400.))),
        );
        assert!(r.captures().is_empty());
        assert_eq!(
            pair.back.log,
            ["Down 10 10", "Move 80 80", "Move -60 390", "Cancel -60 390"]
        );
        assert!(pair.front.log.is_empty());
        // cancel_all also ends a live capture.
        let mut back = Probe {
            capture: true,
            ..Probe::default()
        };
        let mut r2 = Router::new();
        r2.route(
            Event::Pointer(sample(PointerPhase::Down, Point(20., 20.))),
            &kids,
            Duration::ZERO,
            |_, e, t| dispatch(&mut back, e, t),
        );
        r2.cancel_all(
            sample(PointerPhase::Move, Point(15., 15.)),
            &kids,
            Duration::ZERO,
            |_, e, t| dispatch(&mut back, e, t),
        );
        assert!(r2.captures().is_empty());
        assert_eq!(back.log, ["Down 10 10", "Cancel 5 5"]);
    }

    #[test]
    fn positionless_events_go_to_focus_mapped() {
        let kids = kids();
        let mut r = Router::new();
        let mut pair = Pair {
            back: Probe::default(),
            front: Probe::default(),
        };
        let o = r.route(
            Event::Pan {
                delta: Point(4., 6.),
            },
            &kids,
            Duration::ZERO,
            |k, e, t| dispatch(pair.get(k), e, t),
        );
        assert_eq!(o.child, None);
        r.set_focus(Some(Kid::Front));
        r.route(
            Event::Pan {
                delta: Point(4., 6.),
            },
            &kids,
            Duration::ZERO,
            |k, e, t| dispatch(pair.get(k), e, t),
        );
        let edit = Event::Text(crate::TextEdit::Finish);
        r.route(edit, &kids, Duration::ZERO, |k, e, t| {
            dispatch(pair.get(k), e, t)
        });
        assert_eq!(pair.front.log, ["pan 2 3", "Finish"]);
        assert_eq!(kids[1].1.bounds(), Rect(80., 80., 40., 40.));
    }
}
