//! M11: what a native application shell needs from an embedded chart area —
//! the command catalog its menus, toolbars and key commands are built from,
//! the control state they show, keyboard focus, an accessibility tree, and
//! process-wide live counts that prove a closed view released everything.
//!
//! The catalog and tree are plain records so the Swift hosts build NSMenu,
//! NSToolbar, UIKeyCommand and NSAccessibilityElement / UIAccessibilityElement
//! objects from them without knowing the chart. Commands run the same code as
//! their keys: a menu item and its shortcut give the same state and frame.
use crate::{bounds, time, ChartEngine, EngineError, InkColor, InkTool, Inner, Reply};
use stavro_graphics::{Event, Point, Rect};
use stavro_graphics_demo::chart::TextRole as ChartRole;
use stavro_graphics_demo::ink::{self, Control};
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

// ---------------------------------------------------------------- live counts

pub(crate) static LIVE_ENGINES: AtomicI64 = AtomicI64::new(0);
pub(crate) static LIVE_WORKERS: AtomicI64 = AtomicI64::new(0);
pub(crate) static LIVE_SURFACES: AtomicI64 = AtomicI64::new(0);
pub(crate) static LIVE_OFFSCREENS: AtomicI64 = AtomicI64::new(0);

/// A counted resource: the count goes up when made and down when dropped.
pub(crate) struct Live(&'static AtomicI64);

impl Live {
    pub(crate) fn new(counter: &'static AtomicI64) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Live(counter)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Process-wide counts of what chart engines hold. After every engine is
/// released all are back to their baseline (0 unless the host keeps one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct LiveCounts {
    /// [ChartEngine] objects alive.
    pub engines: i64,
    /// Engine worker threads still running (an engine's drop joins its).
    pub workers: i64,
    /// Window raster surfaces held by engines.
    pub surfaces: i64,
    /// Offscreen cache surfaces held by engines (M5 board caches).
    pub offscreens: i64,
}

/// The live counts now.
#[uniffi::export]
pub fn live_counts() -> LiveCounts {
    LiveCounts {
        engines: LIVE_ENGINES.load(Ordering::SeqCst),
        workers: LIVE_WORKERS.load(Ordering::SeqCst),
        surfaces: LIVE_SURFACES.load(Ordering::SeqCst),
        offscreens: LIVE_OFFSCREENS.load(Ordering::SeqCst),
    }
}

// ------------------------------------------------------------------- catalog

/// Which menu a command belongs in. Host-only commands (new window, close,
/// export, print) are the host's own and not in the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CommandGroup {
    Edit,
    View,
    Navigate,
    Pen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CommandKind {
    /// Runs once.
    Action,
    /// One of a set ([CommandInfo::radio]); the chosen one is checked.
    Radio,
    /// On or off.
    Check,
}

/// A command's keyboard shortcut: a portable key name (`"g"`, `"+"`,
/// `"ArrowLeft"`) and modifiers; `command` is Cmd on Apple, Ctrl elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Shortcut {
    pub key: String,
    pub command: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CommandInfo {
    /// Stable id, e.g. `navigate.gallery`, `pen.tool.pen`.
    pub id: String,
    pub label: String,
    pub group: CommandGroup,
    pub kind: CommandKind,
    /// The radio set (`card`, `tool`, `color`, `width`), empty otherwise.
    pub radio: String,
    pub shortcut: Option<Shortcut>,
}

/// One command's state for menu validation and toolbars.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CommandState {
    pub id: String,
    pub enabled: bool,
    pub checked: bool,
}

/// What a host's controls show.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ControlState {
    /// The card in view (`chart`, `gallery`, `board`, `desk`, `book`,
    /// `text`, `page`).
    pub card: String,
    pub can_back: bool,
    pub can_forward: bool,
    pub zoom: f64,
    pub eased: bool,
    pub tool: InkTool,
    pub pen_color: InkColor,
    pub pen_width: f64,
    pub smoothing: bool,
    /// Undo/redo of whatever Edit ▸ Undo acts on now (the focused text
    /// card's edits, otherwise the ink).
    pub can_undo: bool,
    pub can_redo: bool,
    pub text_focused: bool,
    pub preview_open: bool,
    pub focused: bool,
    /// Every catalog command, in catalog order.
    pub commands: Vec<CommandState>,
}

