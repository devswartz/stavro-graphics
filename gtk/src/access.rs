//! The area's `AccessTree` on AT-SPI (through GTK's accessibility layer).
//!
//! GTK 4.14 exposes AT-SPI actions only for widgets: its action vtable lists
//! a widget's own *enabled*, parameterless actions, and a custom
//! `GtkAccessible` that is not a widget gets a role and a name but no
//! actions. So every node of the tree is a lightweight child widget, nested
//! as the tree is (the root under the area, words under their lyric line):
//!
//! - it draws nothing, takes no pointer input (`can-target` off) and never
//!   takes keyboard focus, so the area still gets every event;
//! - it carries the node's role (set at construction), label, description,
//!   heading level and selected state;
//! - it is allocated at the node's bounds, so AT-SPI extents follow zoom,
//!   pan and rewrap;
//! - it installs one action per `AccessAction` (`node.click`, `node.focus`,
//!   `node.increment`, `node.decrement`, `node.scroll-into-view`), enabled
//!   only where the node accepts it; each runs `ChartArea::access_action`;
//! - text inputs implement `GtkAccessibleText` (value, caret, selection).
//!
//! Nodes are matched by id across rebuilds: the same ids, roles and parents
//! update in place; anything else rebuilds the widgets.

use crate::area::StavroArea;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene};
use stavro_application::access::{AccessAction, AccessNode, AccessRole, AccessTree};
use stavro_graphics::Rect;
use std::cell::{Cell, RefCell};

thread_local! {
    static NODES: Cell<usize> = const { Cell::new(0) };
}

/// Node widgets alive in the process (constructed and not yet finalized).
pub fn nodes_alive() -> usize {
    NODES.with(Cell::get)
}

const ACTIONS: [(AccessAction, &str); 5] = [
    (AccessAction::Click, "node.click"),
    (AccessAction::Focus, "node.focus"),
    (AccessAction::Increment, "node.increment"),
    (AccessAction::Decrement, "node.decrement"),
    (AccessAction::ScrollIntoView, "node.scroll-into-view"),
];

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct NodeWidget {
        pub node: RefCell<Option<AccessNode>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NodeWidget {
        const NAME: &'static str = "StavroAccessNode";
        type Type = super::NodeWidget;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::AccessibleText,);

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("stavro-node");
            for (action, name) in ACTIONS {
                klass.install_action(name, None, move |w, _, _| w.run(action));
            }
        }
    }

    impl ObjectImpl for NodeWidget {
        fn constructed(&self) {
            self.parent_constructed();
            NODES.with(|n| n.set(n.get() + 1));
            let w = self.obj();
            w.set_can_target(false);
            w.set_focusable(false);
            w.set_can_focus(false);
        }

        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl Drop for NodeWidget {
        fn drop(&mut self) {
            NODES.with(|n| n.set(n.get() - 1));
        }
    }

    impl WidgetImpl for NodeWidget {
        fn measure(&self, _o: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, _w: i32, _h: i32, _baseline: i32) {
            let origin = self.obj().bounds().map_or((0., 0.), |r| (r.0, r.1));
            allocate_children(self.obj().upcast_ref(), origin);
        }

        fn snapshot(&self, _snapshot: &gtk::Snapshot) {}
    }

    impl AccessibleTextImpl for NodeWidget {
        fn contents(&self, start: u32, end: u32) -> Option<glib::Bytes> {
            let text = self.obj().text_value();
            let chars: Vec<char> = text.chars().collect();
            let end = (end as usize).min(chars.len());
            let start = (start as usize).min(end);
            let s: String = chars[start..end].iter().collect();
            Some(glib::Bytes::from_owned(s.into_bytes()))
        }

        fn caret_position(&self) -> u32 {
            self.obj().text_offsets().0
        }

        fn selection(&self) -> Vec<gtk::AccessibleTextRange> {
            match self.obj().text_offsets().1 {
                Some((a, b)) => vec![gtk::AccessibleTextRange::new(a as usize, (b - a) as usize)],
                None => Vec::new(),
            }
        }
    }
}

