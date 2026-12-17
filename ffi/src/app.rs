//! M11: what a native application shell needs from an embedded chart area:
//! the command catalog its menus, toolbars and key commands are built from
//! ([stavro_graphics_demo::commands::CATALOG], ids exactly), the control
//! state they show, keyboard focus and key routing, the accessibility tree
//! ([stavro_graphics::access]) and process-wide live counts that prove a
//! closed view released everything.
//!
//! The records here are plain data so the Swift hosts build NSMenu,
//! NSToolbar, UIKeyCommand and NSAccessibilityElement / UIAccessibilityElement
//! objects from them without knowing the chart. Commands run the same code as
//! their keys: a menu item and its shortcut give the same state and frame.
use crate::{bounds, time, ChartEngine, EngineError, InkTool, Inner, Reply};
use stavro_graphics::access as core_access;
use stavro_graphics::{Event, Modifiers};
use stavro_graphics_demo::area;
use stavro_graphics_demo::commands::{self as cmds, Card, Command, CATALOG};
use stavro_graphics_demo::ink::{self, Control, PALETTE, WIDTHS};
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

/// Process-wide counts of what chart engines and drawing areas hold. After
/// every engine is released all are back to their baseline.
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
    /// The core's [area::live]: drawing areas, their raster and offscreen
    /// surfaces, document cache entries and bytes.
    pub areas: i64,
    pub area_raster_surfaces: i64,
    pub area_offscreen_surfaces: i64,
    pub cache_entries: i64,
    pub cache_bytes: i64,
}

/// The live counts now.
#[uniffi::export]
pub fn live_counts() -> LiveCounts {
    let a = area::live();
    LiveCounts {
        engines: LIVE_ENGINES.load(Ordering::SeqCst),
        workers: LIVE_WORKERS.load(Ordering::SeqCst),
        surfaces: LIVE_SURFACES.load(Ordering::SeqCst),
        offscreens: LIVE_OFFSCREENS.load(Ordering::SeqCst),
        areas: a.areas as i64,
        area_raster_surfaces: a.raster_surfaces as i64,
        area_offscreen_surfaces: a.offscreen_surfaces as i64,
        cache_entries: a.cache_entries as i64,
        cache_bytes: a.cache_bytes as i64,
    }
}

// ------------------------------------------------------------------- catalog

/// Which menu a command belongs in. Host-only commands (new window, close,
/// export, print) are the host's own and not in the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CommandGroup {
    Navigate,
    View,
    Pen,
    Edit,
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

