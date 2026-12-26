//! The accessibility tree of one open popup menu, as plain data.

use accesskit::{HasPopup, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};

const ROOT: NodeId = NodeId(0);

/// What a menu row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Runs a command.
    Action,
    /// Opens another menu.
    Submenu,
    /// Has a check mark, on or off.
    Check(bool),
    /// One of a group, chosen or not.
    Radio(bool),
}

/// One row of the menu.
#[derive(Clone, Debug)]
pub struct Row {
    /// The Win32 text: `&` marks the mnemonic, a tab starts the shortcut.
    pub text: String,
    pub kind: Kind,
    pub enabled: bool,
    /// Where Windows draws the row, from the popup's client origin.
    pub bounds: Option<Rect>,
}

/// Win32 menu text without its mnemonic marks (`&&` is a real ampersand).
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
        } else if let Some(next) = chars.next() {
            out.push(next);
        }
    }
    out
}

/// The menu called `name` with its `rows` by menu position (`None` is a
/// separator). The focus is the highlighted row, or the menu itself while no
/// row is highlighted.
pub fn tree(name: &str, rows: &[Option<Row>], highlighted: Option<usize>) -> TreeUpdate {
    let mut root = Node::new(Role::Menu);
    root.set_label(plain(name));
    let mut nodes = Vec::with_capacity(rows.len() + 1);
    let mut focus = ROOT;
    let mut area: Option<Rect> = None;
    for (i, row) in rows.iter().enumerate() {
        let Some(row) = row else { continue };
        let id = NodeId(i as u64 + 1);
        let mut node = Node::new(match row.kind {
            Kind::Action | Kind::Submenu => Role::MenuItem,
            Kind::Check(_) => Role::MenuItemCheckBox,
            Kind::Radio(_) => Role::MenuItemRadio,
        });
        let (label, shortcut) = match row.text.split_once('\t') {
            Some((label, shortcut)) => (label, Some(shortcut)),
            None => (row.text.as_str(), None),
        };
        node.set_label(plain(label));
        if let Some(s) = shortcut {
            node.set_keyboard_shortcut(s);
        }
        match row.kind {
            Kind::Check(on) | Kind::Radio(on) => node.set_toggled(Toggled::from(on)),
            Kind::Submenu => node.set_has_popup(HasPopup::Menu),
            Kind::Action => {}
        }
        if !row.enabled {
            node.set_disabled();
        }
        if let Some(b) = row.bounds {
            node.set_bounds(b);
            area = Some(area.map_or(b, |a| a.union(b)));
        }
        if highlighted == Some(i) {
            focus = id;
        }
        root.push_child(id);
        nodes.push((id, node));
    }
    if let Some(a) = area {
        root.set_bounds(a);
    }
    nodes.push((ROOT, root));
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(text: &str, kind: Kind, y: f64) -> Option<Row> {
        Some(Row {
            text: text.into(),
            kind,
            enabled: true,
            bounds: Some(Rect::new(3.0, y, 200.0, y + 20.0)),
        })
    }

    fn rows() -> Vec<Option<Row>> {
        let mut off = row("&Undo\tCtrl+Z", Kind::Action, 63.0);
        off.as_mut().unwrap().enabled = false;
        vec![
            row("Zoom &In\tCtrl+=", Kind::Action, 3.0),
            None,
            row("Pen && Ink", Kind::Radio(true), 23.0),
            row("Smooth", Kind::Check(false), 43.0),
            off,
            row("More", Kind::Submenu, 83.0),
        ]
    }

    fn node(t: &TreeUpdate, id: NodeId) -> &Node {
        &t.nodes.iter().find(|(i, _)| *i == id).unwrap().1
    }

    #[test]
    fn the_focus_is_the_highlighted_row_with_its_name_role_and_bounds() {
        let t = tree("&View", &rows(), Some(0));
        let n = node(&t, t.focus);
        assert_eq!(n.role(), Role::MenuItem);
        assert_eq!(n.label(), Some("Zoom In"));
        assert_eq!(n.keyboard_shortcut(), Some("Ctrl+="));
        assert_eq!(n.bounds(), Some(Rect::new(3.0, 3.0, 200.0, 23.0)));

        let t = tree("&View", &rows(), Some(2));
        let n = node(&t, t.focus);
        assert_eq!(n.role(), Role::MenuItemRadio);
        assert_eq!(n.label(), Some("Pen & Ink"));
        assert_eq!(n.toggled(), Some(Toggled::True));
    }

    #[test]
    fn without_a_highlighted_row_the_named_menu_has_the_focus() {
        // A separator cannot be highlighted; asking for one is no row either.
        for highlighted in [None, Some(1), Some(99)] {
            let t = tree("&View", &rows(), highlighted);
            let n = node(&t, t.focus);
            assert_eq!((n.role(), n.label()), (Role::Menu, Some("View")));
        }
    }

    #[test]
    fn every_row_but_the_separator_is_a_child_in_order() {
        let t = tree("View", &rows(), None);
        let root = node(&t, ROOT);
        let names: Vec<_> = root
            .children()
            .iter()
            .map(|id| node(&t, *id).label().unwrap())
            .collect();
        assert_eq!(names, ["Zoom In", "Pen & Ink", "Smooth", "Undo", "More"]);
        assert_eq!(root.bounds(), Some(Rect::new(3.0, 3.0, 200.0, 103.0)));
        let undo = node(&t, NodeId(5));
        assert!(undo.is_disabled());
        assert_eq!(undo.toggled(), None);
        assert_eq!(node(&t, NodeId(4)).toggled(), Some(Toggled::False));
        assert_eq!(node(&t, NodeId(6)).has_popup(), Some(HasPopup::Menu));
    }
}
