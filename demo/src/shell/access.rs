//! The window's accessibility tree, as AccessKit data: the window, the
//! drawn toolbar's buttons (when the strip is shown) and the drawing area's
//! own tree below them. A window with native menus also lists them, since a
//! Win32 menu bar is not in the UI Automation tree of a window whose tree
//! the application provides. On Windows `accesskit_winit` hands it to UI
//! Automation; the mapping is plain data, so it is tested on every host.
//!
//! Bounds are physical pixels in the window's client area, as AccessKit
//! expects: area units are offset by the strip and multiplied by the
//! display scale, so they follow zoom, scroll, re-wrap and DPI changes.

use super::commands::{Item, Menu, MENUS};
use accesskit::{
    Action, ActionData, HasPopup, Node, NodeId, Rect as AkRect, Role, TextDirection, TextPosition,
    TextSelection, Toggled, TreeId, TreeInfo, TreeUpdate,
};
use stavro_application::access::{
    AccessAction, AccessId, AccessNode, AccessRole, AccessText, AccessTree,
};
use stavro_graphics::Rect;
use stavro_graphics_demo::area::ChartArea;
use stavro_graphics_demo::commands::Kind;
use stavro_graphics_demo::replay::OwnedEdit;

pub const WINDOW: NodeId = NodeId(1);
pub const TOOLBAR: NodeId = NodeId(2);
pub const MENU_BAR: NodeId = NodeId(3);
const STRIP_BUTTON: u64 = 100;
/// One node per menu, then `MENU_ROW + 100 * menu + row`.
const MENU: u64 = 1000;
const MENU_ROW: u64 = 2000;
const AREA: u64 = 1 << 32;
/// `TEXT_RUN + (id << 16) + run` for the runs of text node `id`.
const TEXT_RUN: u64 = 1 << 52;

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
    /// A menu of the menu bar, by its place in [MENUS].
    Menu(usize),
    /// A row of a menu.
    Row(usize, usize),
    Area(AccessId),
}

pub fn target(id: NodeId) -> Target {
    match id.0 {
        n if n >= TEXT_RUN => Target::Area(AccessId((n - TEXT_RUN) >> 16)),
        n if n >= AREA => Target::Area(AccessId(n - AREA)),
        n if n >= MENU_ROW => {
            let n = (n - MENU_ROW) as usize;
            Target::Row(n / 100, n % 100)
        }
        n if n >= MENU => Target::Menu((n - MENU) as usize),
        n if n >= STRIP_BUTTON => Target::Strip((n - STRIP_BUTTON) as usize),
        _ => Target::Window,
    }
}

pub fn area_node(id: AccessId) -> NodeId {
    NodeId(AREA + id.0)
}

fn run_node(id: AccessId, run: usize) -> NodeId {
    NodeId(TEXT_RUN + (id.0 << 16) + run as u64)
}

/// The native menus for the tree: each menu by name, and the rows of the
/// one an assistive technology expanded.
pub struct MenuBar<'a> {
    pub area: &'a ChartArea,
    pub expanded: Option<usize>,
}

pub struct Frame<'a> {
    /// Set when the window has native menus.
    pub menus: Option<MenuBar<'a>>,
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

fn toggled(on: bool) -> Toggled {
    if on {
        Toggled::True
    } else {
        Toggled::False
    }
}

/// The menu row at a [Target::Row].
pub fn menu_row(menu: usize, row: usize) -> Option<Item> {
    Some(MENUS.get(menu)?.items().get(row)?.1)
}