/// A command's keyboard shortcut: a portable key name (`"g"`, `"+"`, `"["`)
/// and modifiers; `command` is Cmd on Apple, Ctrl elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Shortcut {
    pub key: String,
    pub command: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Shortcut {
    fn from_core(s: cmds::Shortcut) -> Self {
        Shortcut {
            key: s.key.to_owned(),
            command: s.modifiers.command,
            shift: s.modifiers.shift,
            alt: s.modifiers.alt,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CommandInfo {
    /// The core catalog id, e.g. `navigate.gallery`, `pen.highlighter`.
    pub id: String,
    pub label: String,
    pub group: CommandGroup,
    pub kind: CommandKind,
    /// The set a command belongs to: `card` (navigation to a card; not
    /// checked, the card in view is [ControlState::card]), `tool`, `color`
    /// or `width` (a toolbar builds one popup or segmented control per
    /// set); empty otherwise.
    pub radio: String,
    /// For `color` and `width` radios, the index into [crate::pen_palette]
    /// or [crate::pen_widths].
    pub index: Option<u32>,
    pub shortcut: Option<Shortcut>,
}

/// Every command an embedded chart offers, in the core catalog's order.
#[uniffi::export]
pub fn command_catalog() -> Vec<CommandInfo> {
    CATALOG
        .iter()
        .map(|c| {
            let (radio, index) = match c.command {
                Command::Show(_) => ("card", None),
                Command::Tool(_) => ("tool", None),
                Command::Color(i) => ("color", Some(i as u32)),
                Command::Width(i) => ("width", Some(i as u32)),
                _ => ("", None),
            };
            CommandInfo {
                id: c.id.to_owned(),
                label: c.label.to_owned(),
                group: match c.group {
                    cmds::Group::Navigate => CommandGroup::Navigate,
                    cmds::Group::View => CommandGroup::View,
                    cmds::Group::Pen => CommandGroup::Pen,
                    cmds::Group::Edit => CommandGroup::Edit,
                },
                kind: match c.kind {
                    cmds::Kind::Action => CommandKind::Action,
                    cmds::Kind::Radio => CommandKind::Radio,
                    cmds::Kind::Check => CommandKind::Check,
                },
                radio: radio.to_owned(),
                index,
                shortcut: c.shortcut.map(Shortcut::from_core),
            }
        })
        .collect()
}

/// A second key for a catalog command (`=` for zoom in, Cmd+Y for redo).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AlternateShortcut {
    pub shortcut: Shortcut,
    pub command: String,
}

/// The catalog's alternate keys ([cmds::ALTERNATE_SHORTCUTS]).
#[uniffi::export]
pub fn alternate_shortcuts() -> Vec<AlternateShortcut> {
    cmds::ALTERNATE_SHORTCUTS
        .iter()
        .map(|(s, id)| AlternateShortcut {
            shortcut: Shortcut::from_core(*s),
            command: (*id).to_owned(),
        })
        .collect()
}

/// One command's state for menu validation and toolbars.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CommandState {
    pub id: String,
    pub enabled: bool,
    pub checked: bool,
}

/// What a host's controls show (the core's `area::ControlState` plus every
/// command's state, so one call validates a whole menu bar).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ControlState {
    /// The card in view ([Card::name]: `chart`, `gallery`, ..., `document`).
    pub card: String,
    pub zoom_percent: f64,
    pub tool: InkTool,
    /// Index into the palette, if the pen colour is one of it.
    pub color: Option<u32>,
    /// Index into the widths, if the pen width is one of them.
    pub width: Option<u32>,
    pub smoothing: bool,
    /// Undo/redo of whatever Edit ▸ Undo acts on now (the focused text
    /// card's edits, otherwise the ink).
    pub can_undo: bool,
    pub can_redo: bool,
    pub eased: bool,
    pub print_preview: bool,
    pub document: bool,
    /// The hosting view has keyboard focus.
    pub has_focus: bool,
    /// The text card has focus (it takes every key, Cmd+Z included).
    pub text_focused: bool,
    /// Every catalog command, in catalog order.
    pub commands: Vec<CommandState>,
}

// ------------------------------------------------------------- accessibility

/// [core_access::AccessRole]; a heading's level is [AccessNode::level].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AccessRole {
    Document,
    Group,
    Heading,
    StaticText,
    Button,
    Image,
    Figure,
    TextInput,
}

/// [core_access::AccessAction].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AccessAction {
    Click,
    Focus,
    Increment,
    Decrement,
    ScrollIntoView,
}

impl AccessAction {
    fn from_core(a: core_access::AccessAction) -> Self {
        use core_access::AccessAction as A;
        match a {
            A::Click => Self::Click,
            A::Focus => Self::Focus,
            A::Increment => Self::Increment,
            A::Decrement => Self::Decrement,
            A::ScrollIntoView => Self::ScrollIntoView,
        }
    }

    fn core(self) -> core_access::AccessAction {
        use core_access::AccessAction as A;
        match self {
            Self::Click => A::Click,
            Self::Focus => A::Focus,
            Self::Increment => A::Increment,
            Self::Decrement => A::Decrement,
            Self::ScrollIntoView => A::ScrollIntoView,
        }
    }
}

