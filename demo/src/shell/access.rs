//! The window's accessibility tree, as AccessKit data: the window, the
//! drawn toolbar's buttons (when the strip is shown) and the drawing area's
//! own tree below them. On Windows `accesskit_winit` hands it to UI
//! Automation; the mapping is plain data, so it is tested on every host.
//!
//! Bounds are physical pixels in the window's client area, as AccessKit
//! expects: area units are offset by the strip and multiplied by the
//! display scale, so they follow zoom, scroll, re-wrap and DPI changes.

use accesskit::{
    Action, Node, NodeId, Rect as AkRect, Role, Toggled, TreeId, TreeInfo, TreeUpdate,
};
use stavro_graphics::access::{AccessAction, AccessId, AccessRole, AccessTree};
use stavro_graphics::Rect;

pub const WINDOW: NodeId = NodeId(1);
pub const TOOLBAR: NodeId = NodeId(2);
const STRIP_BUTTON: u64 = 100;
const AREA: u64 = 1 << 32;

/// One drawn toolbar button for the tree.
pub struct StripButton {
    pub label: String,
    /// Strip units.
    pub bounds: Rect,
    pub enabled: bool,
    pub toggled: Option<bool>,
}

/// What an action request is aimed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Window,
    Strip(usize),
    Area(AccessId),
}

pub fn target(id: NodeId) -> Target {
    match id.0 {
        n if n >= AREA => Target::Area(AccessId(n - AREA)),
        n if n >= STRIP_BUTTON => Target::Strip((n - STRIP_BUTTON) as usize),
        _ => Target::Window,
    }
}

pub fn area_node(id: AccessId) -> NodeId {
    NodeId(AREA + id.0)
}

pub struct Frame<'a> {
    pub title: &'a str,
    /// Logical size of the client area.
    pub size: (f64, f64),
    pub scale: f64,
    /// Top of the drawing area in the client area (logical units).
    pub area_top: f64,
    pub strip: &'a [StripButton],
    pub area: &'a AccessTree,
    pub area_focused: bool,
}

fn px(r: Rect, top: f64, scale: f64) -> AkRect {
    AkRect {
        x0: r.0 * scale,
        y0: (r.1 + top) * scale,
        x1: (r.0 + r.2) * scale,
        y1: (r.1 + r.3 + top) * scale,
    }
}

