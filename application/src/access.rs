//! Accessibility as plain data (M11).
//!
//! A [View](crate::View) describes what it shows as an [AccessTree]: nodes
//! in reading order, root first, each with a role, a label, its bounds in
//! view units (after the view's own zoom and pan, the same space as
//! [Event::Click](crate::Event::Click)) and the actions it accepts. A host
//! maps the tree onto its platform's accessibility API (AT-SPI through
//! GTK, UI Automation, NSAccessibility, ARIA in the DOM) and sends an
//! assistive technology's request back through
//! [View::on_access_action](crate::View::on_access_action).
//!
//! The tree is rebuilt on request and compared with `==`: a host that
//! keeps the previous tree can skip pushing an unchanged one to the OS.
//! Ids are chosen by the view and stay stable for the same content, so a
//! host can keep native objects across rebuilds.

use stavro_graphics::{Affine, Direction, Paragraph, Point, Rect};

/// A node's identity, chosen by the view and stable for the same content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AccessId(pub u64);

/// What a node is, in the small vocabulary every platform shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessRole {
    /// The root of a view's content.
    Document,
    /// A container with no semantics of its own (a card, a lyric line).
    Group,
    /// A heading; level 1 is the most important.
    Heading {
        /// The heading level, 1 being the most important.
        level: u8,
    },
    /// Read-only text.
    StaticText,
    /// Something that does one thing when activated.
    Button,
    /// A picture; its description says what it shows.
    Image,
    /// A drawing or diagram; its description says what it shows.
    Figure,
    /// Editable text; the node carries an [AccessText].
    TextInput,
}

/// A request an assistive technology can make of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessAction {
    /// Activate (press, follow).
    Click,
    /// Move keyboard focus to the node.
    Focus,
    /// Step a value up (for the document: zoom in).
    Increment,
    /// Step a value down (for the document: zoom out).
    Decrement,
    /// Scroll so the node is visible.
    ScrollIntoView,
}

impl AccessAction {
    /// Every action, in declaration order.
    pub const ALL: [AccessAction; 5] = [
        AccessAction::Click,
        AccessAction::Focus,
        AccessAction::Increment,
        AccessAction::Decrement,
        AccessAction::ScrollIntoView,
    ];

    fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

/// The set of actions a node accepts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AccessActions(u8);

impl AccessActions {
    /// The empty set.
    pub const NONE: AccessActions = AccessActions(0);

    /// The set holding exactly `actions`.
    pub fn of(actions: &[AccessAction]) -> AccessActions {
        actions
            .iter()
            .fold(AccessActions::NONE, |set, &a| set.with(a))
    }

    /// This set plus `action`.
    pub fn with(self, action: AccessAction) -> AccessActions {
        AccessActions(self.0 | action.bit())
    }

    /// Whether `action` is in the set.
    pub fn contains(self, action: AccessAction) -> bool {
        self.0 & action.bit() != 0
    }

    /// Whether the set has no actions.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The actions in [AccessAction::ALL] order.
    pub fn iter(self) -> impl Iterator<Item = AccessAction> {
        AccessAction::ALL
            .into_iter()
            .filter(move |&a| self.contains(a))
    }
}

/// The editable state of a [AccessRole::TextInput]. Offsets are UTF-8 byte
/// offsets into `value` on character boundaries; [AccessText::utf16]
/// converts one for platforms that count UTF-16 code units.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccessText {
    /// The whole text being edited.
    pub value: String,
    /// The insertion point.
    pub caret: usize,
    /// The selected range (start < end), if any.
    pub selection: Option<(usize, usize)>,
}

impl AccessText {
    /// `offset` in UTF-16 code units (clamped to the value, rounded down
    /// to a character boundary).
    pub fn utf16(&self, offset: usize) -> usize {
        let mut end = offset.min(self.value.len());
        while !self.value.is_char_boundary(end) {
            end -= 1;
        }
        self.value[..end].encode_utf16().count()
    }
}

/// One caret step of an [AccessTextRun]: a grapheme, or a hard line break
/// (which has no width).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AccessCharacter {
    /// UTF-8 length.
    pub len: usize,
    /// Distance from the run's leading edge (its right edge when `rtl`).
    pub at: f64,
    /// Advance width in view units; 0 for a line break.
    pub width: f64,
}