/// One node of [AccessTree]. Bounds are in view points (top-left origin,
/// y down) after zoom and pan; they may lie outside the view. Text offsets
/// are UTF-16 code units of `value` (an NSRange / UITextRange's units).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AccessNode {
    pub id: u64,
    pub parent: Option<u64>,
    pub role: AccessRole,
    /// A heading's level (1 is the most important), 0 otherwise.
    pub level: u32,
    pub label: String,
    pub description: String,
    pub bounds: crate::Bounds,
    pub actions: Vec<AccessAction>,
    pub focused: bool,
    pub selected: bool,
    /// A text input's text.
    pub value: Option<String>,
    pub caret: u32,
    pub selection_start: u32,
    pub selection_length: u32,
}

/// The core [core_access::AccessTree]: nodes in reading order, root first.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AccessTree {
    pub nodes: Vec<AccessNode>,
    pub focus: Option<u64>,
}

impl AccessTree {
    pub(crate) fn from_core(t: &core_access::AccessTree) -> Self {
        use core_access::AccessRole as R;
        let nodes = t
            .nodes
            .iter()
            .map(|n| {
                let (role, level) = match n.role {
                    R::Document => (AccessRole::Document, 0),
                    R::Group => (AccessRole::Group, 0),
                    R::Heading { level } => (AccessRole::Heading, u32::from(level)),
                    R::StaticText => (AccessRole::StaticText, 0),
                    R::Button => (AccessRole::Button, 0),
                    R::Image => (AccessRole::Image, 0),
                    R::Figure => (AccessRole::Figure, 0),
                    R::TextInput => (AccessRole::TextInput, 0),
                };
                let (mut caret, mut start, mut length) = (0, 0, 0);
                if let Some(text) = &n.text {
                    caret = text.utf16(text.caret) as u32;
                    (start, length) = match text.selection {
                        Some((a, b)) => {
                            let a16 = text.utf16(a) as u32;
                            (a16, text.utf16(b) as u32 - a16)
                        }
                        None => (caret, 0),
                    };
                }
                AccessNode {
                    id: n.id.0,
                    parent: n.parent.map(|p| p.0),
                    role,
                    level,
                    label: n.label.clone(),
                    description: n.description.clone(),
                    bounds: bounds(n.bounds),
                    actions: n.actions.iter().map(AccessAction::from_core).collect(),
                    focused: n.focused,
                    selected: n.selected,
                    value: n.text.as_ref().map(|t| t.value.clone()),
                    caret,
                    selection_start: start,
                    selection_length: length,
                }
            })
            .collect();
        AccessTree {
            nodes,
            focus: t.focus.map(|f| f.0),
        }
    }
}

// ------------------------------------------------- the engine as an area
//
// These follow `stavro_graphics_demo::area::DrawingArea` step for step on
// the engine's chart and router. The engine moves onto a `DrawingArea`
// itself once the core exposes a fixed page width and mutable chart and
// router access (the M0-M10 replay, pointer and summary entry points need
// them); the records and exports above do not change when it does.

impl Inner {
    fn neighbour(&self, next: bool) -> Option<Card> {
        let chart = &self.chart;
        let cards: Vec<Card> = Card::PAGE_ORDER
            .into_iter()
            .filter(|c| chart.card_top(*c).is_some())
            .collect();
        let i = cards.iter().position(|c| *c == chart.current_card())?;
        if next {
            cards.get(i + 1).copied()
        } else {
            i.checked_sub(1).and_then(|j| cards.get(j).copied())
        }
    }

