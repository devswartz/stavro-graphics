//! `--shell-smoke [dir]`: the shell's own acceptance run (M11). It drives
//! the real windows through the same handlers the OS events and the menus
//! use, measures against docs/M11-BUDGETS.md, prints the report and writes
//! it to `dir` as `m11-windows.json` (`m11-winit-<os>.json` elsewhere).
//!
//! What it cannot do from inside the process is noted in the report: real
//! keystrokes, the native menus and UI Automation are driven from outside
//! by `scripts/windows-uia.ps1`.

use super::commands::{self, Item, WindowCommand, FILE};
use super::{route_key, run_catalog, App, KeyOutcome};
#[cfg(any(windows, target_os = "linux"))]
use super::{Renderer, Target, BACKDROP};
use serde_json::{json, Value};
use stavro_application::access::{AccessAction, AccessRole};
use stavro_application::{Modifiers, PointerId, PointerKind, PointerPhase, PointerSample, View};
use stavro_graphics::recording::{self, Op};
#[cfg(any(windows, target_os = "linux"))]
use stavro_graphics::Damage;
use stavro_graphics::{Point, Rect};
use stavro_graphics_demo::area::{self, ChartArea, LiveCounts};
use stavro_graphics_demo::commands::{Command, Kind, ALTERNATE_SHORTCUTS, CATALOG};
use stavro_graphics_demo::create_steps::{adds_up, Create};
use stavro_graphics_demo::host::Session;
use stavro_graphics_demo::ink::{Tool, PALETTE};
use stavro_graphics_demo::launch::process_start;
use stavro_graphics_demo::perf_check::work_json;
#[cfg(any(windows, target_os = "linux"))]
use stavro_graphics_skia::{OffscreenPool, Pixels, RetainedFrame};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::ModifiersState;

const IDLE: Duration = Duration::from_secs(2);
const WARM_UP: usize = 5;
const MEASURED: usize = 50;
const SETTLE: Duration = Duration::from_secs(3);

// docs/M11-BUDGETS.md, Windows row (Linux has the same numbers).
const COLD_MS: f64 = 500.;
const WARM_MEDIAN_MS: f64 = 150.;
const WARM_P95_MS: f64 = 250.;
const DISPOSE_MEDIAN_MS: f64 = 20.;
const DISPOSE_P95_MS: f64 = 50.;
const GROWTH_MB: f64 = 8.;
const FRAME_MS: [f64; 3] = [25., 50., 100.];
const LATENCY_FIRST_MS: f64 = 100.;
const LATENCY_STEADY_MS: f64 = 33.;

pub(crate) struct Smoke {
    /// When the script began: the first window was up, no other was opened.
    began: Option<Instant>,
    dir: Option<PathBuf>,
    checks: Vec<Value>,
    report: serde_json::Map<String, Value>,
    idle: Option<(std::time::Instant, u64, u64)>,
    /// The open/close cycles, one step per event-loop turn.
    life: Option<Life>,
    /// Input to presented frame, microseconds, first gesture sample first.
    latency_us: Vec<u64>,
}

impl Smoke {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            began: None,
            dir,
            checks: Vec::new(),
            report: serde_json::Map::new(),
            idle: None,
            life: None,
            latency_us: Vec::new(),
        }
    }
}

fn check(app: &mut App, name: &str, pass: bool, detail: impl Into<Value>) {
    if !pass {
        eprintln!("shell smoke: FAIL {name}");
    }
    let s = app.smoke.as_mut().expect("smoke run");
    s.checks
        .push(json!({"name": name, "pass": pass, "detail": detail.into()}));
}

fn put(app: &mut App, key: &str, v: Value) {
    app.smoke
        .as_mut()
        .expect("smoke run")
        .report
        .insert(key.into(), v);
}

fn ms(us: u64) -> f64 {
    us as f64 / 1000.
}

/// Sorted percentile (nearest rank) in milliseconds.
fn pct(sorted: &[u64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let i = ((sorted.len() as f64 * p).ceil() as usize).clamp(1, sorted.len()) - 1;
    ms(sorted[i])
}

fn sorted(v: &[u64]) -> Vec<u64> {
    let mut v = v.to_vec();
    v.sort_unstable();
    v
}

fn rss_mb() -> Option<f64> {
    memory_stats::memory_stats().map(|m| m.physical_mem as f64 / 1_048_576.)
}

/// The area's draw ops, offscreen images flattened to the ops they hold.
fn ops(area: &mut ChartArea) -> Result<Vec<Op>, String> {
    let mut surface = recording::Surface::default();
    let mut off = recording::Offscreen::default();
    {
        let mut p = surface.painter();
        area.render_with(&mut p, &mut off)?;
    }
    Ok(recording::flatten(&surface.ops))
}

/// Ops equal, with a decoded image (each area decodes the bundled photos
/// itself, so its handle differs) compared by size and scale.
fn same(a: &[Op], b: &[Op]) -> bool {
    // Bundled photos get a fresh image id in every area (an image op, a mesh
    // or a layer mask), so compare ops with ids blanked; sizes and scales stay.
    fn key(op: &Op) -> String {
        let s = format!("{op:?}");
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(i) = rest.find("Image(") {
            out.push_str(&rest[..i + 6]);
            rest = &rest[i + 6..];
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 && rest[digits..].starts_with(' ') {
                out.push('#');
                rest = &rest[digits..];
            }
        }
        out.push_str(rest);
        out
    }
    let differ = a
        .iter()
        .zip(b)
        .position(|(x, y)| x != y && key(x) != key(y));
    let ok = a.len() == b.len() && differ.is_none();
    if !ok && std::env::var_os("SHELL_SMOKE_DEBUG").is_some() {
        eprintln!(
            "ops differ: {} vs {}; {:?}",
            a.len(),
            b.len(),
            differ.map(|i| (i, &a[i], &b[i]))
        );
    }
    ok
}

/// Run an area's animation out on its own clock from `t`.
fn settle_at(area: &mut ChartArea, mut t: Duration) -> Duration {
    for _ in 0..1000 {
        if !area.wants_frame() {
            break;
        }
        t += Duration::from_millis(16);
        area.frame(t);
    }
    area.take_redraw();
    t
}

/// Run window `i`'s animation out in real time, painting each frame.
fn settle(app: &mut App, i: usize) {
    let until = Instant::now() + SETTLE;
    while app.panes[i].area().wants_frame() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(16));
        let now = app.now();
        app.panes[i].area_mut().frame(now);
        let _ = app.paint(i);
    }
    app.panes[i].area_mut().take_redraw();
}

