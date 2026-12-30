//! M11: what a native application shell needs from an embedded chart area:
//! the command catalog its menus, toolbars and key commands are built from
//! ([stavro_graphics_chart::commands::CATALOG], ids exactly), the control
//! state they show, keyboard focus and key routing, the accessibility tree
//! ([stavro_application::access]) and process-wide live counts that prove a
//! closed view released everything.
//!
//! The records here are plain data so the Swift hosts build NSMenu,
//! NSToolbar, UIKeyCommand and NSAccessibilityElement / UIAccessibilityElement
//! objects from them without knowing the chart. Commands run the same code as
//! their keys: a menu item and its shortcut give the same state and frame.
use crate::{bounds, time, ChartEngine, EngineError, InkTool, Inner, Reply};
use stavro_application::access as core_access;
use stavro_application::area;
use stavro_application::Modifiers;
use stavro_graphics_chart::commands::{self as cmds, Command, CATALOG};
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
// The engine wraps a `stavro_graphics_chart::area::ChartArea`: commands,
// key routing, focus, control state and the tree are the area's own.

impl Inner {
    pub(crate) fn controls(&self) -> ControlState {
        let c = self.area.controls();
        ControlState {
            card: c.card.name().to_owned(),
            zoom_percent: c.zoom_percent,
            tool: InkTool::from_demo(c.tool),
            color: c.color.map(|i| i as u32),
            width: c.width.map(|i| i as u32),
            smoothing: c.smoothing,
            can_undo: c.can_undo,
            can_redo: c.can_redo,
            eased: c.eased,
            print_preview: c.print_preview,
            document: c.document,
            has_focus: c.has_focus,
            text_focused: self.chart().text_focused(),
            commands: CATALOG
                .iter()
                .map(|e| {
                    let s = self.area.command_state(e.command);
                    CommandState {
                        id: e.id.to_owned(),
                        enabled: s.enabled,
                        checked: s.checked,
                    }
                })
                .collect(),
        }
    }

    /// Focus in or out; focus-out cancels every contact (the M6 path). The
    /// host repaints either way (the focus ring and caret change).
    pub(crate) fn focus(&mut self, focused: bool, now: Duration) -> Reply {
        let r: Reply = self.area.focus(focused, now).into();
        Reply { repaint: true, ..r }
    }