    fn run(&mut self, command: Command, now: Duration) -> Reply {
        let text = self.chart.text_focused();
        let c = &mut self.chart;
        let cmd = |key: &str, shift: bool| Event::ModifiedKey {
            key: if key == "p" { "p" } else { "z" },
            modifiers: Modifiers {
                command: true,
                shift,
                alt: false,
            },
        };
        let r: stavro_graphics::Reply = match command {
            Command::Show(card) => c.show_card(card, now),
            Command::Next | Command::Previous => match self.neighbour(command == Command::Next) {
                Some(card) => self.chart.show_card(card, now),
                None => stavro_graphics::Reply::default(),
            },
            Command::ZoomIn => c.view_key("+", now),
            Command::ZoomOut => c.view_key("-", now),
            Command::ZoomActual => c.view_key("0", now),
            Command::Zoom125 => c.view_key("z", now),
            Command::Eased => c.view_key("i", now),
            Command::PrintPreview => stavro_graphics::dispatch(c, cmd("p", false), now),
            Command::Undo | Command::Redo if text => {
                stavro_graphics::dispatch(c, cmd("z", command == Command::Redo), now)
            }
            Command::Undo => c.control(Control::Undo),
            Command::Redo => c.control(Control::Redo),
            Command::Clear => c.control(Control::Clear),
            Command::Tool(t) => c.control(Control::Tool(t)),
            Command::Color(i) => match PALETTE.get(i) {
                Some(&rgba) => c.control(Control::Color(rgba)),
                None => stavro_graphics::Reply::default(),
            },
            Command::Width(i) => match WIDTHS.get(i) {
                Some(&w) => c.control(Control::Width(w)),
                None => stavro_graphics::Reply::default(),
            },
            Command::Narrower | Command::Wider => {
                let key = if command == Command::Wider { "]" } else { "[" };
                match ink::shortcut(c.ink(), key, false, false) {
                    Some(ctl) => c.control(ctl),
                    None => stavro_graphics::Reply::default(),
                }
            }
            Command::Smoothing => {
                let on = !c.ink().smoothing;
                c.control(Control::Smoothing(on))
            }
        };
        r.into()
    }

    fn command_state(&self, command: Command) -> cmds::CommandState {
        let chart = &self.chart;
        let ink = chart.ink();
        let on = |checked| cmds::CommandState {
            enabled: true,
            checked,
        };
        let enabled = |enabled| cmds::CommandState {
            enabled,
            checked: false,
        };
        let (can_undo, can_redo) = self.undo_redo();
        match command {
            Command::Show(Card::Document) => cmds::CommandState {
                enabled: chart.document_available(),
                checked: chart.document_open(),
            },
            Command::Show(card) => enabled(chart.card_top(card).is_some()),
            Command::Next => enabled(self.neighbour(true).is_some()),
            Command::Previous => enabled(self.neighbour(false).is_some()),
            Command::ZoomIn | Command::ZoomOut | Command::ZoomActual => enabled(true),
            Command::Zoom125 => on(chart.transform().scale == 1.25),
            Command::Eased => on(chart.eased()),
            Command::PrintPreview => on(chart.preview_open()),
            Command::Tool(t) => on(ink.tool == t),
            Command::Color(i) => cmds::CommandState {
                enabled: i < PALETTE.len(),
                checked: PALETTE.get(i) == Some(&ink.color),
            },
            Command::Width(i) => cmds::CommandState {
                enabled: i < WIDTHS.len(),
                checked: WIDTHS.get(i) == Some(&ink.width),
            },
            Command::Narrower => enabled(ink.width > WIDTHS[0]),
            Command::Wider => enabled(ink.width < WIDTHS[WIDTHS.len() - 1]),
            Command::Smoothing => on(ink.smoothing),
            Command::Undo => enabled(can_undo),
            Command::Redo => enabled(can_redo),
            Command::Clear => enabled(!ink.strokes().is_empty()),
        }
    }

    fn undo_redo(&self) -> (bool, bool) {
        match self.chart.text().filter(|_| self.chart.text_focused()) {
            Some(t) => {
                let (u, r) = t.undo_depth();
                (u > 0, r > 0)
            }
            None => (self.chart.ink().can_undo(), self.chart.ink().can_redo()),
        }
    }