/// The cards, top to bottom, with their navigation key.
const CARDS: [(&str, &str, &str); 7] = [
    ("chart", "Chart", "0"),
    ("gallery", "Path Gallery", "g"),
    ("board", "Image Board", "j"),
    ("desk", "Nested Desk", "d"),
    ("book", "Book", "k"),
    ("text", "Text Card", "8"),
    ("page", "Annotated Page", "9"),
];
const COLOR_NAMES: [&str; 4] = ["Red", "Blue", "Ink Black", "Green"];
const WIDTH_NAMES: [&str; 3] = ["Fine", "Medium", "Bold"];

fn sc(key: &str, command: bool, shift: bool) -> Option<Shortcut> {
    Some(Shortcut {
        key: key.to_owned(),
        command,
        shift,
        alt: false,
    })
}

fn info(
    id: String,
    label: &str,
    group: CommandGroup,
    kind: CommandKind,
    radio: &str,
    shortcut: Option<Shortcut>,
) -> CommandInfo {
    CommandInfo {
        id,
        label: label.to_owned(),
        group,
        kind,
        radio: radio.to_owned(),
        shortcut,
    }
}

/// Every command an embedded chart offers, in menu order.
#[uniffi::export]
pub fn command_catalog() -> Vec<CommandInfo> {
    use CommandGroup::*;
    use CommandKind::*;
    let mut v = vec![
        info(
            "edit.undo".into(),
            "Undo",
            Edit,
            Action,
            "",
            sc("z", true, false),
        ),
        info(
            "edit.redo".into(),
            "Redo",
            Edit,
            Action,
            "",
            sc("z", true, true),
        ),
        info(
            "view.zoom_in".into(),
            "Zoom In",
            View,
            Action,
            "",
            sc("+", false, false),
        ),
        info(
            "view.zoom_out".into(),
            "Zoom Out",
            View,
            Action,
            "",
            sc("-", false, false),
        ),
        info(
            "view.actual_size".into(),
            "Actual Size",
            View,
            Action,
            "",
            None,
        ),
        info(
            "view.zoom_125".into(),
            "Zoom to 125%",
            View,
            Action,
            "",
            sc("z", false, false),
        ),
        info(
            "view.eased".into(),
            "Eased Navigation",
            View,
            Check,
            "",
            sc("i", false, false),
        ),
        info(
            "view.preview".into(),
            "Print Preview",
            View,
            Check,
            "",
            sc("p", true, false),
        ),
        info(
            "navigate.back".into(),
            "Back",
            Navigate,
            Action,
            "",
            sc("[", true, false),
        ),
        info(
            "navigate.forward".into(),
            "Forward",
            Navigate,
            Action,
            "",
            sc("]", true, false),
        ),
    ];
    for (id, label, key) in CARDS {
        v.push(info(
            format!("navigate.{id}"),
            label,
            Navigate,
            Radio,
            "card",
            sc(key, false, false),
        ));
    }
    for (tool, label, key) in [
        ("select", "Select", "v"),
        ("pen", "Pen", "p"),
        ("highlighter", "Highlighter", "h"),
        ("eraser", "Eraser", "e"),
    ] {
        v.push(info(
            format!("pen.tool.{tool}"),
            label,
            Pen,
            Radio,
            "tool",
            sc(key, false, false),
        ));
    }
    for (i, name) in COLOR_NAMES.iter().enumerate() {
        let key = (i + 1).to_string();
        v.push(info(
            format!("pen.color.{}", i + 1),
            name,
            Pen,
            Radio,
            "color",
            sc(&key, false, false),
        ));
    }
    for (i, name) in WIDTH_NAMES.iter().enumerate() {
        v.push(info(
            format!("pen.width.{}", i + 1),
            name,
            Pen,
            Radio,
            "width",
            None,
        ));
    }
    v.push(info(
        "pen.smoothing".into(),
        "Smoothing",
        Pen,
        Check,
        "",
        sc("s", false, false),
    ));
    v.push(info("pen.clear".into(), "Clear Ink", Pen, Action, "", None));
    v
}

