//! `--integration-check` (M11): the shared core every native host embeds,
//! driven headless on a controlled clock with Skia's CPU raster and judged
//! against `docs/M11-BUDGETS.md`.
//!
//! | Part | What it proves |
//! | --- | --- |
//! | `parity` | the area's M0 chart ops equal the M0 chart path at 100 % and 125 %, device scale 1, 1.25 and 2 |
//! | `commands` | every catalog command runs and changes what it should; a command and its shortcut (and alternates) give identical controls and draw ops, with and without the text card focused |
//! | `focus_routing` | the documented key/focus table |
//! | `access` | the tree validates and has the documented roles, labels, actions and bounds; actions work; bounds follow zoom, pan and rewrap |
//! | `display_change` | a scale change and a resize, each and back, give ops and pixels identical to a fresh area |
//! | `gestures` | a control change mid-stroke and focus loss mid-drag leave no open stroke or capture |
//! | `lifecycle` | create/dispose loop (5 warm-up + 50): live counts back to baseline after every dispose, memory growth, create/dispose times |
//! | `idle` | 0 frames requested in 2 s at rest with controls and the tree read every tick |
//!
//! Every part reports `pass`; a part that errors reports its message. The
//! report's top-level `pass` is the AND of all parts.

use crate::area::{self, page_width, AreaLayout, DrawingArea, PAGE_ORIGIN};
use crate::chart::{ChartConfig, FixtureChart, IPAD_PORTRAIT, MAC_WINDOW, PRINT, PRINT_LYRIC_SIZE};
use crate::chart_access::{self, BLOCK, CARDS, CARD_NODES, ROOT, STAFF, WORD};
use crate::commands::{Card, Command, Kind, Shortcut, ALTERNATE_SHORTCUTS, CATALOG};
use crate::ink::Tool;
use serde_json::{json, Value};
use stavro_graphics::access::{AccessAction, AccessId, AccessRole, AccessTree};
use stavro_graphics::recording::{flatten, top_level_blocks, Offscreen, Op, Surface};
use stavro_graphics::{
    dispatch, Event, Modifiers, Point, PointerId, PointerKind, PointerPhase, PointerSample, Rect,
    View,
};
use stavro_graphics_skia::FontBook;
use std::time::{Duration, Instant};

macro_rules! ensure {
    ($cond:expr, $($fmt:tt)+) => {
        let ok: bool = $cond;
        if !ok {
            return Err(format!($($fmt)+));
        }
    };
}

/// Memory is reported in MiB, as M10 reports it.
const MIB: f64 = 1_048_576.;
/// One frame interval of the controlled clock.
const TICK: Duration = Duration::from_millis(16);
/// Where every run's clock starts.
const T0: Duration = Duration::from_secs(1);
/// A window-sized area: the page wraps to the M0 mac-window width.
const WINDOW: (f64, f64) = (MAC_WINDOW.1 + 2. * PAGE_ORIGIN, 700.);

const CMD: Modifiers = Modifiers {
    shift: false,
    alt: false,
    command: true,
};

/// Loop sizes for [run_with] (the budgets' 5 + 50 by default).
#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub warmup: usize,
    pub cycles: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            warmup: 5,
            cycles: 50,
        }
    }
}

/// Lifecycle budgets for this OS (ms): cold, warm median, warm p95,
/// dispose median, dispose p95.
pub fn lifecycle_budget() -> [f64; 5] {
    if cfg!(target_os = "macos") {
        [600., 200., 300., 20., 50.]
    } else {
        [500., 150., 250., 20., 50.]
    }
}

/// Run every part with the budgets' loop. `memory` reads the process's
/// memory in bytes (RSS, or the physical footprint on macOS); `None` fails
/// the growth row.
pub fn run(book: &FontBook, memory: &mut dyn FnMut() -> Option<u64>) -> Value {
    run_with(book, memory, Options::default())
}