/// A piece of a text input's value on one line in one direction, for
/// platforms that ask where each character is. A node's runs are in text
/// order and cover its value; a line break belongs to the run it ends.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessTextRun {
    /// UTF-8 byte range in the value.
    pub range: std::ops::Range<usize>,
    /// The visual line it is on.
    pub line: usize,
    /// View units, the full height of the line.
    pub bounds: Rect,
    /// Whether the run reads right to left.
    pub rtl: bool,
    /// The run's caret steps in text order.
    pub characters: Vec<AccessCharacter>,
}

impl AccessTextRun {
    /// The most characters in one run (AccessKit counts them in a byte).
    pub const MAX_CHARACTERS: usize = 255;

    /// The runs of a laid-out paragraph. `to_view` maps paragraph to view
    /// units and must not rotate.
    pub fn of(para: &Paragraph, to_view: Affine) -> Vec<AccessTextRun> {
        let unit = |a: Point, b: Point| {
            let (a, b) = (to_view.apply(a), to_view.apply(b));
            Rect(a.0, a.1, b.0 - a.0, b.1 - a.1)
        };
        let mut out: Vec<AccessTextRun> = Vec::new();
        let mut rest = para.graphemes.iter().peekable();
        for (line, l) in para.lines.iter().enumerate() {
            let first = out.len();
            // Paragraph units: the open run's left and right edge.
            let mut edges = (l.left, l.left);
            let close = |out: &mut Vec<AccessTextRun>, e: (f64, f64)| {
                if let Some(r) = out.last_mut() {
                    r.bounds = unit(Point(e.0, l.top), Point(e.1, l.bottom));
                }
            };
            while let Some(g) = rest.next_if(|g| g.line == line) {
                let open = out.len() > first;
                let joins = open && {
                    let r = &out[out.len() - 1];
                    let touches = if r.rtl {
                        (g.x1 - edges.0).abs() < 0.01
                    } else {
                        (g.x0 - edges.1).abs() < 0.01
                    };
                    r.characters.len() < Self::MAX_CHARACTERS
                        && (g.newline || (r.rtl == g.rtl && touches))
                };
                if !joins {
                    if open {
                        close(&mut out, edges);
                    }
                    edges = if g.rtl { (g.x1, g.x1) } else { (g.x0, g.x0) };
                    out.push(AccessTextRun {
                        range: g.range.start..g.range.start,
                        line,
                        bounds: Rect(0., 0., 0., 0.),
                        rtl: g.rtl,
                        characters: Vec::new(),
                    });
                }
                let r = out.last_mut().expect("just pushed");
                let width = if g.newline { 0. } else { g.x1 - g.x0 };
                let k = unit(Point(0., 0.), Point(1., 1.)).2;
                r.characters.push(AccessCharacter {
                    len: g.range.len(),
                    at: (edges.1 - edges.0) * k,
                    width: width * k,
                });
                r.range.end = g.range.end;
                if r.rtl {
                    edges.0 -= width;
                } else {
                    edges.1 += width;
                }
            }
            // An empty line (after a final line break) is still a place for
            // the caret.
            if out.len() == first {
                out.push(AccessTextRun {
                    range: l.range.clone(),
                    line,
                    bounds: Rect(0., 0., 0., 0.),
                    rtl: para.base == Direction::Rtl,
                    characters: Vec::new(),
                });
            }
            close(&mut out, edges);
        }
        out
    }
}

/// One element of the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessNode {
    /// The node's identity, unique in its tree.
    pub id: AccessId,
    /// `None` only for the root.
    pub parent: Option<AccessId>,
    /// What kind of element it is.
    pub role: AccessRole,
    /// The name read out (a heading's text, a word, a button's title).
    pub label: String,
    /// More detail, read after the label (what an image or figure shows).
    pub description: String,
    /// Bounds in view units after the view's zoom and pan; they may lie
    /// partly or wholly outside the visible area.
    pub bounds: Rect,
    /// The requests it accepts.
    pub actions: AccessActions,
    /// Whether it has keyboard focus; [AccessTree::focus] must agree.
    pub focused: bool,
    /// Whether it is selected.
    pub selected: bool,
    /// Set for [AccessRole::TextInput] only.
    pub text: Option<AccessText>,
    /// Where the text is, if the view says ([AccessTextRun::of]).
    pub text_runs: Vec<AccessTextRun>,
}

