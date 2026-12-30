//! An interactive view written against this crate's paths, as its
//! documentation asks: input, capture, focus, text, accessibility and frames
//! from here, and only drawing from the graphics crate.

use stavro_application::access::{
    AccessAction, AccessActions, AccessId, AccessNode, AccessRole, AccessTree,
};
use stavro_application::nest::{deliver, render_child, Router};
use stavro_application::{
    dispatch, Event, Modifiers, PointerId, PointerKind, PointerPhase, PointerSample, Reply,
    Session, TextEdit, TextTarget, View,
};
use stavro_graphics::nest::Placement;
use stavro_graphics::{Painter, Point, Rect};
use std::time::Duration;

/// Records a pen stroke and the text it is given.
#[derive(Default)]
struct Pad {
    stroke: Vec<(Point, Option<f64>)>,
    text: String,
}

impl View for Pad {
    fn render(&self, painter: &mut dyn Painter) {
        painter.fill(Rect(0., 0., 20., 20.), [0, 0, 0, 255]);
    }
    fn on_pointer(&mut self, s: PointerSample, _: Duration) -> Reply {
        self.stroke.push((s.at, s.pressure));
        Reply {
            handled: true,
            capture: s.phase == PointerPhase::Down,
            next_frame: s.phase == PointerPhase::Up,
            ..Reply::default()
        }
    }
    fn on_text(&mut self, edit: TextEdit<'_>, _: Duration) -> Reply {
        if let TextEdit::Commit { text, .. } = edit {
            self.text.push_str(text);
        }
        Reply {
            handled: true,
            ..Reply::default()
        }
    }
}

/// Holds one pad at (100, 50) and routes to it.
#[derive(Default)]
struct Page {
    pad: Pad,
    router: Router<u8>,
}

impl Page {
    fn placed() -> Placement {
        Placement::at(Point(100., 50.), (20., 20.))
    }
    fn route(&mut self, event: Event<'_>, now: Duration) -> Reply {
        let pad = &mut self.pad;
        let children = [(1, Self::placed())];
        let to_child = |_, e: Event<'_>, now| deliver(pad, e, now);
        self.router.route(event, &children, now, to_child).reply
    }
}

impl View for Page {
    fn render(&self, painter: &mut dyn Painter) {
        render_child(painter, &Self::placed(), &self.pad);
    }
    fn on_pointer(&mut self, s: PointerSample, now: Duration) -> Reply {
        self.route(Event::Pointer(s), now)
    }
    fn on_text(&mut self, edit: TextEdit<'_>, now: Duration) -> Reply {
        self.route(Event::Text(edit), now)
    }
    fn text_target(&self) -> Option<TextTarget> {
        self.router.focus()?;
        let end = self.pad.text.len();
        Some(TextTarget {
            value: self.pad.text.clone(),
            anchor: end,
            caret: end,
            marked: None,
            candidate: Rect(100., 50., 1., 20.),
        })
    }
    fn access(&self, tree: &mut AccessTree) {
        let all = Rect(0., 0., 200., 100.);
        let root = AccessNode::new(AccessId(0), None, AccessRole::Document, "Page", all);
        let root = tree.push(root);
        let at = Rect(100., 50., 20., 20.);
        let mut pad = AccessNode::new(AccessId(1), Some(root), AccessRole::Button, "Pad", at);
        pad.actions = AccessActions::of(&[AccessAction::Focus]);
        tree.push(pad);
    }
    fn on_access_action(&mut self, id: AccessId, action: AccessAction, _: Duration) -> Reply {
        let handled = id == AccessId(1) && action == AccessAction::Focus;
        if handled {
            self.router.set_focus(Some(1));
        }
        Reply {
            handled,
            ..Reply::default()
        }
    }
}

const NOW: Duration = Duration::from_millis(5);

fn pen(phase: PointerPhase, at: Point, pressure: f64) -> Event<'static> {
    let sample = PointerSample::new(PointerId(3), PointerKind::Pen, phase, at);
    Event::Pointer(sample.with_pressure(pressure))
}

#[test]
fn a_captured_pen_stroke_reaches_the_child_outside_its_bounds() {
    let mut session = Session::new(Page::default());
    let down = session.input(pen(PointerPhase::Down, Point(105., 55.), 0.25), NOW);
    assert!(down.handled && down.capture);
    session.input(pen(PointerPhase::Move, Point(150., 40.), 0.5), NOW);
    assert!(!session.wants_frame());
    session.input(pen(PointerPhase::Up, Point(151., 40.), 0.), NOW);
    assert!(session.wants_frame());
    assert_eq!(session.view().router.captures(), []);
    // Released: the same place no longer reaches the child.
    session.input(pen(PointerPhase::Move, Point(150., 40.), 0.5), NOW);
    let stroke = [
        (Point(5., 5.), Some(0.25)),
        (Point(50., -10.), Some(0.5)),
        (Point(51., -10.), Some(0.)),
    ];
    assert_eq!(session.view().pad.stroke, stroke);
}

#[test]
fn an_accessibility_action_moves_focus_and_text_follows_it() {
    let mut page = Page::default();
    let commit = Event::Text(TextEdit::Commit {
        text: "né",
        replace: None,
    });
    // Without focus the text goes nowhere.
    assert!(!dispatch(&mut page, commit, NOW).handled);
    assert_eq!(page.text_target(), None);

    let mut tree = AccessTree::new();
    page.access(&mut tree);
    assert_eq!(tree.validate(), Ok(()));
    let pad = tree.find(AccessRole::Button, "Pad").unwrap().id;
    assert!(!page.on_access_action(pad, AccessAction::Click, NOW).handled);
    assert!(page.on_access_action(pad, AccessAction::Focus, NOW).handled);

    assert!(dispatch(&mut page, commit, NOW).handled);
    let target = page.text_target().unwrap();
    assert_eq!((target.value.as_str(), target.selection()), ("né", (3, 3)));
}

#[test]
fn both_import_paths_name_the_same_items() {
    fn core_view(_: &dyn stavro_graphics::View) {}
    core_view(&Page::default());
    let _: stavro_graphics::Modifiers = Modifiers::SHIFT;
    let _: fn(stavro_graphics::access::AccessTree) -> AccessTree = |x| x;
    let _: fn(stavro_graphics::nest::Router<u8>) -> Router<u8> = |x| x;
    let _: fn(stavro_graphics::pointer::Tilt) -> stavro_application::pointer::Tilt = |x| x;
    let _: fn(stavro_graphics::VelocityTracker) -> stavro_application::VelocityTracker = |x| x;
    let _: fn(TextTarget) -> stavro_application::text_input::TextTarget = |x| x;
}