fn shortcut_mods(m: Modifiers) -> ModifiersState {
    let mut s = ModifiersState::empty();
    s.set(ModifiersState::CONTROL, m.command);
    s.set(ModifiersState::ALT, m.alt);
    s.set(ModifiersState::SHIFT, m.shift);
    s
}

fn is_named(key: &str) -> bool {
    key.chars().count() > 1
}

/// The scripted run, from `resumed` after the first window is up.
pub(crate) fn script(app: &mut App, el: &ActiveEventLoop) {
    app.smoke.as_mut().expect("smoke run").began = Some(Instant::now());
    let cold = app.open_us.first().copied().map(ms);
    put(app, "cold_create_ms", json!(cold));
    check(
        app,
        "lifecycle: create to first frame, cold",
        cold.is_some_and(|c| c <= COLD_MS),
        json!({"ms": cold, "budget_ms": COLD_MS,
               "breakdown": app.open_steps.first().map(Create::report)}),
    );
    type Step = fn(&mut App, &ActiveEventLoop) -> Result<(), String>;
    let steps: &[(&str, Step)] = &[
        ("commands", commands_vs_shortcuts),
        ("menu rows", menu_rows),
        ("focus", focus_routing),
        ("ink", ink_with_commands),
        ("display", display_change),
        ("parity", parity),
        ("access", accessibility),
        ("windows", window_shortcuts),
        #[cfg(any(windows, target_os = "linux"))]
        ("shared context and its loss", context_loss),
    ];
    for (name, step) in steps {
        if let Err(e) = step(app, el) {
            check(app, &format!("{name}: ran"), false, e);
        }
        if app.panes.is_empty() {
            break;
        }
    }
    if app.panes.is_empty() {
        return start_idle(app, el);
    }
    // The open/close cycles run one step per event-loop turn (about_to_wait),
    // so the OS processes each window's teardown as it would for a user:
    // Windows frees a destroyed window's resources only as its message queue
    // is pumped, which a loop inside one callback never does.
    app.smoke.as_mut().expect("smoke").life = Some(Life::new());
    el.set_control_flow(ControlFlow::Poll);
}

/// Come to rest, then two idle seconds.
fn start_idle(app: &mut App, el: &ActiveEventLoop) {
    if !app.panes.is_empty() {
        settle(app, 0);
        let _ = app.paint(0);
    }
    let requested: u64 = app
        .panes
        .iter()
        .map(|p| p.area().stats().frames_requested)
        .sum();
    let paints: u64 = app.panes.iter().map(|p| p.paints).sum();
    let until = Instant::now() + IDLE;
    app.smoke.as_mut().expect("smoke").idle = Some((until, requested, paints));
    el.set_control_flow(ControlFlow::WaitUntil(until));
}

pub(crate) fn about_to_wait(app: &mut App, el: &ActiveEventLoop) {
    if let Some(mut life) = app.smoke.as_mut().and_then(|s| s.life.take()) {
        match life.step(app, el) {
            Ok(false) => {
                app.smoke.as_mut().expect("smoke").life = Some(life);
                return el.set_control_flow(ControlFlow::Poll);
            }
            Ok(true) => life.report(app),
            Err(e) => check(app, "lifecycle: ran", false, e),
        }
        return start_idle(app, el);
    }
    let Some((until, requested, paints)) = app.smoke.as_ref().and_then(|s| s.idle) else {
        return el.exit();
    };
    if Instant::now() < until {
        return el.set_control_flow(ControlFlow::WaitUntil(until));
    }
    let now_requested: u64 = app
        .panes
        .iter()
        .map(|p| p.area().stats().frames_requested)
        .sum();
    let now_paints: u64 = app.panes.iter().map(|p| p.paints).sum();
    let idle = now_requested - requested;
    check(
        app,
        "idle: frames requested in 2 s at rest",
        idle == 0,
        json!({"frames_requested": idle, "os_repaints": now_paints - paints, "budget": 0}),
    );
    finish(app);
    el.exit();
}

fn finish(app: &mut App) {
    // Frame time over every paint of the run.
    let frames = sorted(&app.paint_us);
    let f = [pct(&frames, 0.5), pct(&frames, 0.95), pct(&frames, 0.99)];
    check(
        app,
        "frame time median / p95 / p99",
        !frames.is_empty() && f.iter().zip(FRAME_MS).all(|(v, b)| *v <= b),
        json!({"frames": frames.len(), "ms": f, "max_ms": frames.last().copied().map(ms), "budget_ms": FRAME_MS}),
    );
    let lat = app.smoke.as_ref().expect("smoke").latency_us.clone();
    let first = lat.first().copied().map(ms);
    let steady = pct(&sorted(lat.get(1..).unwrap_or_default()), 0.5);
    check(
        app,
        "input latency first / steady",
        first.is_some_and(|f| f <= LATENCY_FIRST_MS) && steady <= LATENCY_STEADY_MS,
        json!({"samples": lat.len(), "first_ms": first, "steady_median_ms": steady,
               "budget_ms": [LATENCY_FIRST_MS, LATENCY_STEADY_MS]}),
    );
    put(app, "memory_mb", json!(rss_mb()));
    let work = [app.work.0.work(), app.work.1.work()].map(|w| work_json(&w));
    put(app, "work", json!({"frames": work[0], "caches": work[1]}));
    launch(app);
    let s = app.smoke.take().expect("smoke");
    let pass = s.checks.iter().all(|c| c["pass"] == true);
    let mut report = s.report;
    report.insert("pass".into(), json!(pass));
    report.insert("checks".into(), Value::Array(s.checks));
    // The renderer of the first window (every later one uses the same
    // unless the GPU failed to start for it, which the reason records).
    let active = app.panes.first().map_or("none", |p| p.target.name());
    let present = if active == "gpu" {
        "winit + glutin (Skia Ganesh GL)"
    } else {
        "winit + softbuffer (Skia CPU raster)"
    };
    report.insert(
        "host".into(),
        json!(if cfg!(windows) {
            format!("{present} + AccessKit (UI Automation)")
        } else {
            present.to_owned()
        }),
    );
    report.insert("renderer".into(), json!(active));
    report.insert(
        "renderer_requested".into(),
        json!(format!("{:?}", app.renderer).to_lowercase()),
    );
    report.insert("renderer_why".into(), json!(app.renderer_why));
    report.insert("gpu".into(), app.gpu_info.clone().unwrap_or(Value::Null));
    report.insert("os".into(), json!(std::env::consts::OS));
    report.insert(
        "native_menu".into(),
        json!(cfg!(all(windows, feature = "native-menu"))),
    );
    report.insert(
        "not_covered_here".into(),
        json!([
            "real keystrokes and the UI Automation tree (scripts/windows-uia.ps1)",
            "a physical pen and a real monitor DPI change (hands-on)"
        ]),
    );
    let text = serde_json::to_string_pretty(&Value::Object(report)).unwrap_or_default();
    println!("{text}");
    if let Some(dir) = s.dir {
        let name = if cfg!(windows) {
            "m11-windows.json".to_owned()
        } else {
            format!("m11-winit-{}.json", std::env::consts::OS)
        };
        if let Err(e) = stavro_graphics_demo::export::write_file(
            &dir.join(name),
            format!("{text}\n").as_bytes(),
        ) {
            app.fail(e);
        }
    }
    if !pass {
        eprintln!("stavro-graphics-demo: shell smoke: a budget or check failed");
        app.exit_code = 1;
    }
}