/// The menu bar's nodes. They have no bounds: only Windows knows where it
/// draws a native menu.
fn menu_bar(m: &MenuBar<'_>, nodes: &mut Vec<(NodeId, Node)>) {
    let mut bar = Node::new(Role::MenuBar);
    bar.set_label("Menu bar");
    for (i, menu) in MENUS.iter().enumerate() {
        let id = NodeId(MENU + i as u64);
        bar.push_child(id);
        let open = m.expanded == Some(i);
        let mut n = Node::new(Role::MenuItem);
        let (name, key) = title(*menu);
        n.set_label(name);
        n.set_access_key(key);
        n.set_has_popup(HasPopup::Menu);
        n.set_expanded(open);
        n.add_action(Action::Click);
        n.add_action(if open {
            Action::Collapse
        } else {
            Action::Expand
        });
        let rows = if open { menu.items() } else { Vec::new() };
        for (r, (_, item)) in rows.into_iter().enumerate() {
            let id = NodeId(MENU_ROW + (i * 100 + r) as u64);
            n.push_child(id);
            let mut row = Node::new(match item.kind() {
                Kind::Action => Role::MenuItem,
                Kind::Check => Role::MenuItemCheckBox,
                Kind::Radio => Role::MenuItemRadio,
            });
            row.set_label(item.label());
            if let Some(s) = item.shortcut_text() {
                row.set_keyboard_shortcut(s);
            }
            let (enabled, checked) = item.state(m.area);
            if item.kind() != Kind::Action {
                row.set_toggled(toggled(checked));
            }
            if enabled {
                row.add_action(Action::Click);
            } else {
                row.set_disabled();
            }
            nodes.push((id, row));
        }
        nodes.push((id, n));
    }
    nodes.push((MENU_BAR, bar));
}

/// A menu's name and its Alt key (`"&File"`: `File`, `Alt+F`).
fn title(menu: Menu) -> (String, String) {
    let t = menu.title();
    let key = t.split_once('&').and_then(|(_, k)| k.chars().next());
    let key = key.map_or(String::new(), |k| format!("Alt+{k}"));
    (t.replace('&', ""), key)
}

/// The text of `n` as AccessKit text runs (UI Automation's Text pattern)
/// and, while it has focus, its caret or selection.
fn text_runs(f: &Frame<'_>, n: &AccessNode, t: &AccessText, nodes: &mut Vec<(NodeId, Node)>) {
    let Some((_, parent)) = nodes.last_mut() else {
        return;
    };
    for a in [
        Action::SetTextSelection,
        Action::SetValue,
        Action::ReplaceSelectedText,
    ] {
        parent.add_action(a);
    }
    parent.set_children(
        (0..n.text_runs.len())
            .map(|i| run_node(n.id, i))
            .collect::<Vec<_>>(),
    );
    if n.focused {
        let (from, to) = t.selection.unwrap_or((t.caret, t.caret));
        let other = if t.caret == from { to } else { from };
        if let (Some(anchor), Some(focus)) = (position(n, other), position(n, t.caret)) {
            parent.set_text_selection(TextSelection { anchor, focus });
        }
    }
    let mut after_space = true;
    for (i, r) in n.text_runs.iter().enumerate() {
        let text = &t.value[r.range.clone()];
        let mut run = Node::new(Role::TextRun);
        run.set_value(text);
        run.set_bounds(px(r.bounds, f.area_top, f.scale));
        run.set_text_direction(if r.rtl {
            TextDirection::RightToLeft
        } else {
            TextDirection::LeftToRight
        });
        let same_line = |j: Option<usize>| {
            j.filter(|&j| n.text_runs.get(j).is_some_and(|o| o.line == r.line))
                .map(|j| run_node(n.id, j))
        };
        if let Some(id) = same_line(i.checked_sub(1)) {
            run.set_previous_on_line(id);
        }
        if let Some(id) = same_line(Some(i + 1)) {
            run.set_next_on_line(id);
        }
        let (mut lengths, mut words, mut at) = (Vec::new(), Vec::new(), 0);
        for (c, ch) in r.characters.iter().enumerate() {
            let space = text[at..at + ch.len].chars().all(char::is_whitespace);
            if after_space && !space {
                words.push(c as u8);
            }
            after_space = space;
            // A longer grapheme than a byte can say is unheard of; AccessKit
            // needs the lengths to add up, so it would lose its positions.
            lengths.push(u8::try_from(ch.len).unwrap_or(u8::MAX));
            at += ch.len;
        }
        run.set_character_lengths(lengths);
        run.set_word_starts(words);
        let px32 = |v: f64| (v * f.scale) as f32;
        let at: Vec<f32> = r.characters.iter().map(|c| px32(c.at)).collect();
        let widths: Vec<f32> = r.characters.iter().map(|c| px32(c.width)).collect();
        run.set_character_positions(at);
        run.set_character_widths(widths);
        nodes.push((run_node(n.id, i), run));
    }
}