impl AccessNode {
    /// A node with no description, actions, focus, selection or text.
    pub fn new(
        id: AccessId,
        parent: Option<AccessId>,
        role: AccessRole,
        label: impl Into<String>,
        bounds: Rect,
    ) -> AccessNode {
        AccessNode {
            id,
            parent,
            role,
            label: label.into(),
            description: String::new(),
            bounds,
            actions: AccessActions::NONE,
            focused: false,
            selected: false,
            text: None,
            text_runs: Vec::new(),
        }
    }
}

/// A view's accessible content: nodes in reading order, root first, and the
/// node with keyboard focus.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AccessTree {
    /// All nodes in reading order, root first.
    pub nodes: Vec<AccessNode>,
    /// The id of the focused node, if any.
    pub focus: Option<AccessId>,
}

/// Why a tree is malformed ([AccessTree::validate]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessTreeError {
    /// The first node has a parent, or a later one has none.
    Root,
    /// Two nodes share this id.
    DuplicateId(AccessId),
    /// A node's parent is missing or comes after it.
    Parent(AccessId),
    /// The focus names no node, or the focused flags disagree with it.
    Focus,
    /// A text input without text (or text on another role), offsets outside
    /// the value or off a character boundary, or runs that do not cover it.
    Text(AccessId),
}

impl AccessTree {
    /// An empty tree without focus.
    pub fn new() -> AccessTree {
        AccessTree::default()
    }