fn fresh(app: &App, size: (f64, f64), scale: f64) -> Result<ChartArea, String> {
    ChartArea::new(size, scale, app.book.clone()).map_err(|e| format!("area: {e}"))
}

/// Every catalog shortcut (and alternate) against its command, through the
/// shell's key path and its menu path, on fresh areas.
fn commands_vs_shortcuts(app: &mut App, _: &ActiveEventLoop) -> Result<(), String> {
    let size = app.panes[0].area().size();
    let t = Duration::from_secs(1);
    let mut rows = Vec::new();
    let mut all = true;
    let pairs = CATALOG
        .iter()
        .filter_map(|c| c.shortcut.map(|s| (s, c)))
        .chain(
            ALTERNATE_SHORTCUTS
                .iter()
                .filter_map(|(s, id)| CATALOG.iter().find(|c| c.id == *id).map(|c| (*s, c))),
        );
    for (shortcut, info) in pairs {
        let mut by_menu = fresh(app, size, 1.)?;
        let mut by_key = fresh(app, size, 1.)?;
        // Give undo something to undo: one command first on both.
        for a in [&mut by_menu, &mut by_key] {
            a.focus(true, t);
            a.command(Command::Tool(Tool::Pen), t);
        }
        run_catalog(&mut by_menu, info, t);
        let named = is_named(shortcut.key);
        let outcome = route_key(
            &mut by_key,
            true,
            shortcut.key,
            named,
            false,
            shortcut.modifiers,
            t,
        );
        let ta = settle_at(&mut by_menu, t);
        settle_at(&mut by_key, t);
        let _ = ta;
        let same_state = by_menu.controls() == by_key.controls();
        let same_ops = same(&ops(&mut by_menu)?, &ops(&mut by_key)?);
        let reached = matches!(outcome, KeyOutcome::Area(_));
        let ok = same_state && same_ops && reached;
        all &= ok;
        if !ok {
            rows.push(
                json!({"id": info.id, "key": shortcut.key, "same_state": same_state,
                             "same_ops": same_ops, "reached_area": reached}),
            );
        }
    }
    check(
        app,
        "commands: every shortcut equals its menu command (state and ops)",
        all,
        json!({"failures": rows}),
    );
    Ok(())
}

/// Every menu row through the shell's menu handler on window 0: it runs,
/// and a radio row is checked afterwards.
fn menu_rows(app: &mut App, el: &ActiveEventLoop) -> Result<(), String> {
    let mut bad = Vec::new();
    let mut ran = 0;
    for item in commands::all_items() {
        let Item::Catalog(c) = item else { continue };
        let (enabled, _) = item.state(app.panes[0].area());
        if !enabled {
            continue;
        }
        app.run_item(el, 0, item);
        ran += 1;
        settle(app, 0);
        let (_, checked) = item.state(app.panes[0].area());
        if c.kind == Kind::Radio && !checked {
            bad.push(c.id);
        }
    }
    // Back to the chart at rest, select tool, actual size.
    for id in [
        "navigate.chart",
        "view.zoom-actual",
        "pen.select",
        "edit.clear",
    ] {
        if let Some(item) = commands::find(id) {
            if item.state(app.panes[0].area()).0 {
                app.run_item(el, 0, item);
            }
        }
    }
    // Check rows (eased, smoothing, print preview) end where they began.
    for c in CATALOG.iter().filter(|c| c.kind == Kind::Check) {
        if app.panes[0].area().command_state(c.command).checked {
            app.run_item(el, 0, Item::Catalog(c));
        }
    }
    settle(app, 0);
    check(
        app,
        "menus: every enabled row runs through the menu handler; radio rows checked after",
        bad.is_empty() && ran > 0,
        json!({"ran": ran, "rows": commands::all_items().count(), "radio_not_checked": bad}),
    );
    Ok(())
}

fn press(app: &mut App, el: &ActiveEventLoop, i: usize, key: &str, m: Modifiers) {
    app.panes[i].mods = shortcut_mods(m);
    app.key(el, i, key, is_named(key), false);
    // Ctrl+W may have closed the window.
    if let Some(p) = app.panes.get_mut(i) {
        p.mods = ModifiersState::empty();
    }
}