    pub(crate) fn controls(&self) -> ControlState {
        let chart = &self.chart;
        let ink = chart.ink();
        let (can_undo, can_redo) = self.undo_redo();
        ControlState {
            card: chart.current_card().name().to_owned(),
            zoom_percent: chart.transform().scale * 100.,
            tool: InkTool::from_demo(ink.tool),
            color: PALETTE
                .iter()
                .position(|c| *c == ink.color)
                .map(|i| i as u32),
            width: WIDTHS
                .iter()
                .position(|w| *w == ink.width)
                .map(|i| i as u32),
            smoothing: ink.smoothing,
            can_undo,
            can_redo,
            eased: chart.eased(),
            print_preview: chart.preview_open(),
            document: chart.document_open(),
            has_focus: self.focused,
            text_focused: chart.text_focused(),
            commands: CATALOG
                .iter()
                .map(|c| {
                    let s = self.command_state(c.command);
                    CommandState {
                        id: c.id.to_owned(),
                        enabled: s.enabled,
                        checked: s.checked,
                    }
                })
                .collect(),
        }
    }

    pub(crate) fn takes_shortcut(&self, key: &str, m: Modifiers) -> bool {
        if !self.chart.text_focused() {
            return false;
        }
        if !(m.command || m.alt) {
            return true;
        }
        if m.alt {
            return false;
        }
        matches!(
            key.to_ascii_lowercase().as_str(),
            "z" | "y"
                | "a"
                | "arrowleft"
                | "arrowright"
                | "arrowup"
                | "arrowdown"
                | "home"
                | "end"
                | "backspace"
                | "delete"
        )
    }

    pub(crate) fn route_key(&mut self, key: &str, m: Modifiers, now: Duration) -> Reply {
        let named = is_named(key);
        if self.chart.text_focused() {
            if m.command && !m.alt && key.eq_ignore_ascii_case("p") {
                return self.run(Command::PrintPreview, now);
            }
            if !self.takes_shortcut(key, m) {
                return Reply::default();
            }
            let c = &mut self.chart;
            let r = if m.command || m.alt || (named && m.shift && key != " ") {
                let lower = key.to_lowercase();
                stavro_graphics::dispatch(
                    c,
                    Event::ModifiedKey {
                        key: &lower,
                        modifiers: m,
                    },
                    now,
                )
            } else {
                stavro_graphics::dispatch(c, Event::Key(key), now)
            };
            return r.into();
        }
        if named {
            if m.command || m.alt {
                return Reply::default();
            }
            return match key {
                "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Escape" => {
                    stavro_graphics::dispatch(&mut self.chart, Event::Key(key), now).into()
                }
                _ => Reply::default(),
            };
        }
        if m.command && !m.alt {
            match key.to_ascii_lowercase().as_str() {
                "p" => return self.run(Command::PrintPreview, now),
                "[" => return self.run(Command::Previous, now),
                "]" => return self.run(Command::Next, now),
                _ => {}
            }
        }
        let plain = !(m.command || m.alt || m.shift);
        if plain || (m.command && !m.alt) {
            if let Some(c) = ink::shortcut(self.chart.ink(), key, m.command, m.shift) {
                return self.chart.control(c).into();
            }
        }
        if !(m.command || m.alt) {
            return stavro_graphics::dispatch(&mut self.chart, Event::Key(key), now).into();
        }
        Reply::default()
    }

    /// Focus in or out; focus-out cancels every contact (the M6 path).
    pub(crate) fn focus(&mut self, focused: bool, now: Duration) -> Reply {
        self.focused = focused;
        if focused {
            return Reply {
                repaint: true,
                ..Reply::default()
            };
        }
        let r: Reply = self.router.cancel_all(&mut self.chart, now).into();
        Reply { repaint: true, ..r }
    }

    pub(crate) fn access(&self) -> core_access::AccessTree {
        let mut tree = core_access::AccessTree::new();
        stavro_graphics::View::access(&self.chart, &mut tree);
        tree
    }
}

fn is_named(key: &str) -> bool {
    matches!(
        key,
        "ArrowUp"
            | "ArrowDown"
            | "ArrowLeft"
            | "ArrowRight"
            | "Home"
            | "End"
            | "Backspace"
            | "Delete"
            | "Enter"
            | "Escape"
            | "Tab"
            | "PageUp"
            | "PageDown"
    )
}