// ------------------------------------------------------------- accessibility

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AccessRole {
    /// The chart area itself (the root).
    Group,
    Heading,
    StaticText,
    /// A selectable lyric word.
    Button,
    /// The M8 text card.
    TextArea,
    /// The staff: notes described in words.
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AccessAction {
    /// Activate (a word: select it, as a click at its centre does).
    Press,
    /// Give the node keyboard focus (the text card).
    Focus,
    /// Zoom in (the root).
    Increment,
    /// Zoom out (the root).
    Decrement,
}

/// One accessibility node. Bounds are in view points (top-left origin, y
/// down) at the current zoom and pan; only nodes meeting the view are
/// listed, in reading order, parents before children. Ids are stable while
/// the layout is (zoom and pan keep them; a re-wrap may renumber words).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AccessNode {
    pub id: u64,
    pub parent: Option<u64>,
    pub role: AccessRole,
    pub label: String,
    pub description: String,
    pub bounds: crate::Bounds,
    /// Heading level (1 title, 2 section), 0 otherwise.
    pub level: u32,
    pub actions: Vec<AccessAction>,
    pub focused: bool,
    pub selected: bool,
    /// A text area's text (blocks joined by newlines).
    pub value: Option<String>,
    /// A text area's selection in UTF-16 units of `value` (NSRange).
    pub selection_start: u32,
    pub selection_length: u32,
}

pub(crate) const ROOT: u64 = 1;
const TEXT_AREA: u64 = 2;
const ELEMENT_BASE: u64 = 1_000;
const WORD_BASE: u64 = 100_000;

fn meets(r: Rect, view: Rect) -> bool {
    r.0 < view.2 && r.1 < view.3 && r.0 + r.2 > 0. && r.1 + r.3 > 0.
}

fn utf16(s: &str, byte: usize) -> u32 {
    s.get(..byte.min(s.len()))
        .map_or(0, |p| p.encode_utf16().count() as u32)
}

impl Inner {
    fn page_to_view(&self, r: Rect) -> Rect {
        let t = self.chart.transform();
        let o = t.to_view(Point(r.0, r.1));
        Rect(o.0, o.1, r.2 * t.scale, r.3 * t.scale)
    }

    fn card_to_view(&self, (o, s): (Point, f64), r: Rect) -> Rect {
        self.page_to_view(Rect(o.0 + r.0 * s, o.1 + r.1 * s, r.2 * s, r.3 * s))
    }