/// The run and character at a byte offset of `n`'s value.
fn position(n: &AccessNode, offset: usize) -> Option<TextPosition> {
    let last = n.text_runs.len().checked_sub(1)?;
    let i = n.text_runs.partition_point(|r| r.range.end <= offset);
    let r = &n.text_runs[i.min(last)];
    let mut at = r.range.start;
    let before = r.characters.iter().take_while(|c| {
        at += c.len;
        at <= offset
    });
    Some(TextPosition {
        character_index: before.count(),
        node: run_node(n.id, i.min(last)),
    })
}

/// The byte offset of a position in `n`'s value (`None`: not in it, as when
/// the text changed since the request).
fn offset(n: &AccessNode, p: &TextPosition) -> Option<usize> {
    let i = (0..n.text_runs.len()).find(|&i| run_node(n.id, i) == p.node)?;
    let r = &n.text_runs[i];
    let lens = r.characters.get(..p.character_index)?;
    Some(r.range.start + lens.iter().map(|c| c.len).sum::<usize>())
}

/// The edit a text request on area node `id` asks for. The node must have
/// focus before it runs.
pub fn text_edit(
    tree: &AccessTree,
    id: AccessId,
    action: Action,
    data: Option<&ActionData>,
) -> Option<OwnedEdit> {
    let n = tree.get(id)?;
    let t = n.text.as_ref()?;
    match (action, data?) {
        (Action::SetTextSelection, ActionData::SetTextSelection(s)) => Some(OwnedEdit::Select(
            offset(n, &s.anchor)?,
            offset(n, &s.focus)?,
        )),
        (Action::SetValue, ActionData::Value(v)) => {
            Some(OwnedEdit::Commit(v.to_string(), Some((0, t.value.len()))))
        }
        (Action::ReplaceSelectedText, ActionData::Value(v)) => {
            Some(OwnedEdit::Commit(v.to_string(), None))
        }
        _ => None,
    }
}