fn mods(shift: bool, alt: bool, command: bool) -> Modifiers {
    Modifiers {
        shift,
        alt,
        command,
    }
}

#[uniffi::export]
impl ChartEngine {
    /// Run catalog command `id` ([command_catalog]); the same effect as its
    /// shortcut. `handled` is false for an unknown id; a disabled command
    /// runs as a no-op.
    pub fn command(&self, id: String, time: f64) -> Reply {
        self.input(move |i| match (Command::from_id(&id), self::time(time)) {
            (Some(c), Some(now)) => i.run(c, now),
            _ => Reply::default(),
        })
    }

    /// The state the host's menus and toolbar show.
    pub fn controls(&self) -> Result<ControlState, EngineError> {
        self.call(|i| i.controls())
    }

    /// The hosting view became (or stopped being) the keyboard focus.
    /// Focus-out cancels every contact (an open stroke is dropped).
    pub fn focus(&self, focused: bool, time: f64) -> Reply {
        self.input(move |i| match self::time(time) {
            Some(now) => i.focus(focused, now),
            None => Reply::default(),
        })
    }

    /// True if the focused text card takes `key` with these modifiers, so
    /// the host must not run its menu accelerator for it.
    pub fn takes_shortcut(&self, key: String, shift: bool, alt: bool, command: bool) -> bool {
        self.call(move |i| i.takes_shortcut(&key, mods(shift, alt, command)))
            .unwrap_or(false)
    }

    /// M11 key routing (the core area's): text card first, then the
    /// catalog's plain-key shortcuts and the chart's own keys. Keys use the
    /// portable names (`"+"`, `"S"`, `"ArrowUp"`, `"Escape"`). `handled`
    /// false leaves the key to the host.
    pub fn area_key(&self, key: String, shift: bool, alt: bool, command: bool, time: f64) -> Reply {
        self.input(move |i| match self::time(time) {
            Some(now) => i.route_key(&key, mods(shift, alt, command), now),
            None => Reply::default(),
        })
    }

    /// The accessibility tree in view points.
    pub fn access_tree(&self) -> AccessTree {
        self.call(|i| AccessTree::from_core(&i.access()))
            .unwrap_or(AccessTree {
                nodes: vec![],
                focus: None,
            })
    }