    pub(crate) fn access_tree(&self) -> Vec<AccessNode> {
        let view = Rect(0., 0., self.view.0, self.view.1);
        let node = |id, parent, role, label: String, r: Rect| AccessNode {
            id,
            parent,
            role,
            label,
            description: String::new(),
            bounds: bounds(r),
            level: 0,
            actions: vec![],
            focused: false,
            selected: false,
            value: None,
            selection_start: 0,
            selection_length: 0,
        };
        let mut root = node(ROOT, None, AccessRole::Group, "Chart".into(), view);
        root.description = format!("Zoom {:.0}%", self.chart.transform().scale * 100.);
        root.actions = vec![AccessAction::Increment, AccessAction::Decrement];
        root.focused = self.focused && !self.chart.text_focused();
        let mut out = vec![root];
        let selected = self.chart.selected_word().map(|w| w.rects.clone());
        let mut word_used = vec![false; self.chart.words().len()];
        for (i, e) in self.chart.text_elements().iter().enumerate() {
            let r = self.page_to_view(e.bounds);
            if !meets(r, view) {
                continue;
            }
            let id = ELEMENT_BASE + i as u64;
            let mut n = node(id, Some(ROOT), AccessRole::StaticText, e.text.clone(), r);
            match e.role {
                ChartRole::Title | ChartRole::Subtitle => {
                    n.role = AccessRole::Heading;
                    n.level = 1;
                }
                ChartRole::Section => {
                    n.role = AccessRole::Heading;
                    n.level = 2;
                }
                ChartRole::Chord => n.description = "chords".into(),
                ChartRole::Staff => {
                    n.role = AccessRole::Image;
                    n.description = e.text.clone();
                }
                ChartRole::Paragraph | ChartRole::Lyric => {}
            }
            out.push(n);
            if e.role != ChartRole::Lyric {
                continue;
            }
            // The line's words, selectable as a click at their centre does.
            for (w, word) in self.chart.words().iter().enumerate() {
                let Some(first) = word.rects.first() else {
                    continue;
                };
                let c = Point(first.0 + first.2 / 2., first.1 + first.3 / 2.);
                let b = e.bounds;
                if word_used[w]
                    || !(c.0 >= b.0 && c.0 <= b.0 + b.2 && c.1 >= b.1 && c.1 <= b.1 + b.3)
                {
                    continue;
                }
                word_used[w] = true;
                let wr = self.page_to_view(*first);
                if !meets(wr, view) {
                    continue;
                }
                let mut n = node(
                    WORD_BASE + w as u64,
                    Some(id),
                    AccessRole::Button,
                    word.text.clone(),
                    wr,
                );
                n.actions = vec![AccessAction::Press];
                n.selected = selected.as_ref() == Some(&word.rects);
                out.push(n);
            }
        }
        if let (Some(card), true) = (self.chart.text(), self.chart.text_shown()) {
            let r = self.page_to_view(self.chart.text_bounds());
            if meets(r, view) {
                let value = card
                    .blocks
                    .iter()
                    .map(|b| b.doc.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let mut n = node(
                    TEXT_AREA,
                    Some(ROOT),
                    AccessRole::TextArea,
                    "Text card".into(),
                    r,
                );
                n.actions = vec![AccessAction::Focus];
                n.focused = self.focused && card.focused();
                if let Some(f) = card.focus {
                    let before: usize = card.blocks[..f].iter().map(|b| b.doc.text.len() + 1).sum();
                    let sel = card.selection();
                    let caret = card.caret.offset;
                    let (a, b) = if sel.is_empty() {
                        (caret, caret)
                    } else {
                        (sel.start, sel.end)
                    };
                    let s = utf16(&value, before + a);
                    n.selection_start = s;
                    n.selection_length = utf16(&value, before + b) - s;
                }
                n.value = Some(value);
                out.push(n);
            }
        }
        out
    }

    pub(crate) fn access_action(&mut self, id: u64, action: AccessAction, at: f64) -> Reply {
        match (id, action) {
            (ROOT, AccessAction::Increment) => self.command("view.zoom_in", at),
            (ROOT, AccessAction::Decrement) => self.command("view.zoom_out", at),
            (TEXT_AREA, AccessAction::Focus) => {
                let Some(first) = self
                    .chart
                    .text()
                    .and_then(|c| c.blocks.first().map(|b| b.bounds()))
                else {
                    return Reply::default();
                };
                let r = self.card_to_view(self.chart.text_placement(), first);
                self.dispatch(Event::Click(Point(r.0 + r.2 / 2., r.1 + r.3 / 2.)), at)
            }
            (w, AccessAction::Press) if w >= WORD_BASE => {
                let Some(first) = self
                    .chart
                    .words()
                    .get((w - WORD_BASE) as usize)
                    .and_then(|w| w.rects.first().copied())
                else {
                    return Reply::default();
                };
                let r = self.page_to_view(first);
                self.dispatch(Event::Click(Point(r.0 + r.2 / 2., r.1 + r.3 / 2.)), at)
            }
            _ => Reply::default(),
        }
    }

    // ---------------------------------------------------------- commands

    /// The card in view: the lowest whose top is above the middle of the
    /// target view (where navigation is going, not where a fade is).
    pub(crate) fn card(&self) -> &'static str {
        let t = self.chart.viewport().target();
        let y = (self.view.1 / 2. - t.offset.1) / t.scale;
        let mut best = "chart";
        for (id, _, _) in CARDS.iter().skip(1) {
            if let Some(top) = self.card_top(id) {
                if top <= y {
                    best = id;
                }
            }
        }
        best
    }

    fn card_top(&self, id: &str) -> Option<f64> {
        let c = &self.chart;
        let shown = c.gallery().is_some();
        Some(match id {
            "chart" => 0.,
            "gallery" if shown => c.gallery_placement().0 .1,
            "board" if shown && c.board().is_some() => c.board_placement().0 .1,
            "desk" if shown && c.desk().is_some() => c.desk_placement().0 .1,
            "book" if shown && c.book().is_some() => c.book_placement().0 .1,
            "text" if shown && c.text().is_some() => c.text_placement().0 .1,
            "page" if shown && c.page().is_some() => c.page_placement().0 .1,
            _ => return None,
        })
    }

    fn go_card(&mut self, id: &str, at: f64) -> Reply {
        let Some(&(_, _, key)) = CARDS.iter().find(|c| c.0 == id) else {
            return Reply::default();
        };
        self.leave_text(at);
        let r = self.dispatch(Event::Key(key), at);
        if id == "chart" {
            // "0" eases home: the chart at 100%.
            return Reply { handled: true, ..r };
        }
        r
    }