/// The `--integration-check [dir]` entry point: run, print the report,
/// save `m11-integration-<os>.json` in `dir` if given; exit 1 on any miss.
pub fn main(
    dir: Option<&std::path::Path>,
    memory: &mut dyn FnMut() -> Option<u64>,
) -> std::process::ExitCode {
    let book = match stavro_graphics_skia::fonts::bundled::book() {
        Ok(b) => b,
        Err(e) => {
            eprintln!("stavro-graphics-demo: bundled fonts: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let report = run(&book, memory);
    let text = serde_json::to_string_pretty(&report).unwrap_or_default();
    if let Some(dir) = dir {
        let path = dir.join(report_name());
        if let Err(e) = crate::export::write_file(&path, text.as_bytes()) {
            eprintln!("stavro-graphics-demo: {e}");
            return std::process::ExitCode::FAILURE;
        }
    }
    println!("{text}");
    if report["pass"] == true {
        std::process::ExitCode::SUCCESS
    } else {
        eprintln!(
            "stavro-graphics-demo: integration check failed: {}",
            report["failures"]
        );
        std::process::ExitCode::FAILURE
    }
}

fn live_json(l: area::LiveCounts) -> Value {
    json!({
        "areas": l.areas,
        "raster_surfaces": l.raster_surfaces,
        "offscreen_surfaces": l.offscreen_surfaces,
        "cache_entries": l.cache_entries,
        "cache_bytes": l.cache_bytes,
    })
}

/// `m11-integration-<os>.json`.
pub fn report_name() -> String {
    format!("m11-integration-{}.json", std::env::consts::OS)
}

pub fn run_with(book: &FontBook, memory: &mut dyn FnMut() -> Option<u64>, opts: Options) -> Value {
    // Areas created elsewhere in the process would move the live counts.
    let _guard = area::exclusive();
    let mut parts = serde_json::Map::new();
    let mut failures = Vec::new();
    let mut part = |name: &str, r: Result<Value, String>| {
        let v = match r {
            Ok(mut v) => {
                let pass = v.get("pass").and_then(Value::as_bool).unwrap_or(true);
                v["pass"] = json!(pass);
                if !pass {
                    failures.push(format!("{name}: {}", v["failures"]));
                }
                v
            }
            Err(e) => {
                failures.push(format!("{name}: {e}"));
                json!({"pass": false, "error": e})
            }
        };
        parts.insert(name.to_owned(), v);
    };
    // The lifecycle runs first so its cold create is the process's first.
    part("lifecycle", lifecycle(book, memory, opts));
    part("parity", parity(book));
    part("commands", commands(book));
    part("focus_routing", focus_routing(book));
    part("access", access(book));
    part("display_change", display_change(book));
    part("gestures", gestures(book));
    part("idle", idle(book));
    json!({
        "check": "integration",
        "milestone": "M11",
        "os": std::env::consts::OS,
        "budgets": "docs/M11-BUDGETS.md",
        "pass": failures.is_empty(),
        "failures": failures,
        "parts": parts,
    })
}

fn new_area(book: &FontBook, size: (f64, f64), scale: f64) -> Result<DrawingArea, String> {
    DrawingArea::new(size, scale, book.clone()).map_err(|e| format!("area: {e}"))
}

/// Deliver frames until the area rests; returns the clock after.
fn settle(a: &mut DrawingArea, mut now: Duration) -> Duration {
    for _ in 0..2_000 {
        if !a.wants_frame() {
            break;
        }
        now += TICK;
        a.frame(now);
    }
    now
}

/// The area's ops through the recording backend.
pub fn area_ops(a: &mut DrawingArea) -> Result<Vec<Op>, String> {
    let mut s = Surface::default();
    let mut off = Offscreen::default();
    a.render_with(&mut s.painter(), &mut off)?;
    Ok(s.ops)
}

/// Ops as text with offscreen pictures inlined and image serials removed
/// (two areas number their images differently; sizes and scales stay).
pub fn ops_text(ops: &[Op]) -> String {
    let text = format!("{:?}", flatten(ops));
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(i) = rest.find("Image(") {
        out.push_str(&rest[..i + 6]);
        rest = &rest[i + 6..];
        let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
        if digits > 0 && rest[digits..].starts_with(' ') {
            rest = &rest[digits + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// The M0 chart's own block: the last balanced top-level save/restore.
fn m0_block(ops: &[Op]) -> &[Op] {
    match top_level_blocks(ops).pop() {
        Some(r) => &ops[r],
        None => ops,
    }
}

fn word_point(chart: &FixtureChart, text: &str) -> Option<Point> {
    let r = chart.words().iter().find(|w| w.text == text)?.rects[0];
    Some(
        chart
            .transform()
            .to_view(Point(r.0 + r.2 / 2., r.1 + r.3 / 2.)),
    )
}

fn mouse(phase: PointerPhase, at: Point) -> Event<'static> {
    Event::Pointer(PointerSample::new(
        PointerId(1),
        PointerKind::Mouse,
        phase,
        at,
    ))
}

/// A short pen stroke on the chart page.
fn stroke(a: &mut DrawingArea, mut now: Duration) -> Duration {
    a.command(Command::Tool(Tool::Pen), now);
    let pts = [Point(200., 220.), Point(240., 230.), Point(280., 250.)];
    a.input(mouse(PointerPhase::Down, pts[0]), now);
    for p in &pts[1..] {
        now += TICK;
        a.input(mouse(PointerPhase::Move, *p), now);
    }
    now += TICK;
    a.input(mouse(PointerPhase::Up, pts[2]), now);
    now
}

// ---------------------------------------------------------------- parity

/// The three M0 cases (name, page width, lyric size).
pub const M0_CASES: [(&str, f64, f64); 3] = [
    (IPAD_PORTRAIT.0, IPAD_PORTRAIT.1, area::LYRIC_SIZE),
    (MAC_WINDOW.0, MAC_WINDOW.1, area::LYRIC_SIZE),
    (PRINT.0, PRINT.1, PRINT_LYRIC_SIZE),
];

fn parity(book: &FontBook) -> Result<Value, String> {
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    for (name, width, lyric) in M0_CASES {
        let config = ChartConfig::bundled(width, lyric);
        for zoom in [false, true] {
            let percent = if zoom { 125 } else { 100 };
            // The M0 chart path (demo/tests/m0_ops.rs).
            let mut chart = FixtureChart::new(&config, book).map_err(|e| e.to_string())?;
            if zoom {
                dispatch(&mut chart, Event::Key("z"), T0);
            }
            let at = word_point(&chart, "lamp").ok_or("no word lamp")?;
            ensure!(
                dispatch(&mut chart, Event::Click(at), T0).handled,
                "M0 click not handled"
            );
            dispatch(&mut chart, Event::Frame, T0 + Duration::from_millis(200));
            let mut s = Surface::default();
            chart.render(&mut s.painter());
            let want = format!("{:?}", m0_block(&s.ops));
            // Wide and tall enough that nothing is culled at 125 %.
            let size = (width + 2. * PAGE_ORIGIN, chart.page_size().1 * 1.25 + 200.);
            for scale in [1., 1.25, 2.] {
                let layout = AreaLayout::fixed(width, lyric);
                let mut a = DrawingArea::with_layout(size, scale, book.clone(), layout)
                    .map_err(|e| format!("area: {e}"))?;
                if zoom {
                    a.key("z", Modifiers::NONE, T0);
                }
                let at = word_point(a.chart(), "lamp").ok_or("no word lamp")?;
                ensure!(
                    a.input(Event::Click(at), T0).handled,
                    "area click not handled"
                );
                a.frame(T0 + Duration::from_millis(200));
                let ops = area_ops(&mut a)?;
                let got = format!("{:?}", m0_block(&ops));
                let same = got == want;
                let frame = a.render_rgba()?;
                let (w, h) = (frame.width, frame.height);
                let px_ok = (w, h)
                    == (
                        (size.0 * scale).ceil() as u32,
                        (size.1 * scale).ceil() as u32,
                    );
                if !same {
                    failures.push(format!("{name} {percent} % scale {scale}: M0 ops differ"));
                }
                if !px_ok {
                    failures.push(format!("{name} scale {scale}: frame {w}x{h}"));
                }
                rows.push(json!({
                    "case": name,
                    "zoom_percent": percent,
                    "device_scale": scale,
                    "m0_ops": m0_block(&ops).len(),
                    "identical": same,
                    "frame_px": [w, h],
                }));
            }
        }
    }
    Ok(json!({"pass": failures.is_empty(), "failures": failures, "rows": rows}))
}

// -------------------------------------------------------------- commands

/// State a command is run from, so that it has something to change.
fn setup(a: &mut DrawingArea, c: Command, mut now: Duration) -> Duration {
    match c {
        Command::Undo | Command::Clear => now = stroke(a, now),
        Command::Redo => {
            now = stroke(a, now);
            a.command(Command::Undo, now);
        }
        Command::Next | Command::Previous | Command::Show(Card::Chart) => {
            a.command(Command::Show(Card::Board), now);
        }
        Command::ZoomActual => {
            a.command(Command::Zoom125, now);
        }
        Command::Tool(t) => {
            let other = if t == Tool::Select {
                Tool::Pen
            } else {
                Tool::Select
            };
            a.command(Command::Tool(other), now);
        }
        Command::Color(i) => {
            a.command(Command::Color((i + 1) % 4), now);
        }
        Command::Width(i) => {
            a.command(Command::Width((i + 1) % 3), now);
        }
        _ => {}
    }
    settle(a, now)
}

struct Snapshot {
    controls: crate::area::ControlState,
    ops: String,
}

fn snapshot(a: &mut DrawingArea) -> Result<Snapshot, String> {
    let ops = ops_text(&area_ops(a)?);
    Ok(Snapshot {
        controls: a.controls(),
        ops,
    })
}

fn shortcut_label(s: &Shortcut) -> String {
    let mut out = String::new();
    if s.modifiers.command {
        out.push_str("Cmd+");
    }
    if s.modifiers.shift {
        out.push_str("Shift+");
    }
    out.push_str(s.key);
    out
}

/// Run `via` on a fresh area after `prepare`, then settle.
fn after(
    book: &FontBook,
    prepare: &dyn Fn(&mut DrawingArea, Duration) -> Duration,
    via: &dyn Fn(&mut DrawingArea, Duration),
) -> Result<(Snapshot, Snapshot), String> {
    let mut a = new_area(book, WINDOW, 1.)?;
    let now = prepare(&mut a, T0);
    let before = snapshot(&mut a)?;
    let now = now + TICK;
    via(&mut a, now);
    settle(&mut a, now);
    Ok((before, snapshot(&mut a)?))
}

fn commands(book: &FontBook) -> Result<Value, String> {
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    let mut compare = |id: &str,
                       label: &str,
                       prepare: &dyn Fn(&mut DrawingArea, Duration) -> Duration,
                       c: Command,
                       key: Option<(&str, Modifiers)>|
     -> Result<(), String> {
        let (before, by_command) = after(book, prepare, &|a, now| {
            a.command(c, now);
        })?;
        let changed = before.controls != by_command.controls || before.ops != by_command.ops;
        if !changed {
            failures.push(format!("{id}: the command changed nothing"));
        }
        let mut row = json!({"id": id, "runs": changed});
        if let Some((k, m)) = key {
            let (_, by_key) = after(book, prepare, &|a, now| {
                a.key(k, m, now);
            })?;
            let same_state = by_key.controls == by_command.controls;
            let same_ops = by_key.ops == by_command.ops;
            if !(same_state && same_ops) {
                failures.push(format!(
                    "{id}: shortcut {label} differs (state {same_state}, ops {same_ops})"
                ));
            }
            row["shortcut"] = json!(label);
            row["identical"] = json!(same_state && same_ops);
        }
        rows.push(row);
        Ok(())
    };
    for info in CATALOG {
        let c = info.command;
        let prepare = move |a: &mut DrawingArea, now| setup(a, c, now);
        let key = info.shortcut.map(|s| (s.key, s.modifiers));
        let label = info
            .shortcut
            .map(|s| shortcut_label(&s))
            .unwrap_or_default();
        compare(info.id, &label, &prepare, c, key)?;
        for (s, id) in ALTERNATE_SHORTCUTS.iter().filter(|(_, id)| *id == info.id) {
            let label = shortcut_label(s);
            compare(id, &label, &prepare, c, Some((s.key, s.modifiers)))?;
        }
    }
    // Undo and redo of the focused text: the menu item and Ctrl/Cmd+Z.
    let typed = |a: &mut DrawingArea, now: Duration| {
        a.access_action(AccessId(BLOCK), AccessAction::Focus, now);
        a.key("x", Modifiers::NONE, now);
        a.key("y", Modifiers::NONE, now);
        now
    };
    compare(
        "edit.undo (text)",
        "Cmd+z",
        &typed,
        Command::Undo,
        Some(("z", CMD)),
    )?;
    let undone = |a: &mut DrawingArea, now: Duration| {
        let now = typed(a, now);
        a.command(Command::Undo, now);
        now
    };
    let redo = Modifiers { shift: true, ..CMD };
    compare(
        "edit.redo (text)",
        "Cmd+Shift+z",
        &undone,
        Command::Redo,
        Some(("z", redo)),
    )?;
    compare(
        "edit.redo (text) alt",
        "Cmd+y",
        &undone,
        Command::Redo,
        Some(("y", CMD)),
    )?;
    // The radio and check commands report their state.
    let mut a = new_area(book, WINDOW, 1.)?;
    for info in CATALOG.iter().filter(|i| i.kind != Kind::Action) {
        let now = setup(&mut a, info.command, T0);
        a.command(info.command, now);
        let now = settle(&mut a, now);
        let st = a.command_state(info.command);
        if !st.enabled || (info.kind == Kind::Radio && !st.checked) {
            failures.push(format!("{}: state {st:?} after running it", info.id));
        }
        // Leave toggles off for the next row.
        if info.kind == Kind::Check && st.checked {
            a.command(info.command, now);
            settle(&mut a, now);
        }
    }
    Ok(json!({
        "pass": failures.is_empty(),
        "failures": failures,
        "catalog": CATALOG.len(),
        "rows": rows,
    }))
}

// --------------------------------------------------------- focus routing

fn focus_routing(book: &FontBook) -> Result<Value, String> {
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    let alt = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    // (text focused, key, modifiers, takes_shortcut, handled, what else holds)
    type Probe = fn(&DrawingArea) -> bool;
    let table: [(bool, &str, Modifiers, bool, bool, &str, Probe); 12] = [
        (
            false,
            "g",
            Modifiers::NONE,
            false,
            true,
            "plain key navigates",
            |a| a.controls().card == Card::Gallery,
        ),
        (
            false,
            "p",
            CMD,
            false,
            true,
            "Cmd+P opens the preview",
            |a| a.controls().print_preview,
        ),
        (false, "]", CMD, false, true, "Cmd+] is next card", |a| {
            a.controls().card == Card::Gallery
        }),
        (
            false,
            "q",
            CMD,
            false,
            false,
            "unknown accelerator is the host's",
            |_| true,
        ),
        (
            false,
            "g",
            alt,
            false,
            false,
            "Alt+key is the host's",
            |a| a.controls().card == Card::Chart,
        ),
        (
            false,
            "Tab",
            Modifiers::NONE,
            false,
            false,
            "Tab is the host's (focus traversal)",
            |_| true,
        ),
        (
            true,
            "g",
            Modifiers::NONE,
            true,
            true,
            "text takes a typed key",
            |a| {
                a.controls().card != Card::Gallery
                    && a.chart()
                        .text()
                        .is_some_and(|t| t.blocks[0].doc.text.starts_with('g'))
            },
        ),
        (true, "z", CMD, true, true, "text takes Cmd+Z", |a| {
            a.controls().focused.is_some()
        }),
        (true, "a", CMD, true, true, "text takes Cmd+A", |a| {
            a.chart().text().is_some_and(|t| !t.selection().is_empty())
        }),
        (
            true,
            "p",
            CMD,
            false,
            true,
            "Cmd+P stays the host's menu item",
            |a| a.controls().print_preview,
        ),
        (
            true,
            "]",
            CMD,
            false,
            false,
            "Cmd+] goes to the host menu",
            |a| a.controls().card == Card::Chart,
        ),
        (
            true,
            "Tab",
            Modifiers::NONE,
            false,
            false,
            "Tab leaves the text",
            |_| true,
        ),
    ];
    for (text, key, m, takes, handled, what, probe) in table {
        let mut a = new_area(book, WINDOW, 1.)?;
        a.focus(true, T0);
        if text {
            a.access_action(AccessId(BLOCK), AccessAction::Focus, T0);
            if !a.chart().text_focused() {
                return Err("Focus on the text block did not focus it".into());
            }
            // The caret at the start, so a typed key leads the block.
        }
        let got_takes = a.takes_shortcut(key, m);
        let r = a.key(key, m, T0 + TICK);
        settle(&mut a, T0 + TICK);
        let ok = got_takes == takes && r.handled == handled && probe(&a);
        if !ok {
            failures.push(format!(
                "{what}: takes {got_takes} (want {takes}), handled {} (want {handled}), probe {}",
                r.handled,
                probe(&a)
            ));
        }
        rows.push(json!({
            "text_focused": text,
            "key": key,
            "modifiers": crate::replay::mods_name(m),
            "takes_shortcut": got_takes,
            "handled": r.handled,
            "rule": what,
            "pass": ok,
        }));
    }
    // M9: the open print preview owns its plain keys (the ink shortcuts
    // stand aside); Cmd keys stay the host's.
    let preview_rows: [(&str, Modifiers, bool, &str); 4] = [
        (
            "p",
            Modifiers::NONE,
            true,
            "preview takes p (pen unchanged)",
        ),
        (
            "e",
            Modifiers::NONE,
            true,
            "preview takes e (pen unchanged)",
        ),
        ("a", Modifiers::NONE, true, "preview takes a (paper)"),
        ("p", CMD, false, "Cmd+P stays the host's (closes it)"),
    ];
    for (key, m, takes, what) in preview_rows {
        let mut a = new_area(book, WINDOW, 1.)?;
        a.focus(true, T0);
        a.command(Command::PrintPreview, T0);
        let now = settle(&mut a, T0);
        let tool = a.controls().tool;
        let got_takes = a.takes_shortcut(key, m);
        let r = a.key(key, m, now + TICK);
        settle(&mut a, now + TICK);
        let ok = got_takes == takes && r.handled && a.controls().tool == tool;
        if !ok {
            failures.push(format!(
                "{what}: takes {got_takes} (want {takes}), handled {}, tool {:?} (was {tool:?})",
                r.handled,
                a.controls().tool
            ));
        }
        rows.push(json!({
            "text_focused": false,
            "preview_open": true,
            "key": key,
            "modifiers": crate::replay::mods_name(m),
            "takes_shortcut": got_takes,
            "handled": r.handled,
            "rule": what,
            "pass": ok,
        }));
    }
    // A focused desk child takes keys; Escape gives focus back.
    let mut a = new_area(book, WINDOW, 1.)?;
    a.command(Command::Show(Card::Desk), T0);
    let now = settle(&mut a, T0);
    let desk = a.chart().desk_bounds();
    let t = a.chart().transform();
    // Press each grid point of the desk until a child takes focus.
    let mut focused = false;
    'probe: for fy in [0.3, 0.5, 0.7] {
        for fx in [0.2, 0.4, 0.6, 0.8] {
            let p = t.to_view(Point(desk.0 + desk.2 * fx, desk.1 + desk.3 * fy));
            a.input(mouse(PointerPhase::Down, p), now);
            a.input(mouse(PointerPhase::Up, p), now);
            if matches!(a.controls().focused, Some(area::FocusedChild::Desk(_))) {
                focused = true;
                break 'probe;
            }
        }
    }
    let escape = a.key("Escape", Modifiers::NONE, now + TICK);
    let cleared = a.controls().focused.is_none();
    if !(focused && escape.handled && cleared) {
        failures.push(format!(
            "desk focus: focused {focused}, Escape handled {}, cleared {cleared}",
            escape.handled
        ));
    }
    rows.push(json!({"rule": "a focused desk child takes keys; Escape clears it", "pass": focused && escape.handled && cleared}));
    Ok(json!({"pass": failures.is_empty(), "failures": failures, "rows": rows}))
}

// ---------------------------------------------------------------- access

fn approx(a: Rect, b: Rect) -> bool {
    let e = 1e-6;
    (a.0 - b.0).abs() < e && (a.1 - b.1).abs() < e && (a.2 - b.2).abs() < e && (a.3 - b.3).abs() < e
}

fn word_node(tree: &AccessTree, label: &str) -> Option<(AccessId, Rect, bool)> {
    tree.nodes
        .iter()
        .find(|n| n.role == AccessRole::Button && n.label == label)
        .map(|n| (n.id, n.bounds, n.selected))
}

fn access(book: &FontBook) -> Result<Value, String> {
    let mut failures: Vec<String> = Vec::new();
    let mut check = |ok: bool, what: String| {
        if !ok {
            failures.push(what);
        }
    };
    let mut a = new_area(book, WINDOW, 1.)?;
    let tree = a.access_tree();
    tree.validate()
        .map_err(|e| format!("tree invalid: {e:?}"))?;
    let root = tree.root().ok_or("no root")?;
    check(
        root.role == AccessRole::Document,
        "root is a Document".into(),
    );
    check(!root.label.is_empty(), "root has the song title".into());
    check(
        root.actions.contains(AccessAction::Increment)
            && root.actions.contains(AccessAction::Decrement),
        "root zooms".into(),
    );
    let count = |role: AccessRole| tree.nodes.iter().filter(|n| n.role == role).count();
    let h1 = count(AccessRole::Heading { level: 1 });
    let h2 = count(AccessRole::Heading { level: 2 });
    check(h1 == 1, format!("one level-1 heading, got {h1}"));
    check(h2 >= 1, format!("section headings, got {h2}"));
    let lines: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.role == AccessRole::Group && n.id.0 >= chart_access::LINE && n.id.0 < WORD)
        .collect();
    check(!lines.is_empty(), "lyric line groups".into());
    let chorded = lines
        .iter()
        .filter(|n| n.description.contains(" on "))
        .count();
    check(chorded > 0, "lyric lines describe their chords".into());
    let first_chords = lines
        .iter()
        .find(|n| !n.description.is_empty())
        .map(|n| n.description.clone())
        .unwrap_or_default();
    let words = count(AccessRole::Button);
    check(
        words == a.chart().words().len(),
        format!(
            "every word is a button: {words} of {}",
            a.chart().words().len()
        ),
    );
    let staff = tree.get(STAFF).ok_or("no staff node")?;
    check(
        staff.role == AccessRole::Figure && staff.description == chart_access::STAFF_DESCRIPTION,
        "the staff is a described figure".into(),
    );
    let cards = tree
        .nodes
        .iter()
        .filter(|n| (CARDS..CARDS + CARD_NODES.len() as u64).contains(&n.id.0))
        .count();
    check(cards == CARD_NODES.len(), format!("card groups: {cards}"));
    let inputs: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.role == AccessRole::TextInput)
        .collect();
    check(
        inputs.len() == 2
            && inputs
                .iter()
                .all(|n| n.text.as_ref().is_some_and(|t| !t.value.is_empty())),
        format!("two text inputs with values, got {}", inputs.len()),
    );
    // Every word's bounds are its page rects under the displayed transform.
    let consistent = |a: &DrawingArea, tree: &AccessTree| -> bool {
        let t = a.chart().transform();
        a.chart().words().iter().enumerate().all(|(i, w)| {
            let Some(n) = tree.get(AccessId(WORD + i as u64)) else {
                return false;
            };
            let r = w.rects.iter().skip(1).fold(w.rects[0], |u, r| {
                let (l, tp) = (u.0.min(r.0), u.1.min(r.1));
                Rect(
                    l,
                    tp,
                    (u.0 + u.2).max(r.0 + r.2) - l,
                    (u.1 + u.3).max(r.1 + r.3) - tp,
                )
            });
            let o = t.to_view(Point(r.0, r.1));
            approx(n.bounds, Rect(o.0, o.1, r.2 * t.scale, r.3 * t.scale))
        })
    };
    check(consistent(&a, &tree), "word bounds at 100 %".into());

    // Click selects the word, as a tap does.
    let (lamp, b100, _) = word_node(&tree, "lamp").ok_or("no lamp button")?;
    let r = a.access_action(lamp, AccessAction::Click, T0);
    let now = settle(&mut a, T0);
    let tree = a.access_tree();
    check(
        r.handled && word_node(&tree, "lamp").is_some_and(|w| w.2),
        "Click selects the word".into(),
    );
    // Increment zooms one step about the centre: bounds grow by the step.
    a.access_action(ROOT, AccessAction::Increment, now);
    let now = settle(&mut a, now);
    let tree = a.access_tree();
    let (_, b110, _) = word_node(&tree, "lamp").ok_or("no lamp")?;
    let ratio = b110.2 / b100.2;
    check(
        (ratio - crate::interact::ZOOM_STEP).abs() < 1e-9,
        format!("Increment scales bounds by the zoom step, got {ratio}"),
    );
    check(consistent(&a, &tree), "word bounds after Increment".into());
    a.access_action(ROOT, AccessAction::Decrement, now);
    let now = settle(&mut a, now);
    check(
        (a.controls().zoom_percent - 100.).abs() < 1e-9,
        "Decrement zooms back".into(),
    );
    // Pan moves bounds by the delta.
    let before = word_node(&a.access_tree(), "lamp").ok_or("no lamp")?.1;
    a.input(
        Event::Pan {
            delta: Point(-30., -40.),
        },
        now,
    );
    let now = settle(&mut a, now);
    let after = word_node(&a.access_tree(), "lamp").ok_or("no lamp")?.1;
    check(
        (after.0 - before.0 + 30.).abs() < 1e-9 && (after.1 - before.1 + 40.).abs() < 1e-9,
        format!("Pan moves bounds: {before:?} -> {after:?}"),
    );
    // Rewrap: a narrow area moves words onto new lines; bounds follow.
    a.resize(500., 700.).map_err(|e| e.to_string())?;
    let tree = a.access_tree();
    tree.validate()
        .map_err(|e| format!("tree after rewrap: {e:?}"))?;
    check(consistent(&a, &tree), "word bounds after rewrap".into());
    let narrow_root = tree.root().ok_or("no root")?.bounds;
    check(
        (narrow_root.2 - page_width(500.)).abs() < 1.,
        format!("root width follows rewrap: {}", narrow_root.2),
    );
    // ScrollIntoView brings a card to the top.
    let desk = CARD_NODES
        .iter()
        .position(|c| c.0 == Card::Desk)
        .unwrap_or(0) as u64;
    a.access_action(AccessId(CARDS + desk), AccessAction::ScrollIntoView, now);
    let now = settle(&mut a, now);
    check(
        a.controls().card == Card::Desk,
        "ScrollIntoView shows the card".into(),
    );
    // Focus on a text block: the tree's focus, caret and selection.
    a.access_action(AccessId(BLOCK + 1), AccessAction::Focus, now);
    // End, then Shift+Home selects the line (the block is right to left).
    a.key("End", Modifiers::NONE, now);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };
    a.key("Home", shift, now);
    let tree = a.access_tree();
    let node = tree.get(AccessId(BLOCK + 1)).ok_or("no block 2")?;
    let text = node.text.clone().unwrap_or_default();
    check(
        tree.focus == Some(AccessId(BLOCK + 1))
            && node.focused
            && text.selection.is_some_and(|(s, e)| e > s)
            && text.caret <= text.value.len(),
        format!("focused text input with caret and selection: {text:?}"),
    );
    // The open document is modal: the tree is its root alone.
    a.command(Command::Show(Card::Document), now);
    let tree = a.access_tree();
    check(
        tree.nodes.len() == 1 && tree.root().is_some_and(|r| r.label.contains("document")),
        format!("document tree: {} nodes", tree.nodes.len()),
    );
    Ok(json!({
        "pass": failures.is_empty(),
        "failures": failures,
        "headings": [h1, h2],
        "lyric_lines": lines.len(),
        "first_chords": first_chords,
        "words": words,
    }))
}

// -------------------------------------------------------- display change

type Change = dyn Fn(&mut DrawingArea) -> Result<(), String>;

fn display_change(book: &FontBook) -> Result<Value, String> {
    let mut failures = Vec::new();
    let mut fresh = new_area(book, WINDOW, 1.)?;
    let want_ops = ops_text(&area_ops(&mut fresh)?);
    let want_px = fresh.render_rgba()?.data.to_vec();
    let mut rows = Vec::new();
    let changes: [(&str, &Change); 3] = [
        ("scale 2 and back", &|a| {
            a.set_scale(2.);
            a.render_rgba()?;
            a.set_scale(1.);
            Ok(())
        }),
        ("resize 600x500 and back", &|a| {
            a.resize(600., 500.).map_err(|e| e.to_string())?;
            a.render_rgba()?;
            a.resize(WINDOW.0, WINDOW.1).map_err(|e| e.to_string())
        }),
        ("scale 1.25 with resize 1400x900 and back", &|a| {
            a.set_scale(1.25);
            a.resize(1400., 900.).map_err(|e| e.to_string())?;
            a.render_rgba()?;
            a.set_scale(1.);
            a.resize(WINDOW.0, WINDOW.1).map_err(|e| e.to_string())
        }),
    ];
    for (name, change) in changes {
        let mut a = new_area(book, WINDOW, 1.)?;
        a.render_rgba()?;
        change(&mut a)?;
        let ops = ops_text(&area_ops(&mut a)?) == want_ops;
        let px = a.render_rgba()?.data == want_px.as_slice();
        if !(ops && px) {
            failures.push(format!(
                "{name}: ops identical {ops}, pixels identical {px}"
            ));
        }
        rows.push(json!({"change": name, "ops_identical": ops, "pixels_identical": px}));
    }
    Ok(json!({"pass": failures.is_empty(), "failures": failures, "rows": rows}))
}

// -------------------------------------------------------------- gestures

fn gestures(book: &FontBook) -> Result<Value, String> {
    let mut failures = Vec::new();
    // A colour and width change mid-stroke: the stroke keeps what it began
    // with and closes normally; the next stroke uses the new colour.
    let mut a = new_area(book, WINDOW, 1.)?;
    let mut now = T0;
    a.command(Command::Tool(Tool::Pen), now);
    let began = a.chart().ink().color;
    a.input(mouse(PointerPhase::Down, Point(200., 220.)), now);
    now += TICK;
    a.input(mouse(PointerPhase::Move, Point(240., 230.)), now);
    a.command(Command::Color(1), now);
    a.command(Command::Width(2), now);
    now += TICK;
    a.input(mouse(PointerPhase::Move, Point(280., 250.)), now);
    now += TICK;
    a.input(mouse(PointerPhase::Up, Point(280., 250.)), now);
    let ink = a.chart().ink();
    let strokes = ink.strokes().len();
    let kept = ink.strokes().first().map(|s| s.color);
    let mid_ok = strokes == 1 && ink.open_stroke().is_none() && kept == Some(began);
    if !mid_ok {
        failures.push(format!(
            "control mid-stroke: {strokes} strokes, colour {kept:?} (began {began:?}), open {}",
            ink.open_stroke().is_some()
        ));
    }
    let now2 = stroke(&mut a, now + TICK);
    let second = a.chart().ink().strokes().get(1).map(|s| s.color);
    let next_ok = second == crate::commands::color(1);
    if !next_ok {
        failures.push(format!("next stroke colour {second:?}"));
    }
    // Focus loss mid-drag cancels the contact: no open stroke, the late Up
    // adds nothing, and a new stroke works.
    let mut now = now2 + TICK;
    let before = a.chart().ink().strokes().len();
    a.input(mouse(PointerPhase::Down, Point(300., 300.)), now);
    now += TICK;
    a.input(mouse(PointerPhase::Move, Point(340., 320.)), now);
    let open = a.chart().ink().open_stroke().is_some();
    a.focus(false, now);
    let cancelled = a.chart().ink().open_stroke().is_none();
    now += TICK;
    a.input(mouse(PointerPhase::Up, Point(340., 320.)), now);
    let after = a.chart().ink().strokes().len();
    let blur_ok = open && cancelled && after == before;
    if !blur_ok {
        failures.push(format!(
            "focus loss mid-drag: open before {open}, cancelled {cancelled}, strokes {before} -> {after}"
        ));
    }
    a.focus(true, now);
    stroke(&mut a, now + TICK);
    let resumed = a.chart().ink().strokes().len() == after + 1;
    if !resumed {
        failures.push("a stroke after focus returns".into());
    }
    // A pinch zoom with a control change between its samples keeps its
    // anchor: the two-finger gesture is not broken by a menu command.
    let mut b = new_area(book, WINDOW, 1.)?;
    let t = T0;
    b.command(Command::Tool(Tool::Select), t);
    let touch = |id, phase, at| {
        Event::Pointer(PointerSample::new(
            PointerId(id),
            PointerKind::Touch,
            phase,
            at,
        ))
    };
    b.input(touch(10, PointerPhase::Down, Point(300., 300.)), t);
    b.input(touch(11, PointerPhase::Down, Point(500., 300.)), t);
    b.input(touch(11, PointerPhase::Move, Point(550., 300.)), t + TICK);
    b.command(Command::Smoothing, t + TICK);
    b.input(
        touch(11, PointerPhase::Move, Point(600., 300.)),
        t + TICK * 2,
    );
    b.input(touch(10, PointerPhase::Up, Point(300., 300.)), t + TICK * 3);
    b.input(touch(11, PointerPhase::Up, Point(600., 300.)), t + TICK * 3);
    settle(&mut b, t + TICK * 3);
    let zoom = b.controls().zoom_percent;
    let pinch_ok = zoom > 100. && b.chart().ink().strokes().is_empty();
    if !pinch_ok {
        failures.push(format!("pinch with a control mid-gesture: zoom {zoom}"));
    }
    Ok(json!({
        "pass": failures.is_empty(),
        "failures": failures,
        "control_mid_stroke": mid_ok && next_ok,
        "focus_loss_mid_drag": blur_ok && resumed,
        "pinch_with_control": pinch_ok,
        "pinch_zoom_percent": zoom,
    }))
}

// ------------------------------------------------------------- lifecycle

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn percentile(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let i = ((p / 100. * s.len() as f64).ceil() as usize).clamp(1, s.len()) - 1;
    s[i]
}

/// One create → first frame → click, key → frame → dispose cycle. Returns
/// (create→first frame, dispose, most offscreens held, report).
fn cycle(book: &FontBook) -> Result<(Duration, Duration, usize, area::DisposeReport), String> {
    let began = Instant::now();
    let mut a = new_area(book, WINDOW, 1.)?;
    a.render_rgba()?;
    let first = began.elapsed();
    let mut now = T0;
    let at = word_point(a.chart(), "lamp").ok_or("no lamp")?;
    a.input(Event::Click(at), now);
    // J eases to the image board: its caches render offscreen.
    a.key("j", Modifiers::NONE, now);
    now += Duration::from_millis(250);
    a.frame(now);
    a.render_rgba()?;
    let held = area::live().offscreen_surfaces;
    let d = Instant::now();
    let report = a.dispose();
    Ok((first, d.elapsed(), held, report))
}

fn lifecycle(
    book: &FontBook,
    memory: &mut dyn FnMut() -> Option<u64>,
    opts: Options,
) -> Result<Value, String> {
    let budget = lifecycle_budget();
    let baseline = area::live();
    let mut failures = Vec::new();
    let mut leaks = Vec::new();
    let mut creates = Vec::new();
    let mut disposes = Vec::new();
    let mut offscreen_peak = 0;
    let mut cold = None;
    let mut mem_warm = None;
    for i in 0..opts.warmup + opts.cycles {
        if i == opts.warmup {
            mem_warm = memory();
        }
        let (first, dispose, held, report) = cycle(book)?;
        cold.get_or_insert(first);
        offscreen_peak = offscreen_peak.max(held);
        let now = area::live();
        if now != baseline || report.offscreen_left != 0 {
            leaks.push(format!(
                "cycle {i}: {now:?} (left {})",
                report.offscreen_left
            ));
        }
        if i >= opts.warmup {
            creates.push(ms(first));
            disposes.push(ms(dispose));
        }
    }
    let mem_end = memory();
    let cold_ms = ms(cold.unwrap_or_default());
    let (warm50, warm95) = (percentile(&creates, 50.), percentile(&creates, 95.));
    let (disp50, disp95) = (percentile(&disposes, 50.), percentile(&disposes, 95.));
    let growth = match (mem_warm, mem_end) {
        (Some(a), Some(b)) => Some(b as f64 / MIB - a as f64 / MIB),
        _ => None,
    };
    let judge = |name: &str, got: f64, max: f64, failures: &mut Vec<String>| {
        if got.is_nan() || got > max {
            failures.push(format!("{name} {got:.2} ms > {max} ms"));
        }
    };
    judge("cold create→first frame", cold_ms, budget[0], &mut failures);
    judge(
        "warm create→first frame median",
        warm50,
        budget[1],
        &mut failures,
    );
    judge(
        "warm create→first frame p95",
        warm95,
        budget[2],
        &mut failures,
    );
    judge("dispose median", disp50, budget[3], &mut failures);
    judge("dispose p95", disp95, budget[4], &mut failures);
    if !leaks.is_empty() {
        failures.push(format!(
            "live resources above baseline: {}",
            leaks.join("; ")
        ));
    }
    if offscreen_peak == 0 {
        failures.push("the cycle never held an offscreen surface (not exercised)".into());
    }
    match growth {
        Some(g) if g <= 8. => {}
        Some(g) => failures.push(format!("memory growth {g:.2} MB > 8 MB")),
        None => failures.push("memory reading missing".into()),
    }
    let max = |v: &[f64]| v.iter().copied().fold(f64::NAN, f64::max);
    Ok(json!({
        "pass": failures.is_empty(),
        "failures": failures,
        "warmup": opts.warmup,
        "cycles": opts.cycles,
        "build": if cfg!(debug_assertions) { "debug" } else { "release" },
        "budget_ms": {"cold": budget[0], "warm_median": budget[1], "warm_p95": budget[2],
                      "dispose_median": budget[3], "dispose_p95": budget[4]},
        "create_first_frame_ms": {"cold": cold_ms, "median": warm50, "p95": warm95, "max": max(&creates)},
        "dispose_ms": {"median": disp50, "p95": disp95, "max": max(&disposes)},
        "live_baseline": live_json(baseline),
        "live_after": live_json(area::live()),
        "offscreen_peak": offscreen_peak,
        "memory_mb": {"after_warmup": mem_warm.map(|m| m as f64 / MIB),
                      "after_loop": mem_end.map(|m| m as f64 / MIB),
                      "growth": growth, "budget": 8},
    }))
}

// ------------------------------------------------------------------ idle

fn idle(book: &FontBook) -> Result<Value, String> {
    let mut a = new_area(book, WINDOW, 1.)?;
    a.focus(true, T0);
    a.render_rgba()?;
    let at = word_point(a.chart(), "lamp").ok_or("no lamp")?;
    a.input(Event::Click(at), T0);
    a.key("+", Modifiers::NONE, T0);
    let mut now = settle(&mut a, T0);
    a.render_rgba()?;
    // The host paints what is pending, then the area is at rest.
    a.take_redraw();
    let end = now + Duration::from_secs(2);
    let mut frames = 0;
    let mut redraws = 0;
    while now < end {
        now += TICK;
        // A host's menus and accessibility bridge read state every tick.
        let _ = a.controls();
        let _ = a.access_tree();
        for info in CATALOG {
            let _ = a.command_state(info.command);
        }
        if a.wants_frame() {
            frames += 1;
            a.frame(now);
        }
        if a.take_redraw() {
            redraws += 1;
        }
    }
    let pass = frames == 0 && redraws == 0;
    Ok(json!({
        "pass": pass,
        "failures": if pass { vec![] } else { vec![format!("{frames} frames, {redraws} redraws in 2 s")] },
        "frames_requested": frames,
        "redraws": redraws,
        "seconds": 2,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    fn book() -> FontBook {
        bundled::book().unwrap()
    }

    fn pass(v: &Value) {
        assert_eq!(v["pass"], json!(true), "{v:#}");
    }

    #[test]
    fn ops_text_drops_image_serials() {
        assert_eq!(ops_text(&[]), "[]",);
        let s = "x Image(12 3x4 px @1) y Image(7 1x1 px @2)";
        // The same normalisation on a plain string.
        let mut out = String::new();
        let mut rest = s;
        while let Some(i) = rest.find("Image(") {
            out.push_str(&rest[..i + 6]);
            rest = &rest[i + 6..];
            let d = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
            if d > 0 && rest[d..].starts_with(' ') {
                rest = &rest[d + 1..];
            }
        }
        out.push_str(rest);
        assert_eq!(out, "x Image(3x4 px @1) y Image(1x1 px @2)");
    }

    #[test]
    fn parity_part() {
        let _g = area::exclusive();
        pass(&parity(&book()).unwrap());
    }

    #[test]
    fn commands_part() {
        let _g = area::exclusive();
        pass(&commands(&book()).unwrap());
    }

    #[test]
    fn focus_routing_part() {
        let _g = area::exclusive();
        pass(&focus_routing(&book()).unwrap());
    }

    #[test]
    fn access_part() {
        let _g = area::exclusive();
        pass(&access(&book()).unwrap());
    }

    #[test]
    fn display_change_part() {
        let _g = area::exclusive();
        pass(&display_change(&book()).unwrap());
    }

    #[test]
    fn gestures_part() {
        let _g = area::exclusive();
        pass(&gestures(&book()).unwrap());
    }

    #[test]
    fn idle_part() {
        let _g = area::exclusive();
        pass(&idle(&book()).unwrap());
    }

    #[test]
    fn lifecycle_returns_to_baseline() {
        let _g = area::exclusive();
        // A short loop: the live counts are exact; timing budgets are for
        // release builds, so only the resource rows are asserted here.
        let v = lifecycle(
            &book(),
            &mut || Some(0),
            Options {
                warmup: 1,
                cycles: 3,
            },
        )
        .unwrap();
        let failures = v["failures"].as_array().unwrap();
        assert!(
            failures
                .iter()
                .all(|f| f.as_str().unwrap().contains(" ms > ")),
            "{v:#}"
        );
        assert!(v["offscreen_peak"].as_u64().unwrap() > 0);
        assert_eq!(area::live(), area::LiveCounts::default());
    }

    #[test]
    fn a_missing_memory_reading_fails() {
        let _g = area::exclusive();
        let v = lifecycle(
            &book(),
            &mut || None,
            Options {
                warmup: 0,
                cycles: 1,
            },
        )
        .unwrap();
        assert_eq!(v["pass"], json!(false));
        assert!(v["failures"].to_string().contains("memory reading missing"));
    }
}