/// The full tree (the proxy-based adapter needs a complete update).
pub fn tree(f: &Frame<'_>) -> TreeUpdate {
    let mut nodes = Vec::with_capacity(f.strip.len() + f.area.nodes.len() + 2);
    let mut window = Node::new(Role::Window);
    window.set_label(f.title);
    window.set_bounds(px(Rect(0., 0., f.size.0, f.size.1), 0., f.scale));
    if !f.strip.is_empty() {
        window.push_child(TOOLBAR);
        let mut bar = Node::new(Role::Toolbar);
        bar.set_label("Ink tools");
        bar.set_bounds(px(Rect(0., 0., f.size.0, f.area_top), 0., f.scale));
        for (i, b) in f.strip.iter().enumerate() {
            let id = NodeId(STRIP_BUTTON + i as u64);
            bar.push_child(id);
            let mut n = Node::new(Role::Button);
            n.set_label(b.label.as_str());
            n.set_bounds(px(b.bounds, 0., f.scale));
            if b.enabled {
                n.add_action(Action::Click);
            } else {
                n.set_disabled();
            }
            if let Some(t) = b.toggled {
                n.set_toggled(if t { Toggled::True } else { Toggled::False });
            }
            nodes.push((id, n));
        }
        nodes.push((TOOLBAR, bar));
    }
    let mut children: std::collections::HashMap<AccessId, Vec<NodeId>> = Default::default();
    for n in &f.area.nodes {
        if let Some(p) = n.parent {
            children.entry(p).or_default().push(area_node(n.id));
        }
    }
    for n in &f.area.nodes {
        if n.parent.is_none() {
            window.push_child(area_node(n.id));
        }
        let role = match n.role {
            AccessRole::Document => Role::Document,
            AccessRole::Heading { .. } => Role::Heading,
            AccessRole::StaticText => Role::Label,
            AccessRole::Button => Role::Button,
            AccessRole::Image => Role::Image,
            AccessRole::Figure => Role::Figure,
            AccessRole::Group => Role::Group,
            AccessRole::TextInput => Role::MultilineTextInput,
        };
        let mut node = Node::new(role);
        node.set_label(n.label.as_str());
        if let AccessRole::Heading { level } = n.role {
            node.set_level(usize::from(level));
        }
        if !n.description.is_empty() {
            node.set_description(n.description.as_str());
        }
        node.set_bounds(px(n.bounds, f.area_top, f.scale));
        for a in n.actions.iter() {
            node.add_action(match a {
                AccessAction::Click => Action::Click,
                AccessAction::Focus => Action::Focus,
                AccessAction::Increment => Action::Increment,
                AccessAction::Decrement => Action::Decrement,
                AccessAction::ScrollIntoView => Action::ScrollIntoView,
            });
        }
        if n.selected {
            node.set_selected(true);
        } else if n.role == AccessRole::Button {
            node.set_selected(false);
        }
        // UI Automation shows no selection state on a plain button, so a
        // selectable button is a toggle: Narrator says "pressed", and UIA's
        // Toggle pattern reads it and activates it (AccessKit sends Click).
        // AccessKit gives a stateful button no Invoke pattern.
        if n.role == AccessRole::Button {
            node.set_toggled(if n.selected {
                Toggled::True
            } else {
                Toggled::False
            });
        }
        if let Some(t) = &n.text {
            node.set_value(t.value.as_str());
        }
        if let Some(c) = children.remove(&n.id) {
            node.set_children(c);
        }
        nodes.push((area_node(n.id), node));
    }
    nodes.push((WINDOW, window));
    let focus = match (f.area_focused, f.area.focus, f.area.root()) {
        (true, Some(id), _) => area_node(id),
        (true, None, Some(root)) => area_node(root.id),
        _ => WINDOW,
    };
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(WINDOW)),
        tree_id: TreeId::ROOT,
        focus,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics::access::{AccessActions, AccessNode};

    #[test]
    fn tree_nests_strip_and_area_with_pixel_bounds() {
        let mut area = AccessTree::new();
        let root = area.push(AccessNode::new(
            AccessId(1),
            None,
            AccessRole::Document,
            "Chart",
            Rect(0., 0., 100., 50.),
        ));
        area.push(AccessNode::new(
            AccessId(5),
            Some(root),
            AccessRole::Heading { level: 1 },
            "Title",
            Rect(10., 10., 20., 5.),
        ));
        let mut word = AccessNode::new(
            AccessId(7),
            Some(root),
            AccessRole::Button,
            "voices",
            Rect(2., 3., 4., 5.),
        );
        word.actions = AccessActions::of(&[AccessAction::Click]);
        area.push(word);
        let strip = [StripButton {
            label: "Pen".into(),
            bounds: Rect(6., 6., 28., 28.),
            enabled: true,
            toggled: Some(true),
        }];
        let u = tree(&Frame {
            title: "Stavro Graphics M0",
            size: (100., 90.),
            scale: 2.,
            area_top: 40.,
            strip: &strip,
            area: &area,
            area_focused: true,
        });
        let get = |id: NodeId| &u.nodes.iter().find(|(i, _)| *i == id).unwrap().1;
        let n = |i| area_node(AccessId(i));
        assert_eq!(get(WINDOW).children(), &[TOOLBAR, n(1)]);
        assert_eq!(get(n(1)).children(), &[n(5), n(7)]);
        let b = get(n(7)).bounds().unwrap();
        assert_eq!((b.x0, b.y0, b.x1, b.y1), (4., 86., 12., 96.));
        assert!(get(n(7)).supports_action(Action::Click));
        assert_eq!(get(n(7)).is_selected(), Some(false));
        assert_eq!(get(n(7)).toggled(), Some(Toggled::False));
        assert_eq!(get(n(5)).level(), Some(1));
        assert_eq!(get(NodeId(STRIP_BUTTON)).toggled(), Some(Toggled::True));
        assert_eq!(u.focus, n(1));
        assert_eq!(target(n(7)), Target::Area(AccessId(7)));
        assert_eq!(target(NodeId(STRIP_BUTTON + 3)), Target::Strip(3));
        assert_eq!(target(WINDOW), Target::Window);
    }
}