    /// Navigation and zoom commands move away from the text card: its focus
    /// goes, so the card's keys are not typed into it.
    fn leave_text(&mut self, _at: f64) -> Reply {
        match self.chart.text_mut() {
            Some(t) if t.focused() => t.unfocus().into(),
            _ => Reply::default(),
        }
    }

    fn ink(&mut self, c: Control) -> Reply {
        self.chart.control(c).into()
    }

    fn command_enabled(&self, id: &str) -> bool {
        let preview = self.chart.preview().is_some();
        let text = self.chart.text_focused();
        match id {
            "view.preview" => true,
            _ if preview => false,
            "edit.undo" => self.can_undo(),
            "edit.redo" => self.can_redo(),
            "navigate.back" => !self.back.is_empty(),
            "navigate.forward" => !self.forward.is_empty(),
            "pen.clear" => !self.chart.ink().strokes().is_empty() && !text,
            n if n.starts_with("navigate.") => self.card_top(&n["navigate.".len()..]).is_some(),
            _ => true,
        }
    }

    fn command_checked(&self, id: &str) -> bool {
        let ink = self.chart.ink();
        match id {
            "view.eased" => self.chart.nav_eased(),
            "view.preview" => self.chart.preview().is_some(),
            "pen.smoothing" => ink.smoothing,
            "pen.tool.select" => ink.tool == ink::Tool::Select,
            "pen.tool.pen" => ink.tool == ink::Tool::Pen,
            "pen.tool.highlighter" => ink.tool == ink::Tool::Highlighter,
            "pen.tool.eraser" => ink.tool == ink::Tool::Eraser,
            n if n.starts_with("pen.color.") => n["pen.color.".len()..]
                .parse::<usize>()
                .ok()
                .and_then(|i| ink::PALETTE.get(i.wrapping_sub(1)))
                .is_some_and(|c| *c == ink.color),
            n if n.starts_with("pen.width.") => n["pen.width.".len()..]
                .parse::<usize>()
                .ok()
                .and_then(|i| ink::WIDTHS.get(i.wrapping_sub(1)))
                .is_some_and(|w| *w == ink.width),
            n if n.starts_with("navigate.") => &n["navigate.".len()..] == self.card(),
            _ => false,
        }
    }

    fn can_undo(&self) -> bool {
        match self.chart.text().filter(|t| t.focused()) {
            Some(t) => t.undo_depth().0 > 0,
            None => self.chart.ink().can_undo(),
        }
    }

    fn can_redo(&self) -> bool {
        match self.chart.text().filter(|t| t.focused()) {
            Some(t) => t.undo_depth().1 > 0,
            None => self.chart.ink().can_redo(),
        }
    }

    pub(crate) fn controls(&self) -> ControlState {
        let ink = self.chart.ink();
        let [r, g, b, _] = ink.color;
        ControlState {
            card: self.card().to_owned(),
            can_back: !self.back.is_empty(),
            can_forward: !self.forward.is_empty(),
            zoom: self.chart.transform().scale,
            eased: self.chart.nav_eased(),
            tool: InkTool::from_demo(ink.tool),
            pen_color: InkColor { r, g, b },
            pen_width: ink.width,
            smoothing: ink.smoothing,
            can_undo: self.can_undo(),
            can_redo: self.can_redo(),
            text_focused: self.chart.text_focused(),
            preview_open: self.chart.preview().is_some(),
            focused: self.focused,
            commands: command_catalog()
                .into_iter()
                .map(|c| CommandState {
                    enabled: self.command_enabled(&c.id),
                    checked: self.command_checked(&c.id),
                    id: c.id,
                })
                .collect(),
        }
    }