/// Keys reach the area only while its window has focus; focus loss cancels
/// an open stroke.
fn focus_routing(app: &mut App, el: &ActiveEventLoop) -> Result<(), String> {
    app.focus(0, false);
    let now = app.now();
    app.panes[0]
        .area_mut()
        .command(Command::Tool(Tool::Select), now);
    press(app, el, 0, "p", Modifiers::NONE);
    let unfocused_tool = app.panes[0].area().controls().tool;
    let unfocused_has = app.panes[0].area().controls().has_focus;
    let windows = app.panes.len();
    press(
        app,
        el,
        0,
        "n",
        Modifiers {
            command: true,
            ..Modifiers::NONE
        },
    );
    let no_window = app.panes.len() == windows;
    app.focus(0, true);
    press(app, el, 0, "p", Modifiers::NONE);
    let focused_tool = app.panes[0].area().controls().tool;
    let has = app.panes[0].area().controls().has_focus;
    // A stroke open when focus goes is cancelled: no stroke is left.
    let strokes = app.panes[0].area().chart().ink().strokes().len();
    pen(app, 0, PointerPhase::Down, Point(200., 200.));
    pen(app, 0, PointerPhase::Move, Point(240., 210.));
    app.focus(0, false);
    let after_blur = app.panes[0].area().chart().ink().strokes().len();
    pen(app, 0, PointerPhase::Up, Point(240., 210.));
    app.focus(0, true);
    let ok = unfocused_tool == Tool::Select
        && !unfocused_has
        && no_window
        && focused_tool == Tool::Pen
        && has
        && after_blur == strokes;
    check(
        app,
        "focus: keys only while focused; blur cancels the open stroke",
        ok,
        json!({"unfocused_p_tool": format!("{unfocused_tool:?}"), "unfocused_ctrl_n_opened": !no_window,
               "focused_p_tool": format!("{focused_tool:?}"), "has_focus": has,
               "strokes_before": strokes, "strokes_after_blur": after_blur}),
    );
    Ok(())
}

/// A pen sample through the window's pointer path; paints and records the
/// input-to-present latency.
fn pen(app: &mut App, i: usize, phase: PointerPhase, at: Point) {
    let began = Instant::now();
    let mut s = PointerSample::new(PointerId(7), PointerKind::Pen, phase, at);
    s.pressure = Some(0.5);
    app.pointer(i, s);
    app.panes[i].area_mut().take_redraw();
    let _ = app.paint(i);
    let us = began.elapsed().as_micros() as u64;
    app.smoke.as_mut().expect("smoke").latency_us.push(us);
}

/// Strokes with the tool and colour switched by menu commands between them
/// (and once mid-stroke).
fn ink_with_commands(app: &mut App, el: &ActiveEventLoop) -> Result<(), String> {
    let find = |id| commands::find(id).ok_or(format!("no row {id}"));
    app.run_item(el, 0, find("edit.clear")?);
    let before = app.panes[0].area().chart().ink().strokes().len();
    app.run_item(el, 0, find("pen.pen")?);
    app.run_item(el, 0, find("pen.color-red")?);
    let y = 160.;
    pen(app, 0, PointerPhase::Down, Point(60., y));
    for k in 1..=20 {
        pen(
            app,
            0,
            PointerPhase::Move,
            Point(60. + 12. * f64::from(k), y + f64::from(k % 5)),
        );
        if k == 10 {
            app.run_item(el, 0, find("pen.color-blue")?);
        }
    }
    pen(app, 0, PointerPhase::Up, Point(300., y));
    let first = app.panes[0]
        .area()
        .chart()
        .ink()
        .strokes()
        .last()
        .map(|s| s.color);
    pen(app, 0, PointerPhase::Down, Point(60., y + 40.));
    for k in 1..=20 {
        pen(
            app,
            0,
            PointerPhase::Move,
            Point(60. + 12. * f64::from(k), y + 40.),
        );
    }
    pen(app, 0, PointerPhase::Up, Point(300., y + 40.));
    let second = app.panes[0]
        .area()
        .chart()
        .ink()
        .strokes()
        .last()
        .map(|s| s.color);
    app.run_item(el, 0, find("pen.highlighter")?);
    let tool = app.panes[0].area().controls().tool;
    let n = app.panes[0].area().chart().ink().strokes().len() - before;
    app.run_item(el, 0, find("edit.undo")?);
    let undone = app.panes[0].area().chart().ink().strokes().len() - before;
    app.run_item(el, 0, find("edit.clear")?);
    app.run_item(el, 0, find("pen.select")?);
    let ok = n == 2
        && first == Some(PALETTE[0])
        && second == Some(PALETTE[1])
        && tool == Tool::Highlighter
        && undone == 1;
    check(
        app,
        "ink: strokes while switching tool and colour through menu commands",
        ok,
        json!({"strokes": n, "first_color": first, "second_color": second,
               "tool_after_menu": format!("{tool:?}"), "after_undo": undone}),
    );
    Ok(())
}

/// A scale change and a resize, and back, give the ops of a fresh area;
/// the window's own handler follows a resize.
fn display_change(app: &mut App, _: &ActiveEventLoop) -> Result<(), String> {
    let size = app.panes[0].area().size();
    let scale = app.panes[0].scale();
    let t = Duration::from_secs(1);
    let mut a = fresh(app, size, scale)?;
    let base = ops(&mut a)?;
    let mut rows = Vec::new();
    for s in [1.25, 2.] {
        a.set_scale(s);
        a.render_rgba()?;
        let mut f = fresh(app, size, s)?;
        rows.push(json!({"scale": s, "same_as_fresh": same(&ops(&mut a)?, &ops(&mut f)?)}));
    }
    a.set_scale(scale);
    let back = same(&ops(&mut a)?, &base);
    let narrow = ((size.0 * 0.6).max(area::MIN_PAGE_WIDTH), size.1);
    a.resize(narrow.0, narrow.1).map_err(|e| e.to_string())?;
    settle_at(&mut a, t);
    let mut f = fresh(app, narrow, scale)?;
    let narrow_same = same(&ops(&mut a)?, &ops(&mut f)?);
    let root_w = |a: &ChartArea| a.access_tree().root().map(|r| r.bounds.2);
    let rewrap = root_w(&a) != Some(size.0) || size.0 == narrow.0;
    a.resize(size.0, size.1).map_err(|e| e.to_string())?;
    settle_at(&mut a, t);
    let wide_back = same(&ops(&mut a)?, &base);
    drop(a);
    // The real window: request a new size and let the handler follow.
    let ok = rows.iter().all(|r| r["same_as_fresh"] == true)
        && back
        && narrow_same
        && wide_back
        && rewrap;
    check(
        app,
        "display change: scale and resize and back equal a fresh area",
        ok,
        json!({"scales": rows, "scale_back": back, "resize_same_as_fresh": narrow_same,
               "resize_back": wide_back, "access_root_follows_width": rewrap}),
    );
    // Through the window's resize handler: a smaller window re-wraps the
    // pane's area to it.
    let pane = &app.panes[0];
    let _ = pane
        .window
        .request_inner_size(winit::dpi::LogicalSize::new(640., 520.));
    app.sync_geometry(0);
    let want = app.panes[0].area_size();
    let got = app.panes[0].area().size();
    check(
        app,
        "resize: the window handler gives the area the client size below the strip",
        (want.0 - got.0).abs() < 1e-6 && (want.1 - got.1).abs() < 1e-6,
        json!({"client_minus_strip": [want.0, want.1], "area": [got.0, got.1]}),
    );
    Ok(())
}

