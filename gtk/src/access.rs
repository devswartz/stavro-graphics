//! The area's accessibility tree on AT-SPI.
//!
//! GTK 4.14 exposes AT-SPI actions only for widgets (its action vtable lists
//! a widget's own enabled, parameterless actions), and a custom
//! `GtkAccessible` that is not a widget gets roles and names but no actions.
//! So each node of the area's tree is a lightweight child widget of the
//! area: it draws nothing, takes no pointer input (`can-target` off) and no
//! keyboard focus, carries the node's role, label and states, is allocated
//! at the node's bounds (so AT-SPI extents follow zoom, pan and rewrap), and
//! installs `node.activate` (enabled only for nodes with an action), which
//! runs the node's action through the area. The text input also implements
//! `GtkAccessibleText`, so its status is readable as text.

use crate::area::StavroArea;
use crate::core::{Node, NodeRole};
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene};
use std::cell::RefCell;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct AccessNode {
        pub node: RefCell<Option<Node>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for AccessNode {
        const NAME: &'static str = "StavroAccessNode";
        type Type = super::AccessNode;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::AccessibleText,);

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("stavro-node");
            klass.install_action("node.activate", None, |node, _, _| node.activate_node());
        }
    }

    impl ObjectImpl for AccessNode {
        fn constructed(&self) {
            self.parent_constructed();
            let w = self.obj();
            w.set_can_target(false);
            w.set_focusable(false);
            w.set_can_focus(false);
        }
    }

    impl WidgetImpl for AccessNode {
        fn measure(&self, _o: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }
        fn snapshot(&self, _snapshot: &gtk::Snapshot) {}
    }

    impl AccessibleTextImpl for AccessNode {
        fn contents(&self, start: u32, end: u32) -> Option<glib::Bytes> {
            let text = self.obj().text();
            let chars: Vec<char> = text.chars().collect();
            let end = (end as usize).min(chars.len());
            let start = (start as usize).min(end);
            let s: String = chars[start..end].iter().collect();
            Some(glib::Bytes::from_owned(s.into_bytes()))
        }

        fn caret_position(&self) -> u32 {
            0
        }
    }
}

glib::wrapper! {
    pub struct AccessNode(ObjectSubclass<imp::AccessNode>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::AccessibleText, gtk::Buildable, gtk::ConstraintTarget;
}

fn gtk_role(role: NodeRole) -> gtk::AccessibleRole {
    match role {
        NodeRole::Heading(_) => gtk::AccessibleRole::Heading,
        NodeRole::Paragraph | NodeRole::LyricLine => gtk::AccessibleRole::Paragraph,
        NodeRole::Chord => gtk::AccessibleRole::Label,
        NodeRole::Word => gtk::AccessibleRole::Button,
        NodeRole::Staff => gtk::AccessibleRole::Img,
        NodeRole::TextInput => gtk::AccessibleRole::TextBox,
    }
}

impl AccessNode {
    fn new(node: &Node) -> Self {
        let w: Self = glib::Object::builder()
            .property("accessible-role", gtk_role(node.role))
            .build();
        w.set(node, true);
        w
    }

    fn text(&self) -> String {
        match self.imp().node.borrow().as_ref() {
            Some(n) if n.role == NodeRole::TextInput => n.description.clone(),
            Some(n) => n.label.clone(),
            None => String::new(),
        }
    }

    fn set(&self, node: &Node, fresh: bool) {
        let old = self.imp().node.replace(Some(node.clone()));
        if !fresh && old.as_ref() == Some(node) {
            return;
        }
        let o = old.as_ref();
        if fresh || o.map(|o| &o.label) != Some(&node.label) {
            self.update_property(&[gtk::accessible::Property::Label(&node.label)]);
        }
        if fresh || o.map(|o| &o.description) != Some(&node.description) {
            self.update_property(&[gtk::accessible::Property::Description(&node.description)]);
        }
        if let NodeRole::Heading(level) = node.role {
            self.update_property(&[gtk::accessible::Property::Level(i32::from(level))]);
        }
        if node.role == NodeRole::TextInput {
            self.update_property(&[gtk::accessible::Property::MultiLine(true)]);
        }
        if node.role == NodeRole::Word {
            self.update_state(&[gtk::accessible::State::Selected(Some(node.selected))]);
        }
        self.action_set_enabled("node.activate", node.action.is_some());
        if !fresh && node.role == NodeRole::TextInput {
            self.update_contents();
        }
    }

    fn update_contents(&self) {
        let n = self.text().chars().count() as u32;
        self.update_caret_position();
        let _ = n;
    }

    fn bounds(&self) -> Option<stavro_graphics::Rect> {
        self.imp().node.borrow().as_ref().map(|n| n.bounds)
    }

    fn activate_node(&self) {
        let id = match self.imp().node.borrow().as_ref() {
            Some(n) if n.action.is_some() => n.id.clone(),
            _ => return,
        };
        if let Some(area) = self.parent().and_then(|p| p.downcast::<StavroArea>().ok()) {
            area.access_action(&id);
        }
    }
}

/// The area's current node widgets.
#[derive(Default)]
pub struct Nodes {
    widgets: Vec<AccessNode>,
}

impl Nodes {
    pub fn clear(&mut self) {
        for w in self.widgets.drain(..) {
            w.unparent();
        }
    }
}

/// Bring the node widgets in step with the area's tree: the same ids and
/// roles update in place, anything else is rebuilt. The caller allocates
/// (directly inside `size_allocate`, else by queueing an allocation).
pub fn sync(area: &StavroArea) {
    let Some(nodes) = area.with_core(|c| c.access_nodes()) else {
        return;
    };
    let mut held = area.imp().access.borrow_mut();
    let same = held.widgets.len() == nodes.len()
        && held.widgets.iter().zip(&nodes).all(|(w, n)| {
            w.imp()
                .node
                .borrow()
                .as_ref()
                .is_some_and(|o| o.id == n.id && o.role == n.role)
        });
    if same {
        for (w, n) in held.widgets.iter().zip(&nodes) {
            w.set(n, false);
        }
    } else {
        held.clear();
        for n in &nodes {
            let w = AccessNode::new(n);
            w.set_parent(area);
            held.widgets.push(w);
        }
    }
}

/// Allocate each node widget at its bounds (called from the area's
/// `size_allocate`).
pub fn allocate(area: &StavroArea) {
    for w in area.imp().access.borrow().widgets.iter() {
        let Some(r) = w.bounds() else { continue };
        let t = gtk::gsk::Transform::new().translate(&graphene::Point::new(r.0 as f32, r.1 as f32));
        w.allocate(
            (r.2.ceil() as i32).max(1),
            (r.3.ceil() as i32).max(1),
            -1,
            Some(t),
        );
    }
}

/// Node widgets alive under an area (for the smoke run's live counts).
pub fn count(area: &StavroArea) -> usize {
    area.imp().access.borrow().widgets.len()
}