/// The full tree (the proxy-based adapter needs a complete update).
pub fn tree(f: &Frame<'_>) -> TreeUpdate {
    let mut nodes = Vec::with_capacity(f.strip.len() + f.area.nodes.len() + 2);
    let mut window = Node::new(Role::Window);
    window.set_label(f.title);
    window.set_bounds(px(Rect(0., 0., f.size.0, f.size.1), 0., f.scale));
    if let Some(m) = &f.menus {
        window.push_child(MENU_BAR);
        menu_bar(m, &mut nodes);
    }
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
                n.set_toggled(toggled(t));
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
            node.set_toggled(toggled(n.selected));
        }
        if let Some(t) = &n.text {
            node.set_value(t.value.as_str());
        }
        if let Some(c) = children.remove(&n.id) {
            node.set_children(c);
        }
        nodes.push((area_node(n.id), node));
        if let Some(t) = n.text.as_ref().filter(|_| !n.text_runs.is_empty()) {
            text_runs(f, n, t, &mut nodes);
        }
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
    use stavro_application::access::AccessActions;
    use stavro_application::{Event, TextEdit};
    use stavro_graphics_skia::fonts::bundled;
    use std::time::Duration;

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
            menus: None,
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

    const NOW: Duration = Duration::from_secs(2);
    const SCALE: f64 = 2.;
    const TOP: f64 = 40.;

    fn chart() -> ChartArea {
        let book = bundled::book().unwrap();
        let mut a = ChartArea::new((820., 1000.), 1., book).unwrap();
        a.input(Event::Key("8"), Duration::ZERO);
        for ms in (0..1200).step_by(100) {
            a.frame(Duration::from_millis(ms));
        }
        a
    }

    fn update(a: &ChartArea, expanded: Option<usize>) -> TreeUpdate {
        tree(&Frame {
            menus: Some(MenuBar { area: a, expanded }),
            title: "Stavro Graphics M0",
            size: (1640., 2080.),
            scale: SCALE,
            area_top: TOP,
            strip: &[],
            area: &a.access_tree(),
            area_focused: true,
        })
    }

    fn block(i: u64) -> AccessId {
        AccessId(100 + i)
    }

    fn put(a: &mut ChartArea, i: u64, text: &str) {
        a.access_action(block(i), AccessAction::Focus, NOW);
        let all = (0, a.text_target().unwrap().value.len());
        a.input(
            Event::Text(TextEdit::Commit {
                text,
                replace: Some(all),
            }),
            NOW,
        );
    }

    /// Run `f` on a text node as a screen reader's adapter sees it.
    fn read<T>(
        a: &ChartArea,
        id: AccessId,
        f: impl FnOnce(accesskit_consumer::NodeRef<'_>) -> T,
    ) -> T {
        let t = accesskit_consumer::Tree::new(update(a, None), true);
        let s = t.state();
        let mut todo = vec![s.root()];
        while let Some(n) = todo.pop() {
            if n.locate().0 == area_node(id) {
                return f(n);
            }
            todo.extend(n.children());
        }
        panic!("{id:?} is not in the tree");
    }

    #[test]
    fn every_text_block_reads_back_whole_and_where_it_is_drawn() {
        let mut a = chart();
        put(&mut a, 1, "office one\n한국어 다음\n\nend\n");
        let area = a.access_tree();
        assert_eq!(area.validate(), Ok(()));
        let mut rtl = false;
        let blocks: Vec<_> = area.nodes.iter().filter(|n| n.text.is_some()).collect();
        assert!(blocks.len() > 1);
        for n in blocks {
            let t = n.text.as_ref().unwrap();
            rtl |= n.text_runs.iter().any(|r| r.rtl);
            read(&a, n.id, |r| {
                assert!(r.supports_text_ranges());
                assert_eq!(r.document_range().text(), t.value);
                let boxes = r.document_range().bounding_boxes();
                let b = n.bounds;
                for x in boxes {
                    let left = b.0 * SCALE - 1.;
                    let right = (b.0 + b.2) * SCALE + 1.;
                    assert!(x.x0 >= left && x.x1 <= right, "{x:?} outside {b:?}");
                }
            });
        }
        assert!(rtl, "a right-to-left run");
    }

    #[test]
    fn characters_words_and_lines_step_as_typed() {
        let mut a = chart();
        put(&mut a, 1, "office one\n한국어 다음\n\nend");
        read(&a, block(1), |n| {
            let start = n.document_start();
            let mut r = start.to_degenerate_range();
            r.set_end(start.forward_to_word_end());
            assert_eq!(r.text(), "office ");
            r.set_end(start.forward_to_line_end());
            assert_eq!(r.text(), "office one\n");
            let second = start.forward_to_line_start();
            let mut r = second.to_degenerate_range();
            r.set_end(second.forward_to_character_end());
            assert_eq!(r.text(), "한");
            r.set_end(second.forward_to_word_end());
            assert_eq!(r.text(), "한국어 ");
            let third = second.forward_to_line_start();
            let mut r = third.to_degenerate_range();
            r.set_end(third.forward_to_line_end());
            assert_eq!(r.text(), "\n");
        });
    }

    #[test]
    fn the_caret_and_the_selection_are_the_views() {
        let mut a = chart();
        put(&mut a, 1, "office one\n한국어 다음\n");
        // Every caret place, then a selection made backwards over a line end.
        let value = a.text_target().unwrap().value;
        for (at, _) in value.char_indices().chain([(value.len(), ' ')]) {
            let edit = TextEdit::Select {
                anchor: at,
                caret: at,
            };
            a.input(Event::Text(edit), NOW);
            let at = a.text_target().unwrap().caret;
            read(&a, block(1), |n| {
                let r = n.text_selection().expect("a caret");
                assert!(r.is_degenerate());
                let utf16 = value[..at].encode_utf16().count();
                assert_eq!(r.start().to_global_utf16_index(), utf16, "caret {at}");
            });
        }
        a.input(
            Event::Text(TextEdit::Select {
                anchor: 14,
                caret: 7,
            }),
            NOW,
        );
        read(&a, block(1), |n| {
            assert_eq!(n.text_selection().unwrap().text(), "one\n한");
            let focus = n.text_selection_focus().unwrap();
            assert_eq!(focus.to_global_utf16_index(), 7);
        });
        // Text without focus has no caret to report.
        read(&a, block(0), |n| assert!(n.text_selection().is_none()));
    }

    #[test]
    fn a_composition_reads_as_it_is_drawn() {
        let mut a = chart();
        put(&mut a, 1, "one ");
        let edit = TextEdit::Preedit {
            text: "한국",
            cursor: Some((6, 6)),
        };
        a.input(Event::Text(edit), NOW);
        assert_eq!(a.access_tree().validate(), Ok(()));
        read(&a, block(1), |n| {
            assert_eq!(n.document_range().text(), "one 한국");
        });
    }

    #[test]
    fn text_requests_become_edits() {
        let mut a = chart();
        put(&mut a, 1, "office one\ntwo");
        let id = block(1);
        let t = a.access_tree();
        // As an adapter asks: a range of its own copy of the tree.
        let wanted = read(&a, id, |n| {
            let mut r = n.document_start().to_degenerate_range();
            r.set_start(n.text_position_from_global_utf16_index(7).unwrap());
            r.set_end(n.text_position_from_global_utf16_index(12).unwrap());
            r.to_text_selection()
        });
        let run = wanted.anchor.node;
        assert_eq!(target(run), Target::Area(id));
        let select = ActionData::SetTextSelection(wanted);
        assert_eq!(
            text_edit(&t, id, Action::SetTextSelection, Some(&select)),
            Some(OwnedEdit::Select(7, 12))
        );
        // A position the text no longer has is not acted on.
        let p = TextPosition {
            node: run,
            character_index: 200,
        };
        let stale = ActionData::SetTextSelection(TextSelection {
            anchor: p,
            focus: p,
        });
        assert_eq!(
            text_edit(&t, id, Action::SetTextSelection, Some(&stale)),
            None
        );
        let value = ActionData::Value("new".into());
        assert_eq!(
            text_edit(&t, id, Action::SetValue, Some(&value)),
            Some(OwnedEdit::Commit("new".into(), Some((0, 14))))
        );
        assert_eq!(
            text_edit(&t, id, Action::ReplaceSelectedText, Some(&value)),
            Some(OwnedEdit::Commit("new".into(), None))
        );
        assert_eq!(text_edit(&t, id, Action::SetValue, None), None);
        // Not a text node.
        assert_eq!(
            text_edit(&t, AccessId(1), Action::SetValue, Some(&value)),
            None
        );
    }

    #[test]
    fn the_native_menus_are_in_the_tree_and_open_one_at_a_time() {
        let mut a = chart();
        let node =
            |u: &TreeUpdate, id: NodeId| u.nodes.iter().find(|(i, _)| *i == id).unwrap().1.clone();
        let u = update(&a, None);
        assert_eq!(node(&u, WINDOW).children()[0], MENU_BAR);
        let bar = node(&u, MENU_BAR);
        assert_eq!(bar.role(), Role::MenuBar);
        let names: Vec<_> = bar
            .children()
            .iter()
            .map(|&id| node(&u, id).label().unwrap().to_owned())
            .collect();
        let shown: Vec<_> = MENUS.iter().map(|m| m.title().replace('&', "")).collect();
        assert_eq!(names, shown);
        assert_eq!(node(&u, bar.children()[0]).access_key(), Some("Alt+F"));

        for (m, menu) in MENUS.iter().enumerate() {
            assert_eq!(target(bar.children()[m]), Target::Menu(m));
            let u = update(&a, Some(m));
            for (o, &id) in bar.children().iter().enumerate() {
                let n = node(&u, id);
                assert_eq!(n.is_expanded(), Some(o == m));
                assert_eq!(n.supports_action(Action::Collapse), o == m);
                assert_eq!(n.children().is_empty(), o != m);
            }
            let rows = node(&u, bar.children()[m]).children().to_vec();
            assert_eq!(rows.len(), menu.items().len());
            for (r, id) in rows.into_iter().enumerate() {
                assert_eq!(target(id), Target::Row(m, r));
                let item = menu_row(m, r).unwrap();
                let n = node(&u, id);
                assert_eq!(n.label(), Some(item.label()));
                let (enabled, checked) = item.state(&a);
                assert_eq!(n.is_disabled(), !enabled);
                assert_eq!(n.supports_action(Action::Click), enabled);
                let on = (item.kind() != Kind::Action).then(|| toggled(checked));
                assert_eq!(n.toggled(), on);
            }
        }
        // The check marks follow the chart.
        let marks = |a: &ChartArea| -> Vec<_> {
            (0..MENUS.len())
                .flat_map(|m| update(a, Some(m)).nodes)
                .filter(|(id, _)| matches!(target(*id), Target::Row(..)))
                .map(|(_, n)| n.toggled())
                .collect()
        };
        let before = marks(&a);
        a.input(Event::Key("i"), NOW);
        assert_ne!(marks(&a), before);
        assert!(menu_row(MENUS.len(), 0).is_none());
    }
}