    /// Remove every node and the focus, keeping allocations for a rebuild.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.focus = None;
    }

    /// Append `node` (reading order) and return its id. A focused node
    /// becomes the tree's focus.
    pub fn push(&mut self, node: AccessNode) -> AccessId {
        let id = node.id;
        if node.focused {
            self.focus = Some(id);
        }
        self.nodes.push(node);
        id
    }

    /// The first node, which is the root of a valid tree.
    pub fn root(&self) -> Option<&AccessNode> {
        self.nodes.first()
    }

    /// The first node with this id (a linear search).
    pub fn get(&self, id: AccessId) -> Option<&AccessNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// The direct children of `id`, in reading order.
    pub fn children(&self, id: AccessId) -> impl Iterator<Item = &AccessNode> {
        self.nodes.iter().filter(move |n| n.parent == Some(id))
    }

    /// The first node in reading order with this role and label.
    pub fn find(&self, role: AccessRole, label: &str) -> Option<&AccessNode> {
        self.nodes
            .iter()
            .find(|n| n.role == role && n.label == label)
    }

    /// Check the shape hosts rely on: one root first, unique ids, every
    /// parent before its children, a consistent focus and valid text.
    pub fn validate(&self) -> Result<(), AccessTreeError> {
        let mut seen = std::collections::HashSet::new();
        for (i, n) in self.nodes.iter().enumerate() {
            match (i, n.parent) {
                (0, None) => {}
                (0, Some(_)) | (_, None) => return Err(AccessTreeError::Root),
                (_, Some(p)) if !seen.contains(&p) => return Err(AccessTreeError::Parent(n.id)),
                _ => {}
            }
            if !seen.insert(n.id) {
                return Err(AccessTreeError::DuplicateId(n.id));
            }
            if (n.role == AccessRole::TextInput) != n.text.is_some() {
                return Err(AccessTreeError::Text(n.id));
            }
            if let Some(t) = &n.text {
                let ok = |o: usize| o <= t.value.len() && t.value.is_char_boundary(o);
                let sel = t.selection.is_none_or(|(a, b)| a < b && ok(a) && ok(b));
                // Runs, when given, cover the value in order.
                let covered = n.text_runs.iter().try_fold(0, |at, r| {
                    let len: usize = r.characters.iter().map(|c| c.len).sum();
                    let fits = r.range.start == at && r.range.end == at + len && ok(r.range.end);
                    fits.then_some(r.range.end)
                });
                let runs = n.text_runs.is_empty() || covered == Some(t.value.len());
                if !ok(t.caret) || !sel || !runs {
                    return Err(AccessTreeError::Text(n.id));
                }
            }
        }
        let focused: Vec<_> = self
            .nodes
            .iter()
            .filter(|n| n.focused)
            .map(|n| n.id)
            .collect();
        match (self.focus, focused.as_slice()) {
            (None, []) => Ok(()),
            (Some(f), [g]) if f == *g => Ok(()),
            _ => Err(AccessTreeError::Focus),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AccessTree {
        let mut t = AccessTree::new();
        let root = t.push(AccessNode::new(
            AccessId(1),
            None,
            AccessRole::Document,
            "Chart",
            Rect(0., 0., 400., 300.),
        ));
        t.push(AccessNode::new(
            AccessId(2),
            Some(root),
            AccessRole::Heading { level: 1 },
            "Title",
            Rect(10., 10., 100., 20.),
        ));
        let mut word = AccessNode::new(
            AccessId(3),
            Some(root),
            AccessRole::Button,
            "lamp",
            Rect(10., 40., 30., 16.),
        );
        word.actions = AccessActions::of(&[AccessAction::Click]);
        t.push(word);
        let mut input = AccessNode::new(
            AccessId(4),
            Some(root),
            AccessRole::TextInput,
            "Text",
            Rect(10., 60., 200., 80.),
        );
        input.focused = true;
        input.text = Some(AccessText {
            value: "héllo".into(),
            caret: 3,
            selection: Some((0, 3)),
        });
        t.push(input);
        t
    }

    #[test]
    fn actions_are_a_set() {
        let a = AccessActions::of(&[AccessAction::Increment, AccessAction::Click]);
        assert!(a.contains(AccessAction::Click) && a.contains(AccessAction::Increment));
        assert!(!a.contains(AccessAction::Focus));
        assert_eq!(
            a.iter().collect::<Vec<_>>(),
            [AccessAction::Click, AccessAction::Increment]
        );
        assert!(AccessActions::NONE.is_empty() && !a.is_empty());
        assert_eq!(a.with(AccessAction::Click), a);
    }

    #[test]
    fn a_well_formed_tree_validates_and_navigates() {
        let t = sample();
        assert_eq!(t.validate(), Ok(()));
        assert_eq!(t.focus, Some(AccessId(4)));
        assert_eq!(t.root().unwrap().role, AccessRole::Document);
        assert_eq!(t.children(AccessId(1)).count(), 3);
        assert_eq!(t.find(AccessRole::Button, "lamp").unwrap().id, AccessId(3));
        assert_eq!(t.get(AccessId(2)).unwrap().label, "Title");
        assert_eq!(t.clone(), t);
    }

    #[test]
    fn malformed_trees_are_named() {
        let mut t = sample();
        t.nodes[2].id = AccessId(2);
        assert_eq!(t.validate(), Err(AccessTreeError::DuplicateId(AccessId(2))));

        let mut t = sample();
        t.nodes[1].parent = Some(AccessId(3));
        assert_eq!(t.validate(), Err(AccessTreeError::Parent(AccessId(2))));

        let mut t = sample();
        t.nodes[0].parent = Some(AccessId(9));
        assert_eq!(t.validate(), Err(AccessTreeError::Root));

        let mut t = sample();
        t.focus = Some(AccessId(3));
        assert_eq!(t.validate(), Err(AccessTreeError::Focus));

        let mut t = sample();
        t.nodes[3].text.as_mut().unwrap().caret = 2; // inside 'é'
        assert_eq!(t.validate(), Err(AccessTreeError::Text(AccessId(4))));

        let mut t = sample();
        let run = |range: std::ops::Range<usize>, line| AccessTextRun {
            characters: vec![AccessCharacter {
                len: range.len(),
                at: 0.,
                width: 5.,
            }],
            range,
            line,
            bounds: Rect(10., 60., 5., 16.),
            rtl: false,
        };
        t.nodes[3].text_runs = vec![run(0..3, 0), run(3..6, 1)];
        assert_eq!(t.validate(), Ok(()));
        t.nodes[3].text_runs.pop();
        assert_eq!(t.validate(), Err(AccessTreeError::Text(AccessId(4))));

        let mut t = sample();
        t.nodes[3].text = None;
        assert_eq!(t.validate(), Err(AccessTreeError::Text(AccessId(4))));
    }

    #[test]
    fn utf16_offsets_count_code_units() {
        let t = AccessText {
            value: "a😀b".into(),
            caret: 5,
            selection: None,
        };
        assert_eq!(t.utf16(0), 0);
        assert_eq!(t.utf16(1), 1);
        assert_eq!(t.utf16(5), 3);
        assert_eq!(t.utf16(6), 4);
        assert_eq!(t.utf16(99), 4);
        assert_eq!(t.utf16(3), 1); // inside the emoji: rounds down
    }

    #[test]
    fn clear_empties_the_tree() {
        let mut t = sample();
        t.clear();
        assert_eq!(t, AccessTree::default());
        assert_eq!(t.validate(), Ok(()));
    }
}