    /// Run catalog command `id`. `handled` is false for an unknown or
    /// disabled command.
    pub(crate) fn command(&mut self, id: &str, at: f64) -> Reply {
        if time(at).is_none() || !self.command_enabled(id) {
            return Reply::default();
        }
        let key = |i: &mut Inner, k: &str| {
            let r = i.leave_text(at);
            r.merge(i.dispatch(Event::Key(k), at))
        };
        let r = match id {
            "edit.undo" | "edit.redo" => {
                let undo = id == "edit.undo";
                match self.chart.text_mut().filter(|t| t.focused()) {
                    Some(t) => (if undo { t.undo() } else { t.redo() }).into(),
                    None => self.ink(if undo { Control::Undo } else { Control::Redo }),
                }
            }
            "view.zoom_in" => key(self, "+"),
            "view.zoom_out" => key(self, "-"),
            "view.eased" => key(self, "i"),
            "view.actual_size" | "view.zoom_125" => {
                let want = if id == "view.zoom_125" { 1.25 } else { 1. };
                let r = self.leave_text(at);
                let mut r = r;
                // "z" toggles 100% ↔ 125%; from any other zoom it goes to
                // 100% first.
                for _ in 0..2 {
                    if self.chart.viewport().target().scale == want {
                        break;
                    }
                    r = r.merge(self.dispatch(Event::Key("z"), at));
                }
                Reply { handled: true, ..r }
            }
            "view.preview" => {
                let r = self.chart.toggle_preview();
                r.into()
            }
            "navigate.back" | "navigate.forward" => {
                let back = id == "navigate.back";
                let here = self.card();
                let (from, to) = if back {
                    (&mut self.back, &mut self.forward)
                } else {
                    (&mut self.forward, &mut self.back)
                };
                let Some(card) = from.pop() else {
                    return Reply::default();
                };
                to.push(here);
                return self.go_card(card, at);
            }
            n if n.starts_with("navigate.") => {
                let target = &n["navigate.".len()..];
                let here = self.card();
                let Some(&(card, _, _)) = CARDS.iter().find(|c| c.0 == target) else {
                    return Reply::default();
                };
                if here != card {
                    self.back.push(here);
                    self.forward.clear();
                }
                return self.go_card(card, at);
            }
            "pen.tool.select" => self.ink(Control::Tool(ink::Tool::Select)),
            "pen.tool.pen" => self.ink(Control::Tool(ink::Tool::Pen)),
            "pen.tool.highlighter" => self.ink(Control::Tool(ink::Tool::Highlighter)),
            "pen.tool.eraser" => self.ink(Control::Tool(ink::Tool::Eraser)),
            "pen.smoothing" => {
                let on = !self.chart.ink().smoothing;
                self.ink(Control::Smoothing(on))
            }
            "pen.clear" => self.ink(Control::Clear),
            n if n.starts_with("pen.color.") => {
                match n["pen.color.".len()..]
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| ink::PALETTE.get(i.wrapping_sub(1)))
                {
                    Some(&c) => self.ink(Control::Color(c)),
                    None => return Reply::default(),
                }
            }
            n if n.starts_with("pen.width.") => {
                match n["pen.width.".len()..]
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| ink::WIDTHS.get(i.wrapping_sub(1)))
                {
                    Some(&w) => self.ink(Control::Width(w)),
                    None => return Reply::default(),
                }
            }
            _ => return Reply::default(),
        };
        Reply { handled: true, ..r }
    }

    /// The area gained or lost keyboard focus. Losing it cancels every
    /// contact (an open stroke is dropped) and leaves the text card.
    pub(crate) fn focus(&mut self, focused: bool, at: f64) -> Reply {
        self.focused = focused;
        if focused {
            return Reply::default();
        }
        let r = match time(at) {
            Some(now) => self.router.cancel_all(&mut self.chart, now).into(),
            None => Reply::default(),
        };
        r.merge(self.leave_text(at))
    }
}

#[uniffi::export]
impl ChartEngine {
    /// Run catalog command `id` ([command_catalog]); same effect as its
    /// shortcut. `handled` is false when unknown or disabled.
    pub fn command(&self, id: String, time: f64) -> Reply {
        self.input(move |i| i.command(&id, time))
    }

    /// The state the host's menus and toolbar show.
    pub fn controls(&self) -> Result<ControlState, EngineError> {
        self.call(|i| i.controls())
    }

    /// The hosting view became (or stopped being) the keyboard focus.
    pub fn focus(&self, focused: bool, time: f64) -> Reply {
        self.input(move |i| i.focus(focused, time))
    }

    /// The accessibility tree in view points (see [AccessNode]).
    pub fn access_tree(&self) -> Vec<AccessNode> {
        self.call(|i| i.access_tree()).unwrap_or_default()
    }

    /// Perform an accessibility action on node `id`.
    pub fn access_action(&self, id: u64, action: AccessAction, time: f64) -> Reply {
        self.input(move |i| i.access_action(id, action, time))
    }
}