/// The area's ops equal the M0 chart path's at 100 % and 125 % zoom and
/// scales 1, 1.25 and 2.
fn parity(app: &mut App, _: &ActiveEventLoop) -> Result<(), String> {
    let size = (1000., 700. - stavro_graphics_demo::toolbar::HEIGHT);
    let mut rows = Vec::new();
    let mut all = true;
    for scale in [1., 1.25, 2.] {
        for zoom in [false, true] {
            let t = Duration::from_secs(1);
            let mut a = fresh(app, size, scale)?;
            let config = stavro_graphics_demo::chart::ChartConfig::bundled(
                area::page_width(size.0),
                area::LYRIC_SIZE,
            );
            let mut m0 = Session::new(&config, &app.book).map_err(|e| format!("chart: {e}"))?;
            m0.set_text_measure(std::rc::Rc::new(app.book.clone()));
            m0.set_view(Rect(0., 0., size.0, size.1));
            if zoom {
                a.command(Command::Zoom125, t);
                m0.input(stavro_application::Event::Key("z"), t);
            }
            settle_at(&mut a, t);
            let mut tm = t;
            for _ in 0..1000 {
                if !m0.wants_frame() {
                    break;
                }
                tm += Duration::from_millis(16);
                m0.frame(tm);
            }
            let ours = ops(&mut a)?;
            let mut surface = recording::Surface::default();
            let mut off = recording::Offscreen::default();
            m0.refresh_caches(&mut off, scale)
                .map_err(|e| format!("{e}"))?;
            {
                let mut p = surface.painter();
                m0.chart().render(&mut p);
            }
            let theirs = recording::flatten(&surface.ops);
            let same = same(&ours, &theirs);
            all &= same;
            rows.push(
                json!({"scale": scale, "zoom_percent": if zoom {125} else {100},
                             "ops": ours.len(), "identical": same}),
            );
        }
    }
    check(
        app,
        "embedding parity: area ops equal the M0 chart path",
        all,
        json!(rows),
    );
    Ok(())
}

/// The window's AccessKit tree: roles, a word clicked through the action
/// path, bounds that follow zoom.
fn accessibility(app: &mut App, el: &ActiveEventLoop) -> Result<(), String> {
    let tree = app.panes[0].area().access_tree();
    let valid = tree.validate().is_ok();
    let roles = |r: fn(&AccessRole) -> bool| tree.nodes.iter().filter(|n| r(&n.role)).count();
    let documents = roles(|r| *r == AccessRole::Document);
    let headings = roles(|r| matches!(r, AccessRole::Heading { .. }));
    let words: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.role == AccessRole::Button && n.actions.contains(AccessAction::Click))
        .map(|n| (n.id, n.label.clone(), n.bounds))
        .collect();
    let update = app.access_update(0);
    let ak_nodes = update.nodes.len();
    let ak_has_window = update
        .nodes
        .iter()
        .any(|(id, _)| *id == super::access::WINDOW);
    let mut clicked = json!(null);
    let mut selected = false;
    let mut grows = false;
    if let Some((id, label, before)) = words.first().cloned() {
        let node = super::access::area_node(id);
        app.access_action(el, 0, node, accesskit::Action::Click, None);
        selected = app.panes[0]
            .area()
            .access_tree()
            .get(id)
            .is_some_and(|n| n.selected);
        let now = app.now();
        app.panes[0].area_mut().command(Command::ZoomIn, now);
        settle(app, 0);
        let after = app.panes[0].area().access_tree().get(id).map(|n| n.bounds);
        grows = after.is_some_and(|a| a.2 > before.2 * 1.01);
        let now = app.now();
        app.panes[0].area_mut().command(Command::ZoomActual, now);
        app.panes[0].area_mut().key("Escape", Modifiers::NONE, now);
        settle(app, 0);
        clicked = json!({"word": label, "selected_after_click": selected,
                         "width_before": before.2, "width_after_zoom_in": after.map(|a| a.2)});
    }
    let ok = valid
        && documents >= 1
        && headings >= 1
        && !words.is_empty()
        && selected
        && grows
        && ak_has_window;
    check(
        app,
        "accessibility: roles, Click on a word selects it, bounds follow zoom",
        ok,
        json!({"valid": valid, "documents": documents, "headings": headings, "word_buttons": words.len(),
               "accesskit_nodes": ak_nodes, "word": clicked}),
    );
    Ok(())
}

/// Ctrl+N opens a window and Ctrl+W in it closes it, through the key path.
fn window_shortcuts(app: &mut App, el: &ActiveEventLoop) -> Result<(), String> {
    let n = app.panes.len();
    let ctrl = Modifiers {
        command: true,
        ..Modifiers::NONE
    };
    let new_key = FILE
        .iter()
        .find(|w| w.command == WindowCommand::NewWindow)
        .and_then(|w| w.key)
        .unwrap_or("n");
    let close_key = FILE
        .iter()
        .find(|w| w.command == WindowCommand::CloseWindow)
        .and_then(|w| w.key)
        .unwrap_or("w");
    press(app, el, 0, new_key, ctrl);
    let opened = app.panes.len() == n + 1;
    let mut closed = false;
    if opened {
        let i = app.panes.len() - 1;
        app.focus(i, true);
        press(app, el, i, close_key, ctrl);
        closed = app.panes.len() == n;
    }
    check(
        app,
        "windows: Ctrl+N opens a window, Ctrl+W closes it",
        opened && closed,
        json!({"opened": opened, "closed": closed}),
    );
    Ok(())
}