glib::wrapper! {
    pub struct NodeWidget(ObjectSubclass<imp::NodeWidget>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::AccessibleText, gtk::Buildable, gtk::ConstraintTarget;
}

pub fn gtk_role(role: AccessRole) -> gtk::AccessibleRole {
    match role {
        AccessRole::Document => gtk::AccessibleRole::Document,
        AccessRole::Group => gtk::AccessibleRole::Group,
        AccessRole::Heading { .. } => gtk::AccessibleRole::Heading,
        AccessRole::StaticText => gtk::AccessibleRole::Paragraph,
        AccessRole::Button => gtk::AccessibleRole::Button,
        AccessRole::Image | AccessRole::Figure => gtk::AccessibleRole::Img,
        AccessRole::TextInput => gtk::AccessibleRole::TextBox,
    }
}

fn char_offset(s: &str, byte: usize) -> u32 {
    let mut b = byte.min(s.len());
    while !s.is_char_boundary(b) {
        b -= 1;
    }
    s[..b].chars().count() as u32
}

impl NodeWidget {
    fn new(node: &AccessNode) -> Self {
        let w: Self = glib::Object::builder()
            .property("accessible-role", gtk_role(node.role))
            .build();
        w.set(node, None);
        w
    }

    fn text_value(&self) -> String {
        match self.imp().node.borrow().as_ref() {
            Some(AccessNode { text: Some(t), .. }) => t.value.clone(),
            Some(n) => n.label.clone(),
            None => String::new(),
        }
    }

    /// Caret and selection in characters.
    fn text_offsets(&self) -> (u32, Option<(u32, u32)>) {
        match self.imp().node.borrow().as_ref() {
            Some(AccessNode { text: Some(t), .. }) => (
                char_offset(&t.value, t.caret),
                t.selection
                    .map(|(a, b)| (char_offset(&t.value, a), char_offset(&t.value, b))),
            ),
            _ => (0, None),
        }
    }

    /// Apply `node`, given what was applied before (None when fresh).
    fn set(&self, node: &AccessNode, old: Option<&AccessNode>) {
        if old == Some(node) {
            return;
        }
        if old.map(|o| &o.label) != Some(&node.label) {
            self.update_property(&[gtk::accessible::Property::Label(&node.label)]);
        }
        if old.map(|o| &o.description) != Some(&node.description) {
            self.update_property(&[gtk::accessible::Property::Description(&node.description)]);
        }
        if let AccessRole::Heading { level } = node.role {
            if old.is_none() {
                self.update_property(&[gtk::accessible::Property::Level(i32::from(level))]);
            }
        }
        if node.role == AccessRole::TextInput && old.is_none() {
            self.update_property(&[gtk::accessible::Property::MultiLine(true)]);
        }
        if node.role == AccessRole::Button && old.map(|o| o.selected) != Some(node.selected) {
            self.update_state(&[gtk::accessible::State::Selected(Some(node.selected))]);
        }
        if old.map(|o| o.actions) != Some(node.actions) {
            for (action, name) in ACTIONS {
                self.action_set_enabled(name, node.actions.contains(action));
            }
        }
        let text_changed = old.map(|o| &o.text) != Some(&node.text);
        self.imp().node.replace(Some(node.clone()));
        if old.is_some() && text_changed && node.text.is_some() {
            self.update_caret_position();
            self.update_selection_bound();
        }
    }

    fn bounds(&self) -> Option<Rect> {
        self.imp().node.borrow().as_ref().map(|n| n.bounds)
    }

    fn run(&self, action: AccessAction) {
        let Some(id) = self.imp().node.borrow().as_ref().map(|n| n.id) else {
            return;
        };
        let mut w: Option<gtk::Widget> = self.parent();
        while let Some(p) = w {
            if let Ok(area) = p.clone().downcast::<StavroArea>() {
                area.access_action(id, action);
                return;
            }
            w = p.parent();
        }
    }
}

/// Allocate `parent`'s node children at their bounds relative to `origin`
/// (the parent's own bounds' corner in area units).
fn allocate_children(parent: &gtk::Widget, origin: (f64, f64)) {
    let mut child = parent.first_child();
    while let Some(c) = child {
        if let Some(n) = c.downcast_ref::<NodeWidget>() {
            if let Some(r) = n.bounds() {
                let t = gtk::gsk::Transform::new().translate(&graphene::Point::new(
                    (r.0 - origin.0) as f32,
                    (r.1 - origin.1) as f32,
                ));
                c.allocate(
                    (r.2.ceil() as i32).max(1),
                    (r.3.ceil() as i32).max(1),
                    -1,
                    Some(t),
                );
            }
        }
        child = c.next_sibling();
    }
}

/// The area's node widgets and the tree they show.
#[derive(Default)]
pub struct Nodes {
    widgets: Vec<NodeWidget>,
    tree: AccessTree,
}

impl Nodes {
    pub fn clear(&mut self) {
        for w in self.widgets.drain(..) {
            if w.parent().is_some() {
                w.unparent();
            }
        }
        self.tree = AccessTree::default();
    }

    pub fn len(&self) -> usize {
        self.widgets.len()
    }

    pub fn tree(&self) -> &AccessTree {
        &self.tree
    }

    /// The widget showing node `label` with `role` (for the smoke run).
    pub fn find(&self, role: AccessRole, label: &str) -> Option<NodeWidget> {
        let i = self
            .tree
            .nodes
            .iter()
            .position(|n| n.role == role && n.label == label)?;
        self.widgets.get(i).cloned()
    }
}

/// Bring the node widgets in step with the area's tree. Returns true if
/// anything changed. The caller allocates (directly inside
/// `size_allocate`, else by queueing an allocation).
pub fn sync(area: &StavroArea) -> bool {
    let Some(tree) = area.with_core(|c| c.access_tree()) else {
        return false;
    };
    let mut held = area.imp().access.borrow_mut();
    if held.tree == tree {
        return false;
    }
    let same_shape = held.tree.nodes.len() == tree.nodes.len()
        && held
            .tree
            .nodes
            .iter()
            .zip(&tree.nodes)
            .all(|(a, b)| a.id == b.id && a.role == b.role && a.parent == b.parent);
    if same_shape {
        for (i, n) in tree.nodes.iter().enumerate() {
            let old = held.tree.nodes[i].clone();
            held.widgets[i].set(n, Some(&old));
        }
    } else {
        held.clear();
        for n in &tree.nodes {
            let w = NodeWidget::new(n);
            let parent = n
                .parent
                .and_then(|p| tree.nodes.iter().position(|m| m.id == p))
                .and_then(|i| held.widgets.get(i).cloned());
            match parent {
                Some(p) => w.set_parent(&p),
                None => w.set_parent(area),
            }
            held.widgets.push(w);
        }
    }
    held.tree = tree;
    true
}

/// Allocate the top-level node widgets (called from the area's
/// `size_allocate`; each node allocates its own children).
pub fn allocate(area: &StavroArea) {
    allocate_children(area.upcast_ref(), (0., 0.));
}