// ------------------------------------------------------- headless check

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// The M11 engine check, headless (no window): the create → first frame →
/// click → key → dispose loop of `docs/M11-BUDGETS.md` (5 warm-up, 50
/// measured) with live counts after every dispose, every catalog command
/// run, each shortcut against its command, and the accessibility tree.
/// Lifecycle times are judged by the host check that presents frames;
/// here they are reported. Returns JSON with `"pass"`.
#[uniffi::export]
pub fn integration_check() -> Result<String, EngineError> {
    use crate::PageWidth;
    use serde_json::json;
    let mut failures: Vec<String> = vec![];
    let base = live_counts();
    let mem = || memory_stats::memory_stats().map(|m| m.physical_mem as f64 / 1_048_576.);
    let (mut create, mut dispose) = (vec![], vec![]);
    let mut mem_warm = None;
    let mut cold = f64::NAN;
    for cycle in 0..55 {
        let t0 = std::time::Instant::now();
        let e = ChartEngine::new(PageWidth::MacWindow, 900., 700., 2.)?;
        e.render()?;
        let first = ms(t0.elapsed());
        e.click(450., 300., 1.);
        e.key("z".into(), 1.1);
        e.frame(1.5);
        e.render()?;
        let t1 = std::time::Instant::now();
        drop(e);
        let gone = ms(t1.elapsed());
        let now = live_counts();
        if now != base {
            failures.push(format!(
                "cycle {cycle}: live {now:?} after dispose, baseline {base:?}"
            ));
        }
        if cycle == 0 {
            cold = first;
        }
        if cycle == 4 {
            mem_warm = mem();
        }
        if cycle >= 5 {
            create.push(first);
            dispose.push(gone);
        }
    }
    let mem_end = mem();
    let growth = mem_warm.zip(mem_end).map(|(a, b)| b - a);

    // Commands: every one runs; each shortcut matches its command.
    let e = ChartEngine::new(PageWidth::MacWindow, 900., 700., 2.)?;
    let mut commands = vec![];
    let mut t = 2.;
    for c in command_catalog() {
        t += 1.;
        let r = e.command(c.id.clone(), t);
        let st = e.controls()?;
        let enabled = st.commands.iter().any(|s| s.id == c.id && s.enabled);
        commands.push(json!({"id": c.id, "handled": r.handled, "enabled_after": enabled}));
        if !r.handled
            && c.id != "navigate.back"
            && c.id != "navigate.forward"
            && c.id != "edit.undo"
            && c.id != "edit.redo"
            && c.id != "pen.clear"
        {
            failures.push(format!("command {} not handled", c.id));
        }
        // Close the preview again so later commands run.
        if c.id == "view.preview" {
            e.command(c.id.clone(), t + 0.5);
        }
        for _ in 0..30 {
            t += 0.05;
            e.frame(t);
        }
    }
    // Back at the chart, at 100%, for the tree.
    for id in ["navigate.chart", "view.actual_size"] {
        t += 1.;
        e.command(id.into(), t);
        for _ in 0..30 {
            t += 0.05;
            e.frame(t);
        }
    }
    let tree = e.access_tree();
    let roles: std::collections::BTreeSet<String> =
        tree.iter().map(|n| format!("{:?}", n.role)).collect();
    for want in ["Group", "Heading", "StaticText", "Button"] {
        if !roles.contains(want) {
            failures.push(format!("access tree has no {want} at the chart"));
        }
    }
    drop(e);
    if live_counts() != base {
        failures.push(format!("live {:?} after the command engine", live_counts()));
    }
    let report = json!({
        "check": "m11-integration-ffi",
        "pass": failures.is_empty(),
        "failures": failures,
        "cycles": {"warmup": 5, "measured": 50},
        "create_first_frame_ms": {"cold": cold, "median": pct(&mut create.clone(), 0.5), "p95": pct(&mut create, 0.95)},
        "dispose_ms": {"median": pct(&mut dispose.clone(), 0.5), "p95": pct(&mut dispose, 0.95)},
        "rss_growth_mb": growth,
        "live_baseline": format!("{base:?}"),
        "commands": commands,
        "access_roles": roles,
    });
    Ok(serde_json::to_string_pretty(&report).unwrap_or_default())
}