    /// Perform an assistive technology's action on node `id`.
    pub fn access_action(&self, id: u64, action: AccessAction, time: f64) -> Reply {
        self.input(move |i| match self::time(time) {
            Some(now) => stavro_graphics::View::on_access_action(
                &mut i.chart,
                core_access::AccessId(id),
                action.core(),
                now,
            )
            .into(),
            None => Reply::default(),
        })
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

fn settle(e: &ChartEngine, t: &mut f64) {
    for _ in 0..40 {
        *t += 0.05;
        e.frame(*t);
    }
}

/// The engine's observable state after a command or its key.
fn snapshot(e: &ChartEngine) -> Result<String, EngineError> {
    let c = e.controls()?;
    Ok(format!(
        "{c:?}|{}|{}",
        e.ink_summary(),
        e.viewport_summary()
    ))
}

/// The M11 engine check, headless (no window): the create → first frame →
/// click → key → dispose loop of `docs/M11-BUDGETS.md` (5 warm-up, 50
/// measured) with live counts after every dispose, every enabled catalog
/// command handled, every shortcut giving the same state as its command,
/// and the accessibility tree's roles and validity. Lifecycle times are
/// judged by the host check that presents frames; here they are reported.
/// Returns JSON with `"pass"`.
#[uniffi::export]
pub fn integration_check() -> Result<String, EngineError> {
    use crate::PageWidth;
    use serde_json::json;
    let mut failures: Vec<String> = vec![];
    let base = live_counts();
    let (mut create, mut dispose) = (vec![], vec![]);
    let mut cold = f64::NAN;
    for cycle in 0..55 {
        let t0 = std::time::Instant::now();
        let e = ChartEngine::new(PageWidth::FollowView, 900., 700., 2.)?;
        e.render()?;
        let first = ms(t0.elapsed());
        e.click(450., 300., 1.);
        e.area_key("z".into(), false, false, false, 1.1);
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
        if cycle >= 5 {
            create.push(first);
            dispose.push(gone);
        }
    }

    // Every enabled command is handled.
    let e = ChartEngine::new(PageWidth::FollowView, 900., 700., 2.)?;
    let mut commands = vec![];
    let mut t = 2.;
    for c in CATALOG {
        t += 1.;
        let enabled = e
            .controls()?
            .commands
            .iter()
            .any(|s| s.id == c.id && s.enabled);
        let r = e.command(c.id.into(), t);
        commands.push(json!({"id": c.id, "enabled": enabled, "handled": r.handled}));
        if enabled && !r.handled {
            failures.push(format!("command {} enabled but not handled", c.id));
        }
        settle(&e, &mut t);
        // Close modal states again so later commands run on the page.
        let st = e.controls()?;
        if st.print_preview {
            e.command("view.print-preview".into(), t);
        }
        if st.document {
            e.command("navigate.document".into(), t);
        }
        settle(&e, &mut t);
    }

    // Each plain or Cmd shortcut gives the state its command gives, from the
    // same starting state (the chart, then a card with neighbours).
    let mut shortcut_pairs = 0;
    for c in CATALOG {
        let Some(s) = c.shortcut else { continue };
        let a = ChartEngine::new(PageWidth::FollowView, 900., 700., 2.)?;
        let b = ChartEngine::new(PageWidth::FollowView, 900., 700., 2.)?;
        let (mut ta, mut tb) = (1., 1.);
        for (e, t) in [(&a, &mut ta), (&b, &mut tb)] {
            e.command("navigate.board".into(), *t);
            settle(e, t);
        }
        a.command(c.id.into(), ta);
        let m = s.modifiers;
        b.area_key(s.key.into(), m.shift, m.alt, m.command, tb);
        settle(&a, &mut ta);
        settle(&b, &mut tb);
        let (sa, sb) = (snapshot(&a)?, snapshot(&b)?);
        if sa != sb {
            failures.push(format!(
                "{}: command and shortcut {:?} differ\n  command  {sa}\n  shortcut {sb}",
                c.id, s.key
            ));
        }
        shortcut_pairs += 1;
    }

    // Back at the chart, at 100 %, for the tree.
    e.command("navigate.chart".into(), t);
    settle(&e, &mut t);
    let tree = e.call(|i| i.access())?;
    if let Err(err) = tree.validate() {
        failures.push(format!("access tree invalid: {err:?}"));
    }
    let tree = AccessTree::from_core(&tree);
    let roles: std::collections::BTreeSet<String> =
        tree.nodes.iter().map(|n| format!("{:?}", n.role)).collect();
    for want in ["Document", "Heading", "StaticText", "Button"] {
        if !roles.contains(want) {
            failures.push(format!("access tree has no {want} at the chart"));
        }
    }
    drop(e);
    if live_counts() != base {
        failures.push(format!(
            "live {:?} after the command engines",
            live_counts()
        ));
    }
    let report = json!({
        "check": "m11-integration-ffi",
        "pass": failures.is_empty(),
        "failures": failures,
        "cycles": {"warmup": 5, "measured": 50},
        "create_first_frame_ms": {"cold": cold, "median": pct(&mut create.clone(), 0.5), "p95": pct(&mut create, 0.95)},
        "dispose_ms": {"median": pct(&mut dispose.clone(), 0.5), "p95": pct(&mut dispose, 0.95)},
        "live_baseline": format!("{base:?}"),
        "commands": commands,
        "shortcut_pairs": shortcut_pairs,
        "access_roles": roles,
        "access_nodes": tree.nodes.len(),
    });
    Ok(serde_json::to_string_pretty(&report).unwrap_or_default())
}