/// What window `i` shows, in pixels: on the GPU a frame drawn like a
/// presented one and read back (this is the only readback of the run), on
/// the CPU the strip and the area's frame, the bytes that were presented.
#[cfg(any(windows, target_os = "linux"))]
fn capture(app: &mut App, i: usize) -> Result<Pixels, String> {
    let (book, toolbar) = (&app.book, &app.toolbar);
    let pane = &mut app.panes[i];
    let (scale, top, strip) = (pane.scale(), pane.top(), pane.strip);
    let size = pane.window.inner_size();
    let area = pane.area.as_mut().expect("live pane");
    let look = &mut pane.look;
    match &mut pane.target {
        Target::Gpu(gl) => {
            let size = (size.width, size.height);
            let surface = gl.surface();
            surface.set_meter(None);
            surface.set_offscreen_meter(None);
            // What the window kept of its last frame must be a whole one.
            let mut frame = |damage| {
                super::draw_gpu(
                    gl,
                    book,
                    toolbar,
                    area,
                    strip,
                    top,
                    size,
                    scale,
                    look,
                    Some(damage),
                )?;
                let pixels = gl.surface().pixels();
                pixels.ok_or_else(|| String::from("cannot read the frame back"))
            };
            let (part, whole) = (frame(Damage::NONE)?, frame(Damage::All)?);
            match part.data == whole.data {
                true => Ok(whole),
                false => Err("a frame drawn in part differs from a whole one".into()),
            }
        }
        Target::Cpu(cpu) => {
            let mut data = cpu.strip.data().to_vec();
            let frame = area.render_rgba()?;
            data.extend_from_slice(frame.data);
            let height = (data.len() / 4) as u32 / frame.width;
            Ok(Pixels {
                width: frame.width,
                height,
                data,
            })
        }
        Target::Lost => Err("the GL context was lost".into()),
    }
}

/// The area's CPU frame of pane `i`, drawn with a raster surface and a cache
/// pool used for nothing else, so nothing of it can reach a later frame.
#[cfg(any(windows, target_os = "linux"))]
fn cpu_reference(app: &mut App, i: usize) -> Result<Vec<u8>, String> {
    let pane = &mut app.panes[i];
    let scale = pane.scale();
    let area = pane.area.as_mut().expect("live pane");
    area.chart_mut().drop_caches();
    let mut pool = OffscreenPool::new();
    area.refresh_caches(&mut pool.raster(&app.book))?;
    let mut frame = RetainedFrame::default();
    frame
        .paint(
            area.pixel_size(),
            scale,
            BACKDROP,
            &app.book,
            Damage::All,
            |p| area.render(p),
        )
        .map_err(|e| e.to_string())?;
    area.chart_mut().drop_caches();
    Ok(frame.data().to_vec())
}

/// Three windows with different content on one GL context; the context is
/// lost and all three come back on a new one; it is lost again with no GPU
/// to return to and all three come back on the CPU. Their pixels are
/// compared each time. The loss is a simulated one ([GlShare::lose]): Skia's
/// context is abandoned and the GL context destroyed, which is what a host
/// does when its driver reports a real loss.
///
/// [GlShare::lose]: stavro_graphics_skia::GlShare::lose
#[cfg(any(windows, target_os = "linux"))]
fn context_loss(app: &mut App, el: &ActiveEventLoop) -> Result<(), String> {
    if app.panes[0].target.name() != "gpu" {
        put(
            app,
            "context_loss",
            json!("not run: the CPU renderer is active"),
        );
        return Ok(());
    }
    // These frames include readbacks and rebuilds: not frame-time samples.
    let samples = (app.paint_us.len(), app.open_us.len());
    let whole = app.work.0.work().copied_pixels;
    app.partial_gpu = true;
    let result = context_loss_steps(app, el);
    app.partial_gpu = false;
    let part = app.work.0.work().copied_pixels;
    check(
        app,
        "GPU frames: whole ones by default, with no kept copy",
        whole == 0 && part > 0,
        json!({"copied_pixels_by_default": whole, "copied_pixels_in_part": part}),
    );
    app.paint_us.truncate(samples.0);
    app.open_us.truncate(samples.1);
    app.open_steps.truncate(samples.1);
    result
}