    pub(crate) fn access(&self) -> core_access::AccessTree {
        self.area.access_tree()
    }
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
            (Some(c), Some(now)) => i.area.command(c, now).into(),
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
        self.call(move |i| i.area.takes_shortcut(&key, mods(shift, alt, command)))
            .unwrap_or(false)
    }

    /// M11 key routing (the core area's): text card first, then the
    /// catalog's plain-key shortcuts and the chart's own keys. Keys use the
    /// portable names (`"+"`, `"S"`, `"ArrowUp"`, `"Escape"`). `handled`
    /// false leaves the key to the host.
    pub fn area_key(&self, key: String, shift: bool, alt: bool, command: bool, time: f64) -> Reply {
        self.input(move |i| match self::time(time) {
            Some(now) => i.area.key(&key, mods(shift, alt, command), now).into(),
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
            Some(now) => i
                .area
                .access_action(core_access::AccessId(id), action.core(), now)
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

/// The engine's draw ops for one pass on a recording surface (caches
/// refreshed into a recording offscreen), flattened.
fn engine_ops(e: &ChartEngine) -> Result<Vec<String>, EngineError> {
    use stavro_graphics::recording;
    e.call(|i| {
        i.area
            .refresh_caches(&mut recording::Offscreen::default())
            .map_err(|message| EngineError::Render { message })?;
        let mut s = recording::Surface::default();
        i.area.render(&mut s.painter());
        Ok(recording::flatten(&s.ops)
            .iter()
            .map(|op| format!("{op:?}"))
            .collect())
    })?
}

/// The M0 chart path for the same page: a plain `FixtureChart` with the
/// engine's page width, lyric size, faces and view, zoomed to `zoom`
/// with the chart's own key, drawn on a recording surface.
fn chart_ops(e: &ChartEngine, zoom125: bool, t: f64) -> Result<Vec<String>, EngineError> {
    use stavro_graphics::recording;
    use stavro_graphics_chart::chart::{ChartConfig, FixtureChart};
    e.call(move |i| {
        let fail = |message: String| EngineError::Render { message };
        let layout = i.area.layout();
        let (w, h) = i.area.size();
        let config = ChartConfig::bundled(i.area.page_width(), layout.lyric_size);
        let mut chart = FixtureChart::new(&config, &i.book).map_err(|e| fail(e.to_string()))?;
        chart.set_text_measure(std::rc::Rc::new(i.book.clone()));
        chart.set_view(stavro_graphics::Rect(0., 0., w, h));
        if zoom125 {
            let mut now = Duration::from_secs_f64(t);
            let mut more = chart.view_key("z", now).next_frame;
            for _ in 0..40 {
                if !more {
                    break;
                }
                now += Duration::from_millis(50);
                more =
                    stavro_application::dispatch(&mut chart, stavro_application::Event::Frame, now)
                        .next_frame;
            }
        }
        chart
            .refresh_caches(&mut recording::Offscreen::default(), i.area.scale())
            .map_err(|e| fail(format!("offscreen: {e}")))?;
        let mut s = recording::Surface::default();
        stavro_application::View::render(&chart, &mut s.painter());
        Ok(recording::flatten(&s.ops)
            .iter()
            .map(|op| format!("{op:?}"))
            .collect())
    })?
}

/// The first op that differs, for a failure message.
fn first_diff(a: &[String], b: &[String]) -> String {
    match a.iter().zip(b).position(|(x, y)| x != y) {
        Some(k) => format!("op {k}: {} vs {}", a[k], b[k]),
        None => format!("{} ops vs {}", a.len(), b.len()),
    }
}

/// M11 embedding parity: the area's ops equal the M0 chart path's at 100 %
/// and 125 % and device scales 1, 1.25 and 2 (both page layouts the Apple
/// hosts use); and a display change (resize and a new scale, then back)
/// gives ops identical to a fresh area. Returns (cases, failures).
fn ops_parity() -> Result<(usize, Vec<String>), EngineError> {
    use crate::PageWidth;
    let mut failures = vec![];
    let mut cases = 0;
    for (page, (w, h)) in [
        (PageWidth::MacWindow, (1100., 800.)),
        (PageWidth::FollowView, (900., 700.)),
    ] {
        for scale in [1., 1.25, 2.] {
            for zoom125 in [false, true] {
                let e = ChartEngine::new(page, w, h, scale)?;
                let t = 1.;
                if zoom125 {
                    e.command("view.zoom-125".into(), t);
                    let mut t = t;
                    for _ in 0..40 {
                        t += 0.05;
                        e.frame(t);
                    }
                }
                let (a, b) = (engine_ops(&e)?, chart_ops(&e, zoom125, t)?);
                cases += 1;
                if a.len() < 20 {
                    failures.push(format!("parity {page:?}: only {} ops", a.len()));
                }
                if a != b {
                    failures.push(format!(
                        "parity {page:?} scale {scale} zoom {}: {}",
                        if zoom125 { 125 } else { 100 },
                        first_diff(&a, &b)
                    ));
                }
            }
        }
    }
    // Display change: resize and rescale, then back, vs a fresh area.
    let e = ChartEngine::new(PageWidth::FollowView, 900., 700., 2.)?;
    e.render()?;
    e.resize(520., 640., 1.)?;
    e.render()?;
    e.resize(900., 700., 1.25)?;
    e.render()?;
    e.resize(900., 700., 2.)?;
    let fresh = ChartEngine::new(PageWidth::FollowView, 900., 700., 2.)?;
    let (a, b) = (engine_ops(&e)?, engine_ops(&fresh)?);
    cases += 1;
    if a != b {
        failures.push(format!("display change: {}", first_diff(&a, &b)));
    }
    if e.render()?.rgba != fresh.render()?.rgba {
        failures.push("display change: pixels differ from a fresh area".into());
    }
    Ok((cases, failures))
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

    let (parity_cases, parity) = ops_parity()?;
    failures.extend(parity);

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
        "ops_parity_cases": parity_cases,
        "access_roles": roles,
        "access_nodes": tree.nodes.len(),
    });
    Ok(serde_json::to_string_pretty(&report).unwrap_or_default())
}

// ------------------------------------------------------- host memory

/// One memory sample of this process as JSON, the M10 method: `process_mb`
/// (resident, `memory-stats`), and on macOS `phys_footprint_mb` and the
/// `vm` regions from `vmmap -summary` (run on our own pid, outside any
/// timed frame). Hosts take one after a loop's warm-up and one at its end
/// and judge them with [memory_growth_check].
#[uniffi::export]
pub fn memory_sample() -> String {
    use stavro_graphics_chart::perf_check;
    let vm = perf_check::vm_summary();
    let v = serde_json::json!({
        "process_mb": memory_stats::memory_stats().map(|m| m.physical_mem as f64 / 1_048_576.),
        "phys_footprint_mb": vm.as_ref().map(|v| v["phys_footprint_mb"].clone()),
        "vm": vm,
    });
    v.to_string()
}

/// Growth between [memory_sample]s, judged as M10 and M11 judge it: on
/// macOS the physical footprint within `GROWTH_MB` (8) with the Core
/// Animation region flat within 0.25 MB, and a missing reading fails;
/// elsewhere resident memory. JSON with `"pass"`.
#[uniffi::export]
pub fn memory_growth_check(samples: Vec<String>) -> String {
    use stavro_graphics_chart::perf_check::{self, CORE_ANIMATION_FLAT_MB, GROWTH_MB};
    let plateau: Vec<serde_json::Value> = samples
        .iter()
        .map(|s| serde_json::from_str(s).unwrap_or(serde_json::Value::Null))
        .collect();
    let metric = if cfg!(target_os = "macos") {
        "phys_footprint"
    } else {
        "process"
    };
    let g = perf_check::memory_growth(metric, &plateau);
    serde_json::json!({
        "pass": g.ok && plateau.len() >= 2,
        "metric": metric,
        "samples": plateau.len(),
        "growth_mb": g.judged,
        "process_growth_mb": g.process,
        "phys_footprint_growth_mb": g.footprint,
        "core_animation_mb": g.core_animation,
        "core_animation_rise_mb": g.core_animation_rise,
        "budget": {"growth_mb_max": GROWTH_MB, "core_animation_rise_mb_max": CORE_ANIMATION_FLAT_MB},
    })
    .to_string()
}