#[cfg(any(windows, target_os = "linux"))]
fn context_loss_steps(app: &mut App, el: &ActiveEventLoop) -> Result<(), String> {
    use stavro_graphics_demo::commands::Card;
    use stavro_graphics_demo::window::{compare_frames, EDGE_OFF_MAX_BOARD};
    let before = app.share.contexts_made();
    // The steps before left changes that no frame has shown yet.
    app.paint(0)?;
    let alone = capture(app, 0)?;
    // The second window zooms and gets ink, the third opens the document.
    let zoomed = app.open_window(el)?;
    let warm = app.share.create_steps();
    app.focus(zoomed, true);
    let now = app.now();
    app.panes[zoomed].area_mut().command(Command::ZoomIn, now);
    settle(app, zoomed);
    press(app, el, zoomed, "p", Modifiers::NONE);
    for (phase, x) in [
        (PointerPhase::Down, 200.),
        (PointerPhase::Move, 320.),
        (PointerPhase::Up, 320.),
    ] {
        pen(app, zoomed, phase, Point(x, 200.));
    }
    settle(app, zoomed);
    let document = app.open_window(el)?;
    app.focus(document, true);
    let now = app.now();
    app.panes[document]
        .area_mut()
        .command(Command::Show(Card::Document), now);
    settle(app, document);
    let panes = [0, zoomed, document];
    for i in panes {
        app.paint(i)?;
    }
    let shown = panes
        .iter()
        .map(|&i| capture(app, i))
        .collect::<Result<Vec<_>, _>>()?;
    let states: Vec<_> = panes
        .iter()
        .map(|&i| app.panes[i].area().controls())
        .collect();
    let distinct = shown[0].data != shown[1].data
        && shown[1].data != shown[2].data
        && shown[0].data != shown[2].data;
    let undisturbed = shown[0].data == alone.data;
    let (made, windows) = (app.share.contexts_made(), app.share.windows());
    check(
        app,
        "shared context: three windows draw with one GL context",
        made == before && windows == panes.len() && distinct && undisturbed,
        json!({"contexts_made": made, "windows": windows, "windows_differ": distinct,
               "first_window_undisturbed": undisturbed}),
    );

    // Lost, and there is a GPU to return to. One window finds out as it
    // paints; the others must come back with it.
    app.share.lose();
    let refused = app.paint(zoomed).is_err();
    app.paint_or_recover(el, zoomed)?;
    let mut same = Vec::new();
    for (k, &i) in panes.iter().enumerate() {
        let gpu = app.panes[i].target.name() == "gpu";
        same.push(gpu && capture(app, i)?.data == shown[k].data);
    }
    let kept = panes
        .iter()
        .zip(&states)
        .all(|(&i, s)| app.panes[i].area().controls() == *s);
    let remade = app.share.contexts_made() - made;
    check(
        app,
        "context loss: every window returns on a new GL context with the same pixels",
        refused && remade == 1 && same.iter().all(|s| *s) && kept,
        json!({"paint_reported_the_loss": refused, "new_contexts": remade,
               "windows_pixel_identical": same, "state_kept": kept}),
    );

    // Lost, and the GPU does not come back. What the CPU must show is drawn
    // first, by a raster of its own, from the same state.
    let want = panes
        .iter()
        .map(|&i| cpu_reference(app, i))
        .collect::<Result<Vec<_>, _>>()?;
    app.share.lose();
    app.renderer_why = Some("GPU lost: refused by the smoke run".into());
    app.paint_or_recover(el, 0)?;
    let mut diffs = Vec::new();
    let mut pass = true;
    for (k, &i) in panes.iter().enumerate() {
        let name = app.panes[i].target.name();
        let frame = capture(app, i)?;
        // The area's part of the window, below the shell's own strip.
        let exact = frame.data.ends_with(&want[k]);
        let d = compare_frames(&frame, &shown[k], EDGE_OFF_MAX_BOARD);
        // The document is not held to the renderer parity tolerance, which
        // was never set for it (one flat pixel level more on llvmpipe); the
        // exact comparison covers it.
        pass &= name == "cpu" && exact && (i == document || d.pass);
        let d: Value = serde_json::from_str(&d.json()).map_err(|e| e.to_string())?;
        diffs.push(json!({"renderer": name, "same_as_cpu_reference": exact, "against_gpu": d}));
    }
    let kept = panes
        .iter()
        .zip(&states)
        .all(|(&i, s)| app.panes[i].area().controls() == *s);
    check(
        app,
        "context loss without a GPU: every window returns on the CPU",
        pass && kept,
        json!({"windows": diffs, "state_kept": kept}),
    );

    // Leave one fresh GPU window for the rest of the run. Before it, a window
    // no context can be made for: it must leave no step times behind.
    while !app.panes.is_empty() {
        app.close_window(0);
    }
    app.share.refuse(Some("refused by the smoke run".into()));
    let hidden = winit::window::Window::default_attributes().with_visible(false);
    let failed = app.share.window(el, hidden, false).is_err();
    let after_failure = app.share.create_steps();
    app.share.refuse(None);
    app.renderer_why = None;
    let began = Instant::now();
    app.open_window(el)?;
    let call = began.elapsed();
    let first = app.share.create_steps();
    let sum: Duration = first.iter().map(|s| s.1).sum();
    let names = |v: &[(&'static str, Duration)]| v.iter().map(|s| s.0).collect::<Vec<_>>();
    check(
        app,
        "GL window steps: of the last completed window only, within its call",
        failed
            && after_failure.is_empty()
            && names(&first) == FIRST_GL_STEPS
            && names(&warm) == FIRST_GL_STEPS[FIRST_GL_STEPS.len() - 3..]
            && sum <= call,
        json!({"first_window": names(&first), "later_window": names(&warm),
               "after_a_failed_window": names(&after_failure)}),
    );
    app.focus(0, true);
    Ok(())
}

/// The steps of a window that makes the context, in the order they run.
#[cfg(windows)]
const FIRST_GL_STEPS: &[&str] = &[
    "hidden_window",
    "gl_display",
    "pixel_format",
    "gl_context",
    "gl_hidden_surface_and_make_current",
    "skia_gl_interface",
    "reset_check_lookup",
    "skia_context",
    "window",
    "gl_window_surface_and_make_current",
    "skia_window_surface",
];
#[cfg(target_os = "linux")]
const FIRST_GL_STEPS: &[&str] = &[
    "gl_display_and_hidden_window",
    "gl_context",
    "gl_hidden_surface_and_make_current",
    "skia_gl_interface",
    "reset_check_lookup",
    "skia_context",
    "window",
    "gl_window_surface_and_make_current",
    "skia_window_surface",
];

/// Whether the steps of the run's very first window tell where its GL time
/// went: all of [FIRST_GL_STEPS], in one piece, on the GPU, and none on the
/// CPU. With `auto` the GPU may have refused.
#[cfg(any(windows, target_os = "linux"))]
fn first_window_explained(steps: &[&str], renderer: Renderer) -> bool {
    let whole = steps
        .windows(FIRST_GL_STEPS.len())
        .any(|w| w == FIRST_GL_STEPS);
    let none = !steps
        .iter()
        .any(|s| s.starts_with("gl_") || s.starts_with("skia_"));
    match renderer {
        Renderer::Gpu => whole,
        Renderer::Cpu => none,
        Renderer::Auto => whole || none,
    }
}

/// Process start to first frame (report only). Checked: that the steps of
/// the first window, the one a slow launch is about, are all there.
fn launch(app: &mut App) {
    #[cfg(any(windows, target_os = "linux"))]
    {
        let report = app.open_steps.first().map(Create::report);
        let steps = report.as_ref().and_then(|r| r["steps"].as_array());
        let names: Vec<&str> = steps
            .into_iter()
            .flatten()
            .filter_map(|s| s["step"].as_str())
            .collect();
        let pass = first_window_explained(&names, app.renderer);
        check(
            app,
            "launch: the first window's GL steps are all there, in order",
            pass,
            json!({"steps": names}),
        );
    }
    let Some((began, us)) = app.first_open.zip(app.open_us.first().copied()) else {
        return;
    };
    let create = Duration::from_micros(us);
    let script = app.smoke.as_ref().and_then(|s| s.began);
    check(
        app,
        "launch: times the first window, not a later one",
        script.is_some_and(|s| began + create <= s),
        json!({"first_frame_before_script_ms": script.map(|s| ms(s.saturating_duration_since(began + create).as_micros() as u64))}),
    );
    let report = app.launch.report(process_start(), began, create);
    put(app, "launch", report);
}

/// 5 warm-up and 50 measured create/use/dispose cycles of a second window.
/// Event-loop turns given to the OS after the last close before the final
/// memory reading, so pending teardown messages are handled.
const DRAIN_TURNS: usize = 20;

/// The open/close cycles: open a window in one turn, click, key and paint
/// it, close it in the next.
pub(crate) struct Life {
    baseline: LiveCounts,
    cycle: usize,
    open_pane: Option<(usize, Option<u64>)>,
    drain: usize,
    warm_rss: Option<f64>,
    open: Vec<u64>,
    /// Of the measured creates (report only).
    steps: Vec<Create>,
    dispose: Vec<u64>,
    leaks: Vec<Value>,
}

impl Life {
    fn new() -> Self {
        Self {
            baseline: area::live(),
            cycle: 0,
            open_pane: None,
            drain: 0,
            warm_rss: None,
            open: Vec::new(),
            steps: Vec::new(),
            dispose: Vec::new(),
            leaks: Vec::new(),
        }
    }

    /// One turn's work; `true` when every cycle is done and drained.
    fn step(&mut self, app: &mut App, el: &ActiveEventLoop) -> Result<bool, String> {
        if let Some((i, created)) = self.open_pane.take() {
            let began = Instant::now();
            let report = app.close_window(i);
            let took = began.elapsed().as_micros() as u64;
            let live: LiveCounts = area::live();
            if live != self.baseline || report.is_none_or(|r| r.offscreen_left != 0) {
                self.leaks
                    .push(json!({"cycle": self.cycle, "live": format!("{live:?}")}));
            }
            if self.cycle >= WARM_UP {
                self.open.extend(created);
                self.steps.extend(app.open_steps.last().cloned());
                self.dispose.push(took);
            }
            self.cycle += 1;
            return Ok(false);
        }
        if self.cycle == WARM_UP + MEASURED {
            self.drain += 1;
            return Ok(self.drain > DRAIN_TURNS);
        }
        if self.cycle == WARM_UP {
            self.warm_rss = rss_mb();
        }
        let before = app.open_us.len();
        let i = app.open_window(el)?;
        let created = app.open_us.get(before).copied();
        // One click and one key, then the reply rendered.
        app.focus(i, true);
        let at = Point(120., 120.);
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            app.pointer(
                i,
                PointerSample::new(PointerId(0), PointerKind::Mouse, phase, at),
            );
        }
        press(app, el, i, "p", Modifiers::NONE);
        app.panes[i].area_mut().take_redraw();
        app.paint(i)?;
        self.open_pane = Some((i, created));
        Ok(false)
    }

    fn report(self, app: &mut App) {
        let end_rss = rss_mb();
        let (o, d) = (sorted(&self.open), sorted(&self.dispose));
        let warm = [pct(&o, 0.5), pct(&o, 0.95)];
        let of = |t: f64| {
            let cycle = self.steps.iter().find(|c| ms(c.total_us) == t);
            cycle.map(Create::report)
        };
        check(
            app,
            "lifecycle: create to first frame, warm median / p95",
            o.len() == MEASURED && warm[0] <= WARM_MEDIAN_MS && warm[1] <= WARM_P95_MS,
            json!({"cycles": o.len(), "ms": warm, "max_ms": o.last().copied().map(ms), "budget_ms": [WARM_MEDIAN_MS, WARM_P95_MS],
                   // Each of the three is one cycle of the run (nearest rank).
                   "breakdown": {"median_cycle": of(warm[0]), "p95_cycle": of(warm[1]),
                                 "slowest_cycle": of(pct(&o, 1.))}}),
        );
        let first = app.open_us.first().copied().zip(app.open_steps.first());
        let creates = first
            .into_iter()
            .chain(self.open.iter().copied().zip(&self.steps));
        let kept: Vec<(u64, Value)> = creates.map(|(us, c)| (us, c.report())).collect();
        let wrong = kept.iter().filter(|(us, r)| !adds_up(r, *us)).count();
        // The check itself: the same reports with a millisecond too much in
        // "other" must all be refused.
        let caught = kept.iter().all(|(us, r)| {
            let mut r = r.clone();
            r["other_ms"] = json!(r["other_ms"].as_f64().unwrap_or(0.) + 1.);
            !adds_up(&r, *us)
        });
        check(
            app,
            "lifecycle: create steps and other add up to the judged times",
            kept.len() == 1 + MEASURED && wrong == 0 && caught,
            json!({"creates": kept.len(), "wrong": wrong, "tampered_reports_refused": caught}),
        );
        let disp = [pct(&d, 0.5), pct(&d, 0.95)];
        check(
            app,
            "lifecycle: dispose median / p95",
            d.len() == MEASURED && disp[0] <= DISPOSE_MEDIAN_MS && disp[1] <= DISPOSE_P95_MS,
            json!({"ms": disp, "max_ms": d.last().copied().map(ms), "budget_ms": [DISPOSE_MEDIAN_MS, DISPOSE_P95_MS]}),
        );
        check(
            app,
            "lifecycle: live resources back to baseline after every dispose",
            self.leaks.is_empty(),
            json!({"baseline": format!("{:?}", self.baseline), "after_loop": format!("{:?}", area::live()), "leaks": self.leaks}),
        );
        let growth = match (self.warm_rss, end_rss) {
            (Some(a), Some(b)) => Some(b - a),
            _ => None,
        };
        check(
            app,
            "lifecycle: memory growth over the measured cycles",
            growth.is_some_and(|g| g <= GROWTH_MB),
            json!({"mb": growth, "warm_up_rss_mb": self.warm_rss, "end_rss_mb": end_rss, "budget_mb": GROWTH_MB, "cycles": MEASURED, "one_cycle_per_event_loop_turn": true}),
        );
    }
}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    use super::*;

    #[test]
    fn a_first_window_must_show_every_gl_step_in_order() {
        let gpu = [&["fonts"], FIRST_GL_STEPS, &["first_frame"]].concat();
        let cpu = vec!["window", "first_frame"];
        assert!(first_window_explained(&gpu, Renderer::Gpu));
        assert!(first_window_explained(&cpu, Renderer::Cpu));
        assert!(first_window_explained(&gpu, Renderer::Auto));
        assert!(first_window_explained(&cpu, Renderer::Auto));
        // The renderer asked for is the one that ran.
        assert!(!first_window_explained(&cpu, Renderer::Gpu));
        assert!(!first_window_explained(&gpu, Renderer::Cpu));
        // One step missing, one too many inside, two swapped.
        for r in [Renderer::Gpu, Renderer::Auto] {
            for i in 0..FIRST_GL_STEPS.len() {
                let mut less = gpu.clone();
                less.remove(1 + i);
                assert!(!first_window_explained(&less, r), "{less:?}");
            }
            let mut more = gpu.clone();
            more.insert(2, "wait_for_driver");
            assert!(!first_window_explained(&more, r));
            let mut swapped = gpu.clone();
            swapped.swap(1, 2);
            assert!(!first_window_explained(&swapped, r));
        }
    }
}
