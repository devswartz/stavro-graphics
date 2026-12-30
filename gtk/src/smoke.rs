//! `--smoke [dir]`: the M11 Linux check, run inside the real GTK main loop
//! with the real window, header bar, toolbar, menu model and area.
//!
//! Input that tests routing is injected as real X events (XTEST through
//! `xdotool`, so it goes through GDK, the accelerators' capture phase and
//! the focused widget exactly as a user's would); everything is judged
//! against docs/M11-BUDGETS.md and written to `m11-gtk-linux.json`.
//!
//! Steps: first frame (cold), labelled controls, pointer calibration, every
//! catalog action against a headless twin area, toolbar buttons and
//! dropdowns, the menu model, command = shortcut (headless pairs), focus
//! routing (a key with a toolbar button focused never reaches the area;
//! with the area focused it does; text focus withdraws the accelerators it
//! takes; focus-out cancels a drag), text typed and composed through the
//! input-method context, pen strokes while switching tool and
//! colour by clicking the toolbar, wheel and Ctrl+wheel gestures, resize
//! and scale change and back, embedding parity at the M0 widths, zooms and
//! scales, 5 + 50 window create/dispose cycles, and 2 idle seconds.

use crate::area::{self, now, StavroArea};
use crate::window::{self, Built};
use crate::{access, parity};
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use serde_json::{json, Map, Value};
use stavro_application::access::{AccessAction, AccessRole};
use stavro_application::area::{live, LiveCounts};
use stavro_application::{Event, Modifiers};
use stavro_graphics::recording::{Offscreen, Op, Surface};
use stavro_graphics::Point;
use stavro_graphics_chart::area::ChartArea;
use stavro_graphics_chart::commands::{
    Card, Command, Kind, Shortcut, ALTERNATE_SHORTCUTS, CATALOG,
};
use stavro_graphics_chart::ink::{Tool, PALETTE};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

// Budgets from docs/M11-BUDGETS.md (Linux row) and M10 (frame, latency).
const COLD_MS: f64 = 500.;
const WARM_MEDIAN_MS: f64 = 150.;
const WARM_P95_MS: f64 = 250.;
const DISPOSE_MEDIAN_MS: f64 = 20.;
const DISPOSE_P95_MS: f64 = 50.;
const GROWTH_MB: f64 = 8.;
const FRAME_MS: [f64; 3] = [25., 50., 100.];
const LATENCY_FIRST_MS: f64 = 100.;
const LATENCY_STEADY_MS: f64 = 33.;
const RSS_MB: f64 = 192.;
const WARMUP: usize = 5;
const CYCLES: usize = 50;

/// How long to wait for something that must happen (an injected event to
/// arrive, a drag to begin) before calling it lost. Not a budget: a busy
/// machine may need any part of it, and running out of it fails.
const LOST_MS: u64 = 10_000;
/// How long a negative control watches for what must not happen.
const CONTROL_MS: u64 = 300;

struct Report {
    checks: Vec<Value>,
    data: Map<String, Value>,
}

impl Report {
    fn check(&mut self, name: &str, pass: bool, detail: Value) -> bool {
        println!("{} {name}: {detail}", if pass { "PASS" } else { "FAIL" });
        self.checks
            .push(json!({"name": name, "pass": pass, "detail": detail}));
        pass
    }
    fn info(&mut self, name: &str, v: Value) {
        self.data.insert(name.into(), v);
    }
    /// The detail of a check made before, to add a figure that is only
    /// worked out later. Its verdict stays as judged.
    fn detail(&mut self, name: &str) -> Option<&mut Value> {
        let c = self.checks.iter_mut().find(|c| c["name"] == name)?;
        c.get_mut("detail")
    }
}

async fn sleep(ms: u64) {
    glib::timeout_future(Duration::from_millis(ms)).await;
}

/// Poll `f` every 2 ms for up to `ms`.
async fn until(ms: u64, f: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        if f() {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        glib::timeout_future(Duration::from_millis(2)).await;
    }
}

/// Run xdotool (XTEST) without blocking the main loop.
async fn xdo(args: &[String]) -> Result<(), String> {
    let mut argv: Vec<&std::ffi::OsStr> = vec![std::ffi::OsStr::new("xdotool")];
    argv.extend(args.iter().map(std::ffi::OsStr::new));
    let p = gio::Subprocess::newv(&argv, gio::SubprocessFlags::NONE)
        .map_err(|e| format!("xdotool: {e}"))?;
    p.wait_check_future()
        .await
        .map_err(|e| format!("xdotool {args:?}: {e}"))
}

/// Key and button releases the window has received, counted ahead of every
/// other controller. An injected input ends in a release, so once the
/// release is counted the main loop has handled all of it.
#[derive(Clone, Default)]
struct Heard {
    keys: Rc<Cell<u64>>,
    buttons: Rc<Cell<u64>>,
}

impl Heard {
    fn listen(window: &impl IsA<gtk::Widget>) -> Self {
        let heard = Self::default();
        let c = gtk::EventControllerLegacy::new();
        c.set_propagation_phase(gtk::PropagationPhase::Capture);
        let h = heard.clone();
        c.connect_event(move |_, e| {
            match e.event_type() {
                gtk::gdk::EventType::KeyRelease => h.keys.set(h.keys.get() + 1),
                gtk::gdk::EventType::ButtonRelease => h.buttons.set(h.buttons.get() + 1),
                _ => {}
            }
            glib::Propagation::Proceed
        });
        window.add_controller(c);
        heard
    }
}

/// Wait until `count` has reached `want`, or fail: `what` was lost.
async fn arrived(count: &Cell<u64>, want: u64, what: &str) -> Result<(), String> {
    if until(LOST_MS, || count.get() >= want).await {
        return Ok(());
    }
    Err(format!(
        "{what}: injected, but {} of {want} releases arrived in {LOST_MS} ms",
        count.get()
    ))
}

/// Give the X keyboard a Compose key if it has none. For a key outside the
/// keymap xdotool maps a spare keycode, sends it and unmaps it again; GTK
/// looks the keycode up when it handles the event, and on a busy machine
/// that is after the unmapping, so the key is lost.
async fn compose_key(w: &impl IsA<gtk::Widget>) -> Result<(), String> {
    let display = w.as_ref().display();
    let mapped = || {
        display
            .map_keyval(gtk::gdk::Key::Multi_key)
            .is_some_and(|k| !k.is_empty())
    };
    if mapped() {
        return Ok(());
    }
    let argv = ["setxkbmap", "-option", "compose:menu"].map(std::ffi::OsStr::new);
    gio::Subprocess::newv(&argv, gio::SubprocessFlags::NONE)
        .map_err(|e| format!("setxkbmap: {e}"))?
        .wait_check_future()
        .await
        .map_err(|e| format!("setxkbmap: {e}"))?;
    if until(LOST_MS, mapped).await {
        Ok(())
    } else {
        Err("no Compose key in the keymap after setxkbmap".into())
    }
}

fn s<T: ToString>(v: T) -> String {
    v.to_string()
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}

/// Nearest-rank percentile of `v` (sorted copy).
/// Latency split per first/steady: Stavro's own work in the frame that
/// showed the input, and the rest (event delivery, clock wait, GTK/GSK).
fn latency_split(c: &area::AreaCounters) -> Value {
    let mut seen = std::collections::HashSet::new();
    let (mut fo, mut fr, mut so, mut sr) = (vec![], vec![], vec![], vec![]);
    for ((g, us), own) in c.latencies.iter().zip(&c.latency_own_micros) {
        let (o, rest) = (*own as f64 / 1000., us.saturating_sub(*own) as f64 / 1000.);
        if seen.insert(*g) {
            fo.push(o);
            fr.push(rest);
        } else {
            so.push(o);
            sr.push(rest);
        }
    }
    json!({"first": {"stavro_own": stats(fo.into_iter()), "rest": stats(fr.into_iter())},
        "steady": {"stavro_own": stats(so.into_iter()), "rest": stats(sr.into_iter())}})
}

/// Median, p95 and p99 of a sample, ms.
fn stats(v: impl Iterator<Item = f64>) -> Value {
    let v: Vec<f64> = v.collect();
    json!({"count": v.len(), "median": pct(&v, 50.), "p95": pct(&v, 95.), "p99": pct(&v, 99.)})
}

fn pct(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    let i = ((p / 100. * v.len() as f64).ceil() as usize).clamp(1, v.len()) - 1;
    v[i]
}

/// What of `total` no part covers, so parts and other add up to it.
/// Negative if parts overlap.
fn other(total: f64, parts: &[f64]) -> f64 {
    total - parts.iter().sum::<f64>()
}

/// Add "other" to a `Launch::split`: what of its total no step covers.
fn add_other(split: &mut Value) {
    let Some(row) = split.as_object_mut() else {
        return;
    };
    let steps = row.iter().filter(|(n, _)| *n != "total");
    let known: Vec<f64> = steps.filter_map(|(_, v)| v.as_f64()).collect();
    let rest = row["total"].as_f64().map(|t| other(t, &known));
    row.insert("other".into(), json!(rest));
}

/// The latency samples, ms: the first of each gesture, and the others.
fn first_and_steady(latencies: &[(u64, u64)]) -> (Vec<f64>, Vec<f64>) {
    let mut first = Vec::new();
    let mut steady = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (g, us) in latencies {
        let v = *us as f64 / 1000.;
        if seen.insert(*g) {
            first.push(v)
        } else {
            steady.push(v)
        }
    }
    (first, steady)
}

/// Each gesture's first sample by name and part (report only). The own
/// parts add up to `stavro_own`, and that with the two others to `total`.
fn first_samples(c: &area::AreaCounters) -> Vec<Value> {
    let sum = |v: &[u64], (from, to): (usize, usize)| {
        v.get(from..to).map_or(0, |v| v.iter().sum::<u64>()) as i64
    };
    let ms = |us: i64| us as f64 / 1000.;
    let mut rows = Vec::new();
    for f in &c.first_inputs {
        let Some(p) = f.sample else { continue };
        let render = sum(&c.render_micros, p.renders);
        let raster = sum(&c.raster_micros, p.renders);
        let (total, own) = (p.total_us as i64, p.own_us as i64);
        let (work, handlers) = (p.work_us as i64, p.handlers_us as i64);
        rows.push(json!({
            "gesture": if f.name.is_empty() { "before the first marked gesture" } else { f.name },
            "total": ms(total),
            "stavro_own": ms(own),
            "own_parts": {
                "input_handlers": ms(handlers),
                "frame_t": ms(own - handlers - render),
                "engine_render_rgba": ms(raster),
                "tile_diff_and_textures": ms(render - raster),
            },
            "gtk_gsk_in_frame": ms(work - own),
            "delivery_and_clock_wait": ms(total - work),
            "renders": p.renders.1 - p.renders.0,
        }));
    }
    rows
}

/// The slowest of `first_samples`, ms.
fn slowest_sample(rows: &[Value]) -> f64 {
    let totals = rows.iter().filter_map(|r| r["total"].as_f64());
    totals.fold(0., f64::max)
}

/// The steps of one warm create, in the order they run.
const CREATE_STEPS: [&str; 7] = [
    "stavro_area_construct",
    "gtk_window_widgets",
    "window_realize_incl_gsk_renderer",
    "present_after_realize",
    "wait_for_first_clock_frame",
    "stavro_first_render_rgba_and_texture",
    "clock_frame_to_after_paint_minus_render",
];

/// The cycle that took `total` ms, by step.
fn cycle_split(creates: &[f64], steps: &[[f64; 7]], total: f64) -> Value {
    let Some((_, s)) = creates.iter().zip(steps).find(|(c, _)| **c == total) else {
        return Value::Null;
    };
    let mut row: serde_json::Map<String, Value> = CREATE_STEPS
        .iter()
        .zip(s)
        .map(|(n, v)| (n.to_string(), json!(v)))
        .collect();
    row.insert("other".into(), json!(other(total, s)));
    row.insert("total".into(), json!(total));
    Value::Object(row)
}

fn rss_mb() -> Option<f64> {
    memory_stats::memory_stats().map(|m| m.physical_mem as f64 / (1024. * 1024.))
}

fn counts(l: LiveCounts) -> Value {
    json!({"areas": l.areas, "raster_surfaces": l.raster_surfaces,
        "offscreen_surfaces": l.offscreen_surfaces, "cache_entries": l.cache_entries,
        "cache_bytes": l.cache_bytes})
}

/// Maps area coordinates to X root pixels (calibrated once against the
/// area's own pointer position).
#[derive(Clone, Copy)]
struct Screen {
    offset: (f64, f64),
    scale: f64,
}

impl Screen {
    fn root(&self, w: &impl IsA<gtk::Widget>, x: f64, y: f64) -> (i64, i64) {
        let w = w.as_ref();
        let Some(native) = w.native() else {
            return (0, 0);
        };
        let p = w
            .compute_point(&native, &gtk::graphene::Point::new(x as f32, y as f32))
            .unwrap_or(gtk::graphene::Point::new(0., 0.));
        let (sx, sy) = native.surface_transform();
        (
            ((f64::from(p.x()) + sx) * self.scale + self.offset.0).round() as i64,
            ((f64::from(p.y()) + sy) * self.scale + self.offset.1).round() as i64,
        )
    }
    fn centre(&self, w: &impl IsA<gtk::Widget>) -> (i64, i64) {
        let w = w.as_ref();
        self.root(w, f64::from(w.width()) / 2., f64::from(w.height()) / 2.)
    }
}

async fn move_to(p: (i64, i64)) -> Result<(), String> {
    xdo(&[s("mousemove"), s(p.0), s(p.1)]).await
}

async fn click_widget(
    heard: &Heard,
    scr: &Screen,
    w: &impl IsA<gtk::Widget>,
) -> Result<(), String> {
    let (x, y) = scr.centre(w);
    let want = heard.buttons.get() + 1;
    xdo(&[s("mousemove"), s(x), s(y), s("click"), s("1")]).await?;
    sleep(30).await;
    arrived(&heard.buttons, want, "click").await
}

/// Press and release `k` (or a chord, "ctrl+z") and wait until the window
/// has had every key of it.
async fn key(heard: &Heard, k: &str) -> Result<(), String> {
    let want = heard.keys.get() + k.split('+').count() as u64;
    xdo(&[s("key"), s(k)]).await?;
    sleep(40).await;
    arrived(&heard.keys, want, k).await
}

/// Wait until the area has presented a frame after `presents` and stopped
/// asking for frames.
async fn settle(a: &StavroArea) -> bool {
    until(3000, || !a.ticking()).await && {
        sleep(30).await;
        true
    }
}

/// Ops normalised for comparison across areas: image ids are per process
/// object, so only size and placement count.
fn norm(ops: &[Op]) -> Vec<String> {
    ops.iter()
        .map(|o| {
            let t = format!("{o:?}");
            let mut out = String::with_capacity(t.len());
            let mut rest = t.as_str();
            while let Some(i) = rest.find("Image(") {
                out.push_str(&rest[..i + 6]);
                rest = &rest[i + 6..];
                let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
                rest = rest[digits..].trim_start();
            }
            out.push_str(rest);
            out
        })
        .collect()
}

fn record_all(a: &mut ChartArea) -> Result<Vec<Op>, String> {
    let mut surf = Surface::default();
    let mut off = Offscreen::default();
    {
        let mut p = surf.painter();
        a.render_with(&mut p, &mut off)?;
    }
    Ok(surf.ops)
}

/// The fields of the control state a command can change.
fn state_key(c: &stavro_graphics_chart::area::ControlState) -> Value {
    json!({"card": c.card.name(), "zoom": (c.zoom_percent * 100.).round() / 100.,
        "tool": c.tool.name(), "color": c.color, "width": c.width, "smoothing": c.smoothing,
        "undo": c.can_undo, "redo": c.can_redo, "eased": c.eased,
        "preview": c.print_preview, "document": c.document})
}

fn shortcut_text(sc: &Shortcut) -> String {
    let mut t = String::new();
    if sc.modifiers.command {
        t += "Ctrl+";
    }
    if sc.modifiers.shift {
        t += "Shift+";
    }
    if sc.modifiers.alt {
        t += "Alt+";
    }
    t + sc.key
}

/// Every catalog shortcut (and alternate) gives the same state and the
/// same draw ops as its command, on two fresh headless areas.
fn commands_equal_shortcuts(book: &stavro_graphics_skia::FontBook) -> Result<Vec<Value>, String> {
    let mut pairs: Vec<(Shortcut, Command, &str)> = CATALOG
        .iter()
        .filter_map(|c| c.shortcut.map(|sc| (sc, c.command, c.id)))
        .collect();
    for (sc, id) in ALTERNATE_SHORTCUTS.iter() {
        let c = Command::from_id(id).ok_or(format!("alternate for unknown id {id}"))?;
        pairs.push((*sc, c, id));
    }
    let mut out = Vec::new();
    for (sc, command, id) in pairs {
        let t0 = Duration::from_secs(1);
        let make = || -> Result<ChartArea, String> {
            let mut a =
                ChartArea::new((1000., 600.), 1., book.clone()).map_err(|e| e.to_string())?;
            a.focus(true, t0);
            Ok(a)
        };
        let (mut a, mut b) = (make()?, make()?);
        let t1 = t0 + Duration::from_millis(10);
        a.command(command, t1);
        let r = b.key(sc.key, sc.modifiers, t1);
        for t in [500, 1000, 3000] {
            a.frame(t1 + Duration::from_millis(t));
            b.frame(t1 + Duration::from_millis(t));
        }
        let same_state = state_key(&a.controls()) == state_key(&b.controls());
        let same_ops = norm(&record_all(&mut a)?) == norm(&record_all(&mut b)?);
        out.push(
            json!({"id": id, "shortcut": shortcut_text(&sc), "handled": r.handled,
            "same_state": same_state, "same_ops": same_ops}),
        );
    }
    Ok(out)
}

fn menu_actions(model: &gio::MenuModel, out: &mut Vec<String>) {
    for i in 0..model.n_items() {
        if let Some(v) = model.item_attribute_value(i, "action", None) {
            if let Some(a) = v.get::<String>() {
                out.push(a);
            }
        }
        for link in ["section", "submenu"] {
            if let Some(m) = model.item_link(i, link) {
                menu_actions(&m, out);
            }
        }
    }
}

fn controls_labelled(b: &Built) -> Vec<Value> {
    let mut v: Vec<(&str, gtk::Widget)> = vec![
        ("previous", b.previous.clone().upcast()),
        ("next", b.next.clone().upcast()),
        ("cards", b.cards.clone().upcast()),
        ("zoom_out", b.zoom_out.clone().upcast()),
        ("zoom_label", b.zoom_label.clone().upcast()),
        ("zoom_in", b.zoom_in.clone().upcast()),
        ("actual", b.actual.clone().upcast()),
        ("undo", b.undo.clone().upcast()),
        ("redo", b.redo.clone().upcast()),
        ("menu", b.menu.clone().upcast()),
        ("width", b.width.clone().upcast()),
        ("smoothing", b.smoothing.clone().upcast()),
        ("clear", b.clear.clone().upcast()),
    ];
    for (i, t) in b.tools.iter().enumerate() {
        v.push((Tool::ALL[i].name(), t.clone().upcast()));
    }
    for (i, c) in b.colours.iter().enumerate() {
        v.push((["red", "blue", "black", "green"][i], c.clone().upcast()));
    }
    v.into_iter()
        .map(|(n, w)| {
            let tip = w.tooltip_text().map(|t| t.to_string()).unwrap_or_default();
            json!({"control": n, "tooltip": tip, "ok": !tip.is_empty()})
        })
        .collect()
}

fn word_point(a: &StavroArea, word: &str) -> Option<Point> {
    a.with_core(|c| {
        let chart = c.chart();
        let r = chart.words().iter().find(|w| w.text == word)?.rects[0];
        Some(
            chart
                .transform()
                .to_view(Point(r.0 + r.2 / 2., r.1 + r.3 / 2.)),
        )
    })
    .flatten()
}

fn strokes(a: &StavroArea) -> Vec<(Tool, [u8; 4], usize)> {
    a.with_core(|c| {
        c.chart()
            .ink()
            .strokes()
            .iter()
            .map(|s| {
                let t = match s.kind {
                    stavro_graphics_chart::ink::StrokeKind::Pen => Tool::Pen,
                    stavro_graphics_chart::ink::StrokeKind::Highlighter => Tool::Highlighter,
                };
                (t, s.color, s.points.len())
            })
            .collect()
    })
    .unwrap_or_default()
}

/// Drag across the area from `from` to `to` (area coordinates) in `n`
/// real X motion events about one frame apart.
async fn drag(
    heard: &Heard,
    scr: &Screen,
    a: &StavroArea,
    from: (f64, f64),
    to: (f64, f64),
    n: usize,
) -> Result<(), String> {
    let want = heard.buttons.get() + 1;
    let p0 = scr.root(a, from.0, from.1);
    let mut args = vec![s("mousemove"), s(p0.0), s(p0.1), s("mousedown"), s("1")];
    for i in 1..=n {
        let t = i as f64 / n as f64;
        let wave = (t * std::f64::consts::TAU).sin() * 20.;
        let p = scr.root(
            a,
            from.0 + (to.0 - from.0) * t,
            from.1 + (to.1 - from.1) * t + wave,
        );
        args.extend([s("sleep"), s("0.016"), s("mousemove"), s(p.0), s(p.1)]);
    }
    args.extend([s("sleep"), s("0.02"), s("mouseup"), s("1")]);
    xdo(&args).await?;
    sleep(60).await;
    arrived(&heard.buttons, want, "drag").await
}

/// Run the smoke script and write `dir/m11-gtk-linux.json`. An unjudged
/// run (`judged` false, e.g. the default renderer reported beside a judged
/// one) records `pass_if_judged` instead of `pass` and fails only if the
/// script could not complete or write its report.
pub async fn run(
    app: &gtk::Application,
    b: Built,
    dir: &str,
    started: Launch,
    judged: bool,
    first_only: bool,
) -> bool {
    let mut r = Report {
        checks: Vec::new(),
        data: Map::new(),
    };
    let ok = match steps(app, &b, &mut r, &started, first_only).await {
        Ok(()) => true,
        Err(e) => {
            r.check("smoke_completed", false, json!(e));
            false
        }
    };
    let all = ok && r.checks.iter().all(|c| c["pass"] == true);
    let failed: Vec<&Value> = r
        .checks
        .iter()
        .filter(|c| c["pass"] != true)
        .map(|c| &c["name"])
        .collect();
    let renderer = b
        .window
        .renderer()
        .map(|x| x.type_().name().to_string())
        .unwrap_or_default();
    let mut doc = json!({
        "check": "gtk-smoke",
        "target": format!("linux-gtk4 {renderer} device scale {}", b.area.scale_factor()),
        "gsk_renderer": renderer,
        "gsk_renderer_env": std::env::var("GSK_RENDERER").ok(),
        "judged": judged,
        "budgets": "docs/M11-BUDGETS.md",
        "gtk": format!("{}.{}.{}", gtk::major_version(), gtk::minor_version(), gtk::micro_version()),
        "gdk_scale": std::env::var("GDK_SCALE").ok(),
        "pass": all,
        "failures": failed,
        "checks": r.checks,
        "data": Value::Object(r.data),
    });
    if !judged {
        // Reported next to the judged run, not judged itself (a summary
        // lists only objects with a boolean "pass").
        let o = doc.as_object_mut().expect("object");
        let v = o.remove("pass").unwrap_or_default();
        o.insert("pass_if_judged".into(), v);
    }
    let path = std::path::Path::new(dir).join("m11-gtk-linux.json");
    let wrote = std::fs::create_dir_all(dir).and_then(|_| {
        std::fs::write(
            &path,
            serde_json::to_string_pretty(&doc).unwrap_or_default(),
        )
    });
    match wrote {
        Ok(()) => println!(
            "smoke: wrote {} ({})",
            path.display(),
            match (judged, all) {
                (_, true) => "PASS",
                (true, false) => "FAIL",
                (false, false) => "would FAIL; unjudged",
            }
        ),
        Err(e) => {
            eprintln!("smoke: could not write {}: {e}", path.display());
            return false;
        }
    }
    all || (!judged && ok)
}

/// The name and provenance of the first-create row. On Linux GTK the time
/// is dominated by llvmpipe compiling GSK's shaders when Mesa's disk shader
/// cache is empty, so the row says which cache it ran on. `scripts/linux.sh`
/// points `MESA_SHADER_CACHE_DIR` at a fresh directory per run, fills it with
/// an earlier, separate `--first-create-only` process (reported as the
/// empty-cache number) and then tells the judged process through
/// `STAVRO_MESA_SHADER_CACHE`. This process never warms anything itself.
fn first_create_row() -> (&'static str, Value) {
    let dir = std::env::var("MESA_SHADER_CACHE_DIR").ok();
    let state = std::env::var("STAVRO_MESA_SHADER_CACHE").ok();
    let cache = json!({"mesa_shader_cache_dir_set": dir.is_some(),
        "state_declared_by_runner": state});
    match state.as_deref() {
        Some("empty") if dir.is_some() => (
            "cold_create_to_first_frame",
            json!({"mesa_shader_cache": cache,
                "note": "true cold: a fresh, empty Mesa shader cache directory, so llvmpipe compiles GSK's shaders inside this create"}),
        ),
        Some("populated-by-prior-launch") if dir.is_some() => {
            let empty = std::env::var("STAVRO_EMPTY_CACHE_REPORT").ok();
            let empty_ms = empty
                .as_deref()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| {
                    v["checks"].as_array().and_then(|cs| {
                        cs.iter()
                            .find(|c| c["name"] == "cold_create_to_first_frame")
                            .map(|c| c["detail"].clone())
                    })
                });
            let verdict = match empty_ms.as_ref().and_then(|d| d["ms"].as_f64()) {
                Some(m) if m <= COLD_MS => "PASS on fresh llvmpipe cache",
                Some(_) => "FAIL on fresh llvmpipe cache",
                None => "empty-cache report missing",
            };
            (
                "first_create_mesa_cache_populated_by_prior_launch",
                json!({"mesa_shader_cache": cache,
                    "note": "departure (Linux GTK only, approved): judged on a Mesa disk shader cache filled by an earlier, separate launch of this binary in the same CI step; this is not a cold create. The empty-cache number is beside it.",
                    "empty_cache": {"verdict": verdict, "report": empty.as_deref().and_then(|p| std::path::Path::new(p).file_name()).map(|f| f.to_string_lossy().into_owned()), "ms": empty_ms.as_ref().map(|d| d["ms"].clone()),
                        "timeline_ms": empty_ms.as_ref().map(|d| d["timeline_ms"].clone()),
                        "split_ms": empty_ms.as_ref().map(|d| d["split_ms"].clone())}}),
            )
        }
        _ => (
            "first_create_to_first_frame",
            json!({"mesa_shader_cache": cache,
                "note": "Mesa shader cache state not controlled by the runner (scripts/linux.sh m11 controls it); neither called cold nor warm"}),
        ),
    }
}

async fn steps(
    app: &gtk::Application,
    b: &Built,
    r: &mut Report,
    launch: &Launch,
    first_only: bool,
) -> Result<(), String> {
    let a = b.area.clone();
    let book = area::book()?;

    // First frame of the first window of the process.
    let presented = until(10_000, || a.counters().first_present.is_some()).await;
    let c = a.counters();
    let cold = c.first_present.map(|t| ms(t.duration_since(launch.asked)));
    let (name, mut detail) = first_create_row();
    let d = detail.as_object_mut().expect("object");
    d.insert("ms".into(), json!(cold));
    d.insert("budget".into(), json!(COLD_MS));
    d.insert("definition".into(), json!("first window of the process: window::build (area construction, fonts already loaded by the process) to the after-paint of the area's first frame"));
    d.insert("timeline_ms".into(), launch.timeline(&c));
    d.insert("split_ms".into(), launch.split(&c));
    r.check(
        name,
        presented && cold.is_some_and(|c| c <= COLD_MS),
        detail,
    );
    if first_only {
        // `--first-create-only`: the process exists to time its first create
        // on the cache it found; the rest of the smoke is not run.
        if let Some(d) = r.detail(name) {
            add_other(&mut d["split_ms"]);
        }
        return Ok(());
    }
    let renderer = b
        .window
        .native()
        .and_then(|n| n.renderer())
        .map(|x| x.type_().name().to_string());
    let scale = a.device_scale();
    r.info("renderer", json!(renderer));
    r.info("device_scale", json!(scale));
    r.info("window_scale_factor", json!(b.window.scale_factor()));
    settle(&a).await;
    if let Some(e) = a.take_error() {
        return Err(format!("area error: {e}"));
    }

    // Every control has a tooltip and the area has its accessible nodes.
    let labelled = controls_labelled(b);
    let all_labelled = labelled.iter().all(|c| c["ok"] == true);
    r.check("controls_labelled", all_labelled, json!(labelled));
    let nodes = access::nodes_alive();
    let tree = a.with_core(|c| c.access_tree()).ok_or("no core")?;
    let valid = tree.validate().is_ok();
    let mirrored = a.imp().access.borrow().len();
    r.check(
        "access_tree_mirrored",
        valid && mirrored == tree.nodes.len() && nodes >= mirrored,
        json!({"nodes": tree.nodes.len(), "widgets": mirrored, "valid": valid}),
    );

    // Calibrate X root coordinates against the area's own pointer.
    let mut scr = Screen {
        offset: (0., 0.),
        scale: f64::from(b.window.scale_factor()),
    };
    let heard = Heard::listen(&b.window);
    let target = scr.root(&a, 200., 150.);
    let at0 = a.imp().cursor.get();
    move_to(target).await?;
    until(LOST_MS, || a.imp().cursor.get() != at0).await;
    sleep(80).await;
    let (cx, cy) = a.imp().cursor.get();
    scr.offset = ((200. - cx) * scr.scale, (150. - cy) * scr.scale);
    let near = |(cx, cy): (f64, f64)| (cx - 210.).abs() <= 1. && (cy - 160.).abs() <= 1.;
    move_to(scr.root(&a, 210., 160.)).await?;
    until(LOST_MS, || near(a.imp().cursor.get())).await;
    sleep(80).await;
    let (cx, cy) = a.imp().cursor.get();
    let mapped = near((cx, cy));
    r.check("pointer_mapping", mapped,
        json!({"offset_px": [scr.offset.0, scr.offset.1], "x_scale": scr.scale, "got": [cx, cy], "want": [210, 160]}));
    if !mapped {
        return Err("X pointer does not reach the area; real-input steps cannot run".into());
    }

    // Negative control: nothing was injected, so nothing arrives. The waits
    // of the input steps below cannot end by themselves.
    let (keys0, buttons0) = (heard.keys.get(), heard.buttons.get());
    let ghost = until(CONTROL_MS, || {
        heard.keys.get() > keys0 || heard.buttons.get() > buttons0
    })
    .await;
    r.check(
        "control_no_input_no_arrival",
        !ghost,
        json!({"keys": heard.keys.get() - keys0, "buttons": heard.buttons.get() - buttons0, "watched_ms": CONTROL_MS}),
    );

    // The menu opens (its model and popover are made on first open), its
    // model holds every catalog command and every action exists.
    let had_model = b.menu.menu_model().is_some();
    b.menu.popup();
    sleep(150).await;
    let popped = b.menu.popover().is_some_and(|p| p.is_visible());
    b.menu.popdown();
    sleep(80).await;
    r.check(
        "menu_opens",
        popped,
        json!({"popover_visible": popped, "model_before_first_open": had_model}),
    );
    let mut in_menu = Vec::new();
    menu_actions(
        b.menu.menu_model().as_ref().ok_or("no menu model")?,
        &mut in_menu,
    );
    let missing: Vec<&str> = CATALOG
        .iter()
        .map(|c| c.id)
        .filter(|id| !in_menu.contains(&window::detailed(id)))
        .collect();
    let no_action: Vec<&str> = CATALOG
        .iter()
        .map(|c| c.id)
        .filter(|id| b.window.lookup_action(&window::action_name(id)).is_none())
        .collect();
    r.check("menu_has_every_command", missing.is_empty() && no_action.is_empty(),
        json!({"menu_items": in_menu.len(), "missing_from_menu": missing, "missing_actions": no_action}));
    a.grab_focus();
    settle(&a).await;

    // Every catalog action, activated as the menu does, against a twin.
    let (w, h) = a.with_core(|c| c.size()).ok_or("no core")?;
    let mut twin = ChartArea::new((w, h), scale, book.clone()).map_err(|e| e.to_string())?;
    twin.focus(true, now());
    let mut sequence: Vec<Command> = CATALOG.iter().map(|c| c.command).collect();
    // Draw something first so Undo/Redo/Clear have work, then leave the
    // modes the catalog toggles.
    sequence.extend([
        Command::Show(Card::Document),
        Command::PrintPreview,
        Command::Show(Card::Chart),
        Command::ZoomActual,
        Command::Tool(Tool::Select),
    ]);
    let mut acts = Vec::new();
    let mut acts_ok = true;
    for c in sequence {
        let id = c.id().ok_or("command outside the catalog")?;
        let name = window::action_name(id);
        let action = b.window.lookup_action(&name);
        let enabled_real = action.as_ref().is_some_and(|x| x.is_enabled());
        let enabled_core = a.command_state(c).map(|s| s.enabled).unwrap_or(false);
        let res = WidgetExt::activate_action(&b.window, &format!("win.{name}"), None);
        if enabled_real {
            twin.command(c, now());
        }
        settle(&a).await;
        let t = now() + Duration::from_secs(5);
        twin.frame(t);
        let real = a.controls().ok_or("no core")?;
        let same = state_key(&real) == state_key(&twin.controls());
        let checked = match (
            c.info().map(|i| i.kind),
            action.as_ref().and_then(|x| x.state()),
        ) {
            (Some(Kind::Radio | Kind::Check), Some(v)) => {
                Some(v.get::<bool>() == a.command_state(c).map(|s| s.checked))
            }
            _ => None,
        };
        let ok = res.is_ok() && same && enabled_real == enabled_core && checked != Some(false);
        acts_ok &= ok;
        acts.push(
            json!({"id": id, "activated": res.is_ok(), "enabled": enabled_real,
            "enabled_matches_core": enabled_real == enabled_core, "state_matches_twin": same,
            "check_state_synced": checked, "state": state_key(&real)}),
        );
    }
    drop(twin);
    r.check("every_action_runs_like_its_command", acts_ok, json!(acts));

    // Toolbar buttons and dropdowns (clicked as a user would, by signal).
    let mut tb = Vec::new();
    fn press(
        tb: &mut Vec<Value>,
        name: &str,
        f: &dyn Fn(),
        want: &dyn Fn(&Value) -> bool,
        a: &StavroArea,
    ) -> bool {
        f();
        let v = a.controls().map(|c| state_key(&c)).unwrap_or(Value::Null);
        let ok = want(&v);
        tb.push(json!({"control": name, "ok": ok, "state": v}));
        ok
    }
    let mut tb_ok = true;
    tb_ok &= press(
        &mut tb,
        "next",
        &|| b.next.emit_clicked(),
        &|v| v["card"] == Card::Gallery.name(),
        &a,
    );
    tb_ok &= press(
        &mut tb,
        "previous",
        &|| b.previous.emit_clicked(),
        &|v| v["card"] == Card::Chart.name(),
        &a,
    );
    tb_ok &= press(
        &mut tb,
        "cards",
        &|| b.cards.set_selected(2),
        &|v| v["card"] == Card::Board.name(),
        &a,
    );
    tb_ok &= press(
        &mut tb,
        "cards_back",
        &|| b.cards.set_selected(0),
        &|v| v["card"] == Card::Chart.name(),
        &a,
    );
    settle(&a).await;
    tb_ok &= press(
        &mut tb,
        "zoom_in",
        &|| b.zoom_in.emit_clicked(),
        &|_| true,
        &a,
    );
    settle(&a).await;
    let zin = a.controls().map(|c| c.zoom_percent).unwrap_or(0.);
    let lbl_in = b.zoom_label.text().to_string();
    b.actual.emit_clicked();
    settle(&a).await;
    let zact = a.controls().map(|c| c.zoom_percent).unwrap_or(0.);
    b.zoom_out.emit_clicked();
    settle(&a).await;
    let zout = a.controls().map(|c| c.zoom_percent).unwrap_or(0.);
    b.actual.emit_clicked();
    settle(&a).await;
    let zoom_ok = zin > 100. && zact == 100. && zout < 100. && lbl_in == format!("{zin:.0}%");
    tb_ok &= zoom_ok;
    tb.push(json!({"control": "zoom_in/actual/zoom_out", "ok": zoom_ok, "percent": [zin, zact, zout], "label_after_in": lbl_in}));
    tb_ok &= press(
        &mut tb,
        "width",
        &|| b.width.set_selected(2),
        &|v| v["width"] == 2,
        &a,
    );
    tb_ok &= press(
        &mut tb,
        "smoothing",
        &|| b.smoothing.emit_clicked(),
        &|_| true,
        &a,
    );
    let sm = a.controls().map(|c| c.smoothing);
    b.smoothing.emit_clicked();
    let sm2 = a.controls().map(|c| c.smoothing);
    let sm_ok = sm.is_some() && sm != sm2 && b.smoothing.is_active() == sm2.unwrap_or(false);
    tb_ok &= sm_ok;
    tb.push(json!({"control": "smoothing toggles and shows its state", "ok": sm_ok}));
    b.width.set_selected(1);
    r.check("toolbar_controls", tb_ok, json!(tb));

    // Command = shortcut (state and ops), headless pairs.
    let pairs = commands_equal_shortcuts(&book)?;
    let pairs_ok = pairs
        .iter()
        .all(|p| p["same_state"] == true && p["same_ops"] == true);
    r.check("commands_equal_shortcuts", pairs_ok, json!(pairs));

    // Focus routing with real keys.
    a.command(Command::Tool(Tool::Select));
    a.command(Command::Show(Card::Chart));
    settle(&a).await;
    move_to(scr.root(&a, 300., 300.)).await?;
    b.smoothing.grab_focus();
    sleep(50).await;
    let button_focused = b.smoothing.has_focus();
    let keys0 = a.counters().keys;
    key(&heard, "h").await?;
    let tool_after_button = a.controls().map(|c| c.tool);
    let keys_after_button = a.counters().keys;
    key(&heard, "ctrl+bracketright").await?;
    let card_by_accel = a.controls().map(|c| c.card);
    key(&heard, "ctrl+bracketleft").await?;
    a.grab_focus();
    sleep(50).await;
    let area_focused = a.has_focus();
    key(&heard, "h").await?;
    let tool_after_area = a.controls().map(|c| c.tool);
    let keys_after_area = a.counters().keys;
    let routing_ok = button_focused
        && keys_after_button == keys0
        && tool_after_button == Some(Tool::Select)
        && card_by_accel == Some(Card::Gallery)
        && area_focused
        && keys_after_area > keys_after_button
        && tool_after_area == Some(Tool::Highlighter);
    r.check("focus_routing_keys", routing_ok, json!({
        "toolbar_button_focused": button_focused,
        "key_h_with_button_focused": {"area_keys_delta": keys_after_button - keys0, "tool": tool_after_button.map(|t| t.name())},
        "ctrl_bracketright_with_button_focused_card": card_by_accel.map(|c| c.name()),
        "area_focused": area_focused,
        "key_h_with_area_focused": {"area_keys_delta": keys_after_area - keys_after_button, "tool": tool_after_area.map(|t| t.name())},
    }));
    a.command(Command::Tool(Tool::Select));

    // Text focus withdraws the accelerators the text takes, then restores.
    let undo = window::detailed("edit.undo");
    let accels_before = app.accels_for_action(&undo);
    a.command(Command::Show(Card::Text));
    settle(&a).await;
    let text_id = a
        .with_core(|c| {
            c.access_tree()
                .nodes
                .iter()
                .find(|n| n.role == AccessRole::TextInput)
                .map(|n| n.id)
        })
        .flatten();
    if let Some(id) = text_id {
        a.access_action(id, AccessAction::Focus);
    }
    sleep(50).await;
    let text_focused = a.with_core(|c| c.chart().text_focused()).unwrap_or(false);
    let accels_text = app.accels_for_action(&undo);
    let undo_before = a.controls().map(|c| (c.can_undo, c.can_redo));
    key(&heard, "x").await?;
    key(&heard, "ctrl+z").await?;
    let undo_after = a.controls().map(|c| (c.can_undo, c.can_redo));
    // Escape leaves the text (its own key); the accelerators come back.
    key(&heard, "Escape").await?;
    let text_left = !a.with_core(|c| c.chart().text_focused()).unwrap_or(true);
    let accels_after = app.accels_for_action(&undo);
    a.command(Command::Show(Card::Chart));
    settle(&a).await;
    let has = |v: &[glib::GString]| v.iter().any(|s| s == "<Control>z");
    let withdraw_ok = text_id.is_some()
        && text_focused
        && text_left
        && has(&accels_before)
        && !has(&accels_text)
        && has(&accels_after);
    r.check("text_focus_withdraws_accelerators", withdraw_ok, json!({
        "text_input": text_id.map(|i| i.0), "text_focused": text_focused, "escape_left_text": text_left,
        "ctrl_z_before": has(&accels_before), "ctrl_z_while_text": has(&accels_text), "ctrl_z_after": has(&accels_after),
        "text_undo_redo_before_after_typing_and_ctrl_z": [undo_before, undo_after],
    }));

    // The input method: real keys through GTK's own Compose, then Korean
    // composition spoken by the context's signals (no Korean input method is
    // installed on a build machine).
    a.command(Command::Show(Card::Text));
    settle(&a).await;
    let detached = !a.ime().attached();
    if let Some(id) = text_id {
        a.access_action(id, AccessAction::Focus);
    }
    a.grab_focus();
    sleep(50).await;
    let value = || {
        let t = a.with_core(|c| c.text_target()).flatten();
        t.map(|t| t.value).unwrap_or_default()
    };
    let attached = a.ime().attached();
    compose_key(&a).await?;
    let start = value();
    for k in ["b", "Multi_key", "apostrophe", "e"] {
        key(&heard, k).await?;
    }
    let composed = value();
    a.ime().context().emit_by_name::<()>("commit", &[&"한"]);
    let committed = value();
    let deleted = a
        .ime()
        .context()
        .emit_by_name::<bool>("delete-surrounding", &[&-1i32, &1i32]);
    let after_delete = value();
    key(&heard, "Escape").await?;
    let left = !a.ime().attached();
    // Negative control: the same keys without Compose are three characters.
    if let Some(id) = text_id {
        a.access_action(id, AccessAction::Focus);
    }
    for k in ["b", "apostrophe", "e"] {
        key(&heard, k).await?;
    }
    let plain = value();
    key(&heard, "Escape").await?;
    let uncomposed = plain.contains("b'e") && !composed.contains("b'e");
    a.command(Command::Show(Card::Chart));
    settle(&a).await;
    let ime_ok = detached
        && attached
        && left
        && composed == format!("bé{start}")
        && committed == format!("bé한{start}")
        && deleted
        && after_delete == composed;
    let head = |s: &str| s.chars().take(6).collect::<String>();
    r.check(
        "input_method",
        ime_ok,
        json!({
            "attached_before_during_after_text_focus": [!detached, attached, !left],
            "typed_b_compose_apostrophe_e": head(&composed), "committed": head(&committed),
            "deleted_surrounding": deleted, "after_delete": head(&after_delete),
        }),
    );

    r.check(
        "control_no_compose_key_no_accent",
        uncomposed,
        json!({"typed_b_apostrophe_e": plain.chars().take(9).collect::<String>()}),
    );

    // Pen strokes, switching tool and colour by clicking the toolbar.
    a.grab_focus();
    a.command(Command::Clear);
    settle(&a).await;
    let before = strokes(&a).len();
    click_widget(&heard, &scr, &b.tools[1]).await?;
    click_widget(&heard, &scr, &b.colours[0]).await?;
    a.begin_gesture("pen drag, first colour");
    drag(&heard, &scr, &a, (120., 360.), (520., 380.), 30).await?;
    click_widget(&heard, &scr, &b.colours[1]).await?;
    a.begin_gesture("pen drag, second colour");
    drag(&heard, &scr, &a, (120., 420.), (520., 440.), 30).await?;
    click_widget(&heard, &scr, &b.tools[2]).await?;
    a.begin_gesture("highlighter drag");
    drag(&heard, &scr, &a, (120., 480.), (520., 480.), 30).await?;
    settle(&a).await;
    let got = strokes(&a);
    let new = &got[before.min(got.len())..];
    let pen_ok = new.len() == 3
        && new[0].0 == Tool::Pen
        && new[0].1 == PALETTE[0]
        && new[1].0 == Tool::Pen
        && new[1].1 == PALETTE[1]
        && new[2].0 == Tool::Highlighter
        && new.iter().all(|s| s.2 >= 3)
        && b.tools[2].is_active()
        && b.colours[1].is_active();
    r.check("pen_strokes_with_toolbar_switches", pen_ok, json!({
        "strokes": new.iter().map(|s| json!({"tool": s.0.name(), "color": s.1, "points": s.2})).collect::<Vec<_>>(),
    }));
    click_widget(&heard, &scr, &b.undo).await?;
    let undone = strokes(&a).len();
    click_widget(&heard, &scr, &b.redo).await?;
    let redone = strokes(&a).len();
    r.check(
        "undo_redo_buttons",
        undone + 1 == got.len() && redone == got.len(),
        json!({"strokes": got.len(), "after_undo": undone, "after_redo": redone}),
    );

    // Focus-out cancels a drag: press, move, move focus away, release.
    a.grab_focus();
    let y = (a.height() as f64 - 40.).min(540.);
    let p0 = scr.root(&a, 150., y);
    let p1 = scr.root(&a, 300., y);
    let n0 = strokes(&a).len();
    xdo(&[
        s("mousemove"),
        s(p0.0),
        s(p0.1),
        s("mousedown"),
        s("1"),
        s("sleep"),
        s("0.03"),
        s("mousemove"),
        s(p1.0),
        s(p1.1),
    ])
    .await?;
    until(LOST_MS, || a.imp().drag_kind.get().is_some()).await;
    sleep(50).await;
    let dragging = a.imp().drag_kind.get().is_some();
    // Negative control: with the focus left alone the drag stays alive.
    let ended = until(CONTROL_MS, || a.imp().drag_kind.get().is_none()).await;
    r.check(
        "control_drag_survives_without_focus_out",
        dragging && !ended,
        json!({"dragging": dragging, "ended": ended, "watched_ms": CONTROL_MS}),
    );
    b.clear.grab_focus();
    sleep(30).await;
    let cancelled = a.imp().drag_kind.get().is_none();
    let p2 = scr.root(&a, 400., y);
    let want = heard.buttons.get() + 1;
    xdo(&[s("mousemove"), s(p2.0), s(p2.1), s("mouseup"), s("1")]).await?;
    sleep(50).await;
    arrived(&heard.buttons, want, "release after focus-out").await?;
    let points_after = strokes(&a).last().map(|s| s.2);
    sleep(50).await;
    r.check("focus_out_cancels_drag", dragging && cancelled && strokes(&a).last().map(|s| s.2) == points_after,
        json!({"dragging_before": dragging, "cancelled_on_focus_out": cancelled, "strokes_before": n0, "strokes_after": strokes(&a).len()}));
    a.grab_focus();
    a.command(Command::Tool(Tool::Select));

    // Wheel and Ctrl+wheel gestures (latency samples).
    move_to(scr.root(&a, 400., 300.)).await?;
    for (name, mods, button) in [
        ("wheel down", "", "5"),
        ("wheel up", "", "4"),
        ("Ctrl+wheel up", "ctrl", "4"),
        ("Ctrl+wheel down", "ctrl", "5"),
    ] {
        a.begin_gesture(name);
        let mut args = Vec::new();
        if !mods.is_empty() {
            args.extend([s("keydown"), s(mods)]);
        }
        args.extend([
            s("click"),
            s("--repeat"),
            s("8"),
            s("--delay"),
            s("40"),
            s(button),
        ]);
        if !mods.is_empty() {
            args.extend([s("keyup"), s(mods)]);
        }
        xdo(&args).await?;
        settle(&a).await;
    }
    a.command(Command::ZoomActual);
    settle(&a).await;
    // Clicks on words (selection) through the real pointer.
    for (name, wd) in [
        ("click on lamp", "lamp"),
        ("click on Morning", "Morning"),
        ("click on table", "table"),
    ] {
        if let Some(p) = word_point(&a, wd) {
            a.begin_gesture(name);
            let q = scr.root(&a, p.0, p.1);
            xdo(&[s("mousemove"), s(q.0), s(q.1), s("click"), s("1")]).await?;
            settle(&a).await;
        }
    }

    // Resize and back, scale change and back: identical ops.
    let block = |a: &StavroArea| {
        a.with_core(parity::record)
            .ok_or("no core".to_string())
            .and_then(|r| r)
    };
    let ops0 = block(&a)?;
    let size0 = a.with_core(|c| c.size()).ok_or("no core")?;
    let (dw, dh) = b.window.default_size();
    b.window
        .set_default_size((size0.0 as i32 - 250).min(700), dh);
    let resized = until(2000, || {
        a.with_core(|c| c.size().0 < size0.0 - 100.)
            .unwrap_or(false)
    })
    .await;
    let size1 = a.with_core(|c| c.size());
    let page1 = a.with_core(|c| c.chart().words().first().map(|_| c.size().0));
    settle(&a).await;
    b.window.set_default_size(dw, dh);
    let back = until(2000, || a.with_core(|c| c.size() == size0).unwrap_or(false)).await;
    settle(&a).await;
    let ops1 = block(&a)?;
    let resize_ok = resized && back && ops0 == ops1;
    r.check(
        "resize_and_back",
        resize_ok,
        json!({"size": [size0.0, size0.1], "narrow": size1.map(|s| [s.0, s.1]),
        "narrow_seen": resized, "restored": back, "ops_identical": ops0 == ops1, "page": page1,
        "difference": parity::first_difference(&ops1, &ops0)}),
    );
    let other = if scale == 2. { 1. } else { 2. };
    a.with_core(|c| c.set_scale(other));
    let ops_other = block(&a)?;
    a.with_core(|c| c.set_scale(scale));
    let ops2 = block(&a)?;
    a.queue_draw();
    settle(&a).await;
    r.check(
        "display_change_and_back",
        ops2 == ops0,
        json!({"scale": scale, "via": other,
        "ops_identical": ops2 == ops0, "ops_at_other_scale_identical": ops_other == ops0}),
    );

    // Embedding parity in real windows at the M0 widths.
    let parity_rows = embedding_parity(app, &book, scale).await?;
    let compared: Vec<&Value> = parity_rows
        .iter()
        .filter(|p| p["status"] != "blocked")
        .collect();
    let parity_ok = !compared.is_empty() && compared.iter().all(|p| p["status"] == "identical");
    r.check("embedding_parity_m0", parity_ok, json!(parity_rows));

    // Tiled presentation: the tiles give the same pixels as one texture,
    // seams included, at integer and fractional scales (rendered by this
    // window's own GSK renderer).
    let seams = tile_seams(&b.window, &book)?;
    let seams_ok = !seams.is_empty() && seams.iter().all(|v| v["identical"] == true);
    r.check("tile_seams", seams_ok, json!(seams));

    // Frame time and latency over everything the main area drew.
    let c = a.counters();
    let frames: Vec<f64> = c.frame_micros.iter().map(|u| *u as f64 / 1000.).collect();
    let fm = [pct(&frames, 50.), pct(&frames, 95.), pct(&frames, 99.)];
    let fmax = frames.iter().copied().fold(0., f64::max);
    // Where the time goes: the CPU render (Skia raster + texture) of each frame.
    let renders: Vec<f64> = c.render_micros.iter().map(|u| *u as f64 / 1000.).collect();
    let waits: Vec<f64> = c
        .input_to_present_micros
        .iter()
        .map(|u| *u as f64 / 1000.)
        .collect();
    let (n, d) = c
        .tiles
        .iter()
        .fold((0, 0), |(n, d), t| (n + t.changed, d + t.total));
    let changed_fraction = (d > 0).then(|| n as f64 / d as f64);
    let tiled_renders = c.tiles.iter().filter(|t| t.tiled).count();
    r.check("frame_time", !frames.is_empty() && fm.iter().zip(FRAME_MS).all(|(v, b)| *v <= b),
        json!({"frames": frames.len(), "median": fm[0], "p95": fm[1], "p99": fm[2], "max": fmax, "budget": FRAME_MS,
            "render_ms": {"count": renders.len(), "median": pct(&renders, 50.), "p95": pct(&renders, 95.),
                "engine_render_rgba": stats(c.raster_micros.iter().map(|u| *u as f64 / 1000.)),
                "host_tile_diff_and_textures": stats(c.render_micros.iter().zip(&c.raster_micros).map(|(r, x)| r.saturating_sub(*x) as f64 / 1000.))},
            "tiles": {"tile_px": crate::tiles::TILE,
                "grid_tiles": c.tiles.last().map(|t| t.total),
                "changed_per_render": stats(c.tiles.iter().map(|t| t.changed as f64)),
                "changed_fraction_of_all": changed_fraction,
                "textures_per_render": stats(c.tiles.iter().map(|t| t.textures as f64)),
                "renders_presented_as_tiles": tiled_renders,
                "renders_presented_as_one_texture": c.tiles.len() - tiled_renders,
                "note": "each render compares the frame with the previous one tile by tile; only the changed tiles are made again (unchanged tiles keep their GdkTextures, which GSK does not upload again); a tile's one-colour parts are colour nodes, the rest textures"},
            "split_ms": {
                "stavro_own": stats(c.frame_own_micros.iter().map(|u| *u as f64 / 1000.)),
                "gtk_gsk": stats(c.frame_micros.iter().zip(&c.frame_own_micros).map(|(f, o)| f.saturating_sub(*o) as f64 / 1000.)),
                "note": "stavro_own: input handlers, frame(t), render into the RGBA buffer, the tile diff and the changed tiles' MemoryTextures; gtk_gsk: the rest of the clock frame (layout, snapshot, GSK renderer, swap)",
            },
            "definition": "M10: input handling plus the frame clock's before-paint through after-paint (frame(t), render, texture, GSK render and swap); the wait for the clock frame is in input_latency",
            "input_to_present_ms_info": {"count": waits.len(), "median": pct(&waits, 50.), "p95": pct(&waits, 95.)},
            "gsk_renderer": a.native().and_then(|n| n.renderer()).map(|r| r.type_().name().to_string()),
            "device_scale": a.device_scale(), "area_px": [a.width() * a.scale_factor(), a.height() * a.scale_factor()]}));
    let (first, steady) = first_and_steady(&c.latencies);
    let first_max = first.iter().copied().fold(0., f64::max);
    let steady_med = pct(&steady, 50.);
    r.check("input_latency", !first.is_empty() && !steady.is_empty() && first_max <= LATENCY_FIRST_MS && steady_med <= LATENCY_STEADY_MS,
        json!({"gestures": first.len(), "first_max": first_max, "first_median": pct(&first, 50.),
            "steady_median": steady_med, "steady_p95": pct(&steady, 95.), "steady_samples": steady.len(),
            "split_ms": latency_split(&c),
            "from_delivery_not_event_time": c.latency_from_delivery,
            "budget": {"first": LATENCY_FIRST_MS, "steady": LATENCY_STEADY_MS},
            "definition": "X server event time (CLOCK_MONOTONIC ms, XTEST injection) to the frame clock after-paint of the frame that shows it"}));

    // Judged; now what only explains a figure: the first create's "other",
    // and which gesture a slow first input was. None of this runs earlier.
    if let Some(d) = r.detail(name) {
        add_other(&mut d["split_ms"]);
    }
    let rows = first_samples(&c);
    let slowest = slowest_sample(&rows);
    println!("INFO input_latency first samples, ms: {}", json!(rows));
    if let Some(d) = r.detail("input_latency") {
        d["first_samples_ms"] = json!({"rows": rows, "slowest": slowest,
            "slowest_is_first_max": slowest == first_max,
            "note": "report only. frame_t is the rest of stavro_own, which has no clock reads of its own there; Stavro's handlers are timed together"});
    }

    // Lifecycle: 5 warm-up and 50 measured windows.
    lifecycle(app, b.window.upcast_ref(), r).await?;

    // Idle: 2 s with the window, menus, toolbar and access nodes attached.
    a.grab_focus();
    settle(&a).await;
    sleep(200).await;
    let c0 = a.counters();
    let paints = Rc::new(RefCell::new(0u32));
    let clock = b.window.frame_clock().ok_or("no frame clock")?;
    let pc = paints.clone();
    let hid = clock.connect_after_paint(move |_| *pc.borrow_mut() += 1);
    sleep(2000).await;
    clock.disconnect(hid);
    let c1 = a.counters();
    let (ticks, renders) = (c1.ticks - c0.ticks, c1.renders - c0.renders);
    r.check(
        "idle_two_seconds",
        ticks == 0 && renders == 0,
        json!({"area_ticks": ticks, "area_renders": renders,
        "window_paints": *paints.borrow(), "access_nodes": access::nodes_alive(), "budget": 0}),
    );
    // M11 budgets growth, not peak, for hosts; the M10 peak row (192 MB)
    // is the demo binary's. Reported for comparison, not judged.
    r.info("rss_mb", json!({"mb": rss_mb(), "m10_demo_peak_budget_mb": RSS_MB,
        "note": "GTK host process (GTK, GSK renderer, Mesa); M11-BUDGETS has no peak-RSS row for hosts"}));
    Ok(())
}

/// When a window and its area were asked for and how far they got.
pub struct Launch {
    /// Bundled fonts loaded by the process before the request (ms).
    pub fonts_ms: Option<f64>,
    pub asked: Instant,
    pub built: Instant,
    pub present_began: Instant,
    /// End of the window's realize (its GSK renderer realized).
    pub window_realized: Rc<Cell<Option<Instant>>>,
    pub present_returned: Instant,
}

/// Build a window with its area and present it, timing each step.
pub fn present_timed(
    app: &gtk::Application,
    fonts_ms: Option<f64>,
) -> Result<(Built, Launch), String> {
    let asked = Instant::now();
    let built = window::build(app)?;
    let built_at = Instant::now();
    let realized = Rc::new(Cell::new(None));
    let rc = realized.clone();
    built
        .window
        .connect_realize(move |_| rc.set(Some(Instant::now())));
    let present_began = Instant::now();
    built.window.present();
    Ok((
        built,
        Launch {
            fonts_ms,
            asked,
            built: built_at,
            present_began,
            window_realized: realized,
            present_returned: Instant::now(),
        },
    ))
}

impl Launch {
    fn at(&self, t: Option<Instant>) -> Option<f64> {
        t.map(|t| ms(t.saturating_duration_since(self.asked)))
    }

    /// Milestones from the request, ms.
    fn timeline(&self, c: &area::AreaCounters) -> Value {
        json!({
            "fonts_loaded_before_ms": self.fonts_ms,
            "area_constructed": self.at(c.created),
            "area_and_window_built": self.at(Some(self.built)),
            "present_called": self.at(Some(self.present_began)),
            "window_realized_gsk_renderer_ready": self.at(self.window_realized.get()),
            "area_realized": self.at(c.realized),
            "present_returned": self.at(Some(self.present_returned)),
            "first_clock_frame_began": self.at(c.first_clock_frame),
            "first_render_began": self.at(c.first_render.map(|r| r.0)),
            "first_render_ended": self.at(c.first_render.map(|r| r.1)),
            "first_after_paint": self.at(c.first_present),
        })
    }

    /// The create split into Stavro's own work and GTK/GSK, ms.
    fn split(&self, c: &area::AreaCounters) -> Value {
        let d = |a: Option<Instant>, b: Option<Instant>| {
            a.zip(b).map(|(a, b)| ms(b.saturating_duration_since(a)))
        };
        let realized = self.window_realized.get();
        let render = c.first_render.map(|r| ms(r.1 - r.0));
        let total = d(Some(self.asked), c.first_present);
        json!({
            "stavro_area_construct": d(Some(self.asked), c.created),
            "gtk_window_widgets": d(c.created, Some(self.built)),
            "window_realize_incl_gsk_renderer": d(Some(self.present_began), realized),
            "present_rest": d(realized.or(Some(self.present_began)), Some(self.present_returned)),
            "wait_for_first_clock_frame": d(Some(self.present_returned), c.first_clock_frame),
            "stavro_first_render_rgba_and_texture": render,
            "clock_frame_to_after_paint_minus_render": d(c.first_clock_frame, c.first_present).zip(render).map(|(f, r)| f - r),
            "total": total,
        })
    }
}

/// Close a window and wait for its area to be disposed. Returns the
/// close-to-disposed wall time.
async fn close(built: Built) -> Result<f64, String> {
    let window = built.window.clone();
    let area_weak = built.area.downgrade();
    drop(built);
    let before = area::widgets_alive();
    let t = Instant::now();
    window.close();
    drop(window);
    if area::widgets_alive() >= before {
        until(2000, || area::widgets_alive() < before).await;
    }
    let took = ms(t.elapsed());
    if area_weak.upgrade().is_some() || area::widgets_alive() >= before {
        return Err("closed window's area was not disposed".into());
    }
    Ok(took)
}

/// Memory sampling rule for `memory_growth`: both samples are taken in the
/// same state. GSK's GL driver (GTK 4.14) is shared by every window on the
/// display; a closed window's textures stay in it until a renderer on the
/// display has run two more frames (collected in begin_frame once unused for
/// two driver frames, deleted in after_frame). How much is still held right
/// after a close depends on how many frames the closed window ran after its
/// last texture change, about one frame's worth (2000x1200x4 at scale 2) one
/// way or the other. So before each sample the host's own window, which
/// stays open through the loop, presents three frames (no new window, no
/// texture upload, nothing timed), releasing what every closed window left.
async fn release_closed_windows_gsk_textures(host: &gtk::Window) -> bool {
    let Some(clock) = host.frame_clock() else {
        return false;
    };
    for _ in 0..3 {
        let n = clock.frame_counter();
        host.queue_draw();
        if !until(1000, || clock.frame_counter() > n).await {
            return false;
        }
    }
    true
}

async fn lifecycle(
    app: &gtk::Application,
    host: &gtk::Window,
    r: &mut Report,
) -> Result<(), String> {
    let base = (
        live(),
        area::widgets_alive(),
        access::nodes_alive(),
        window::windows().len(),
    );
    let mut create = Vec::new();
    let mut dispose = Vec::new();
    let mut core_dispose = Vec::new();
    let mut leaks = Vec::new();
    let mut rss_warm = None;
    let mut rss_trace = Vec::new();
    let mut released = true;
    let mut parts: Vec<[f64; 5]> = Vec::new();
    // The GTK rest split at the cycle's first clock frame (information).
    let mut rest_parts: Vec<[f64; 3]> = Vec::new();
    for i in 0..WARMUP + CYCLES {
        let (built, launch) = present_timed(app, None)?;
        let t = launch.asked;
        let a = built.area.clone();
        if !until(5000, || a.counters().first_present.is_some()).await {
            return Err(format!("cycle {i}: no first frame"));
        }
        let first = ms(a.counters().first_present.unwrap_or(t).duration_since(t));
        if i >= WARMUP {
            let c = a.counters();
            let realize = launch
                .window_realized
                .get()
                .map(|r| ms(r.saturating_duration_since(launch.present_began)))
                .unwrap_or(0.);
            let render = c.first_render.map(|r| ms(r.1 - r.0)).unwrap_or(0.);
            let build = ms(launch.built - launch.asked);
            let construct = c
                .created
                .map(|t| ms(t.saturating_duration_since(launch.asked)))
                .unwrap_or(0.);
            let after =
                |a: Instant, b: Option<Instant>| b.map(|b| ms(b.saturating_duration_since(a)));
            let realized = launch.window_realized.get().unwrap_or(launch.present_began);
            let clock = after(launch.present_returned, c.first_clock_frame).unwrap_or(0.);
            rest_parts.push([
                ms(launch.present_returned.saturating_duration_since(realized)),
                clock,
                first - ms(launch.present_returned - t) - clock - render,
            ]);
            parts.push([
                construct,
                build - construct,
                realize,
                render,
                first - build - realize - render,
            ]);
        }
        // One click and one key, rendered.
        let n = a.counters().presents;
        if let Some(p) = word_point(&a, "lamp") {
            a.send(Event::Click(p));
        }
        a.key("z", Modifiers::NONE);
        until(2000, || a.counters().presents > n && !a.ticking()).await;
        drop(a);
        let d = close(built).await?;
        if let Some(rep) = area::last_dispose() {
            if i >= WARMUP {
                core_dispose.push(ms(rep.took));
            }
        }
        let now_counts = (
            live(),
            area::widgets_alive(),
            access::nodes_alive(),
            window::windows().len(),
        );
        if now_counts != base {
            leaks.push(
                json!({"cycle": i, "live": counts(now_counts.0), "widgets": now_counts.1,
                "access_nodes": now_counts.2, "windows": now_counts.3}),
            );
        }
        if i >= WARMUP {
            create.push(first);
            dispose.push(d);
        }
        // Information only: the judged growth is still end minus warm-up.
        rss_trace.push(rss_mb().map(|m| (m * 100.).round() / 100.));
        if i + 1 == WARMUP {
            released &= release_closed_windows_gsk_textures(host).await;
            sleep(100).await;
            rss_warm = rss_mb();
        }
    }
    released &= release_closed_windows_gsk_textures(host).await;
    sleep(100).await;
    let rss_end = rss_mb();
    let growth = rss_end.zip(rss_warm).map(|(e, w)| e - w);
    let steps: Vec<[f64; 7]> = parts
        .iter()
        .zip(&rest_parts)
        .map(|(p, r)| [p[0], p[1], p[2], r[0], r[1], p[3], r[2]])
        .collect();
    let slowest = create.iter().copied().fold(0., f64::max);
    r.check("warm_create_to_first_frame", pct(&create, 50.) <= WARM_MEDIAN_MS && pct(&create, 95.) <= WARM_P95_MS,
        json!({"cycles": create.len(), "median": pct(&create, 50.), "p95": pct(&create, 95.),
            "max": create.iter().copied().fold(0., f64::max), "budget": [WARM_MEDIAN_MS, WARM_P95_MS],
            "definition": "a new window with its area: window::build to the after-paint of the area's first frame",
            "split_ms": {
                "stavro_area_construct": stats(parts.iter().map(|p| p[0])),
                "gtk_window_widgets": stats(parts.iter().map(|p| p[1])),
                "window_realize_incl_gsk_renderer": stats(parts.iter().map(|p| p[2])),
                "stavro_first_render_rgba_and_texture": stats(parts.iter().map(|p| p[3])),
                "rest_gtk_present_layout_gsk": stats(parts.iter().map(|p| p[4])),
                "rest_detail": {
                    "present_after_realize": stats(rest_parts.iter().map(|p| p[0])),
                    "wait_for_first_clock_frame": stats(rest_parts.iter().map(|p| p[1])),
                    "clock_frame_to_after_paint_minus_render": stats(rest_parts.iter().map(|p| p[2])),
                },
            },
            // Each is one cycle (nearest rank), so its steps and "other"
            // add up to its time; medians of steps would not.
            "cycles_by_step_ms": {
                "median": cycle_split(&create, &steps, pct(&create, 50.)),
                "p95": cycle_split(&create, &steps, pct(&create, 95.)),
                "slowest": cycle_split(&create, &steps, slowest),
            }}));
    r.check("dispose", pct(&dispose, 50.) <= DISPOSE_MEDIAN_MS && pct(&dispose, 95.) <= DISPOSE_P95_MS,
        json!({"median": pct(&dispose, 50.), "p95": pct(&dispose, 95.), "max": dispose.iter().copied().fold(0., f64::max),
            "core_dispose_median": pct(&core_dispose, 50.), "budget": [DISPOSE_MEDIAN_MS, DISPOSE_P95_MS],
            "definition": "window.close() to the area widget finalized and ChartArea::dispose returned"}));
    r.check("live_back_to_baseline_after_every_dispose", leaks.is_empty(), json!({
        "baseline": {"live": counts(base.0), "widgets": base.1, "access_nodes": base.2, "windows": base.3},
        "cycles": WARMUP + CYCLES, "mismatches": leaks}));
    r.check("memory_growth", released && growth.is_some_and(|g| g <= GROWTH_MB),
        json!({"rss_after_warmup_mb": rss_warm, "rss_end_mb": rss_end, "growth_mb": growth, "budget_mb": GROWTH_MB,
            "rss_after_each_dispose_mb": rss_trace,
            "sampling": "both samples after the same step: the cycle's dispose, then three frames of the host's own open window so GSK's shared GL driver frees every closed window's textures, then 100 ms",
            "host_frames_before_each_sample": released,
            "note": "rss_after_each_dispose_mb is information only (sampled right after each close, without the 100 ms settle); it shows whether a growth is a steady climb or one buffer live at one sample and not the other"}));
    Ok(())
}

/// The area in its own window at each M0 width, zoom and scale, driven
/// through the M0 steps and compared op for op with the reference.
async fn embedding_parity(
    app: &gtk::Application,
    book: &stavro_graphics_skia::FontBook,
    device: f64,
) -> Result<Vec<Value>, String> {
    let mut rows = Vec::new();
    for (name, page, lyric) in parity::WIDTHS {
        for zoom in parity::ZOOMS {
            for scale in parity::SCALES {
                let want = parity::reference(book, page, lyric, zoom)?;
                let w = parity::area_width(page);
                let window = gtk::ApplicationWindow::builder()
                    .application(app)
                    .title(window::TITLE)
                    .default_width(w as i32)
                    .default_height(600)
                    .build();
                let area = StavroArea::with_layout(parity::layout(page, lyric))?;
                area.set_hexpand(false);
                area.set_vexpand(false);
                area.set_size_request(w as i32, 600);
                window.set_child(Some(&area));
                window.present();
                let ok = until(5000, || area.counters().first_present.is_some()).await;
                settle(&area).await;
                let size = area.with_core(|c| c.size());
                let applied = if area.device_scale() == scale {
                    "device"
                } else {
                    "set_scale"
                };
                let got = area.with_core(|c| {
                    if c.scale() != scale {
                        c.set_scale(scale);
                    }
                    parity::drive(c, zoom, now() + Duration::from_millis(1))
                });
                let row = match got {
                    Some(Ok(ops)) if ok && size.is_some_and(|s| s.0 == w) => {
                        let diff = parity::first_difference(&ops, &want);
                        json!({"width": name, "page": page, "lyric": lyric, "zoom": if zoom {1.25} else {1.}, "scale": scale,
                            "scale_from": applied, "area_size": size.map(|s| [s.0, s.1]), "ops": ops.len(),
                            "status": if diff.is_none() {"identical"} else {"different"}, "difference": diff})
                    }
                    other => json!({"width": name, "zoom": zoom, "scale": scale, "status": "error",
                        "detail": format!("presented={ok} size={size:?} result={:?}", other.map(|r| r.map(|o| o.len())))}),
                };
                rows.push(row);
                window.close();
                drop(area);
                sleep(20).await;
            }
        }
    }
    let _ = device;
    Ok(rows)
}

/// Render `tiles` with `renderer` as the area would be drawn at device
/// `scale` with its origin `origin` logical units into the surface, and
/// read back the device pixels of the area.
fn render_tiles(
    renderer: &gtk::gsk::Renderer,
    tiles: &crate::tiles::Tiles,
    size: (f64, f64),
    scale: f64,
    origin: (f64, f64),
) -> Result<Vec<u8>, String> {
    use gtk::graphene;
    let snap = gtk::Snapshot::new();
    snap.scale(scale as f32, scale as f32);
    snap.translate(&graphene::Point::new(origin.0 as f32, origin.1 as f32));
    tiles.append(&snap, size.0, size.1);
    let node = snap.to_node().ok_or("no render node")?;
    let (x, y) = (origin.0 * scale, origin.1 * scale);
    let (w, h) = (size.0 * scale, size.1 * scale);
    let t = renderer.render_texture(
        node,
        Some(&graphene::Rect::new(x as f32, y as f32, w as f32, h as f32)),
    );
    let (tw, th) = (t.width() as usize, t.height() as usize);
    let mut px = vec![0u8; tw * th * 4];
    t.download(&mut px, tw * 4);
    Ok(px)
}

/// The tiled frame against the same frame as one texture, through the GSK
/// renderer, at integer and fractional scales: a fresh area, a click on a
/// word (a small change: presented as tiles) and a zoom.
fn tile_seams(
    window: &gtk::ApplicationWindow,
    book: &stavro_graphics_skia::FontBook,
) -> Result<Vec<Value>, String> {
    use crate::tiles::{self, Tiles};
    let renderer = window.renderer().ok_or("window has no renderer")?;
    let renderer_name = renderer.type_().name().to_string();
    // Below a header bar: a whole device pixel at each of these scales.
    let origin = (0., 48.);
    let mut rows = Vec::new();
    // 1001×601 at 1.25 is not 1:1 (its pixel size is rounded up), so it
    // keeps one texture.
    for (scale, size) in [
        (1., (1000., 600.)),
        (1.25, (1000., 600.)),
        (1.25, (1001., 601.)),
        (1.5, (1000., 600.)),
        (2., (1000., 600.)),
    ] {
        let mut core = ChartArea::new(size, scale, book.clone()).map_err(|e| e.to_string())?;
        let mut tiled = Tiles::default();
        for step in ["fresh", "click_word", "zoom_125"] {
            let t0 = now() + Duration::from_millis(1);
            match step {
                "click_word" => {
                    parity::drive(&mut core, false, t0)?;
                }
                "zoom_125" => {
                    core.command(Command::Zoom125, t0);
                    core.frame(t0 + Duration::from_millis(400));
                }
                _ => {}
            }
            let f = core.render_rgba()?;
            let exact = tiles::one_to_one(f.width, f.height, size.0, size.1, scale, origin);
            let update = tiled.update(f.data, f.width, f.height, !exact);
            let mut whole = Tiles::default();
            whole.update(f.data, f.width, f.height, true);
            let a = render_tiles(&renderer, &tiled, size, scale, origin)?;
            let b = render_tiles(&renderer, &whole, size, scale, origin)?;
            let differing = a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p != q).count();
            rows.push(json!({"scale": scale, "size": [size.0, size.1], "step": step, "frame_px": [f.width, f.height],
                "one_to_one": exact, "tiles_changed": update.changed, "tiles": update.total,
                "textures_made": update.textures, "presented_as_tiles": update.tiled,
                "pixels": a.len() / 4, "differing_pixels": differing,
                "identical": a.len() == b.len() && differing == 0, "renderer": renderer_name}));
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cycles_steps_and_other_add_up_to_its_time() {
        let steps = [[1., 2., 3., 4., 5., 6., 7.], [2.; 7]];
        let creates = [28.5, 15.];
        let sum = |v: &Value| {
            let row = v.as_object().unwrap();
            let parts = row.iter().filter(|(n, _)| *n != "total");
            parts.filter_map(|(_, v)| v.as_f64()).sum::<f64>()
        };
        let mut row = cycle_split(&creates, &steps, 28.5);
        assert_eq!(row["other"], json!(0.5));
        assert_eq!(row["gtk_window_widgets"], json!(2.));
        assert!((sum(&row) - 28.5).abs() < 1e-9, "{row}");
        // Negative controls: a lost step no longer adds up, overlapping
        // steps leave less than nothing, and no such cycle gives no row.
        row["gtk_window_widgets"] = json!(0.);
        assert!((sum(&row) - 28.5).abs() > 1.);
        assert!(other(10., &[6., 6.]) < 0.);
        assert!(cycle_split(&creates, &steps, 99.).is_null());
    }

    #[test]
    fn other_completes_the_first_creates_split() {
        let mut split = json!({"a": 2., "b": null, "c": 3.5, "total": 7.});
        add_other(&mut split);
        assert_eq!(split["other"], json!(1.5));
        // Negative control: a create that never presented has no total.
        let mut split = json!({"a": 2., "total": null});
        add_other(&mut split);
        assert!(split["other"].is_null());
    }

    #[test]
    fn the_slowest_first_sample_is_the_judged_maximum() {
        let mut c = area::AreaCounters {
            render_micros: vec![900, 1_500, 700, 800],
            raster_micros: vec![600, 1_100, 500, 650],
            ..Default::default()
        };
        let sample = |total_us, renders| area::InputSample {
            total_us,
            work_us: 9_000,
            own_us: 4_000,
            handlers_us: 1_200,
            renders,
        };
        c.first_inputs[1].name = "wheel down";
        c.first_inputs[2].name = "click on lamp";
        c.close_input(0, sample(12_000, (0, 1)));
        c.close_input(1, sample(133_509, (1, 3)));
        // Steady samples are slower than some firsts, and not first ones.
        c.close_input(1, sample(200_000, (3, 4)));
        c.close_input(2, sample(10_164, (3, 4)));

        let judged = |c: &area::AreaCounters| {
            let (first, steady) = first_and_steady(&c.latencies);
            assert_eq!((first.len(), steady.len()), (3, 1));
            first.into_iter().fold(0., f64::max)
        };
        let rows = first_samples(&c);
        assert_eq!(rows.len(), 3);
        assert_eq!(slowest_sample(&rows), judged(&c));
        assert_eq!(rows[0]["gesture"], "before the first marked gesture");
        assert_eq!(rows[1]["gesture"], "wheel down");
        assert_eq!(rows[1]["total"], json!(133.509));
        assert_eq!(rows[1]["own_parts"]["engine_render_rgba"], json!(1.6));
        assert_eq!(rows[1]["own_parts"]["tile_diff_and_textures"], json!(0.6));
        assert_eq!(rows[1]["own_parts"]["frame_t"], json!(0.6));
        for r in &rows {
            let v = |v: &Value| v.as_f64().unwrap();
            let own: f64 = r["own_parts"].as_object().unwrap().values().map(v).sum();
            assert!((own - v(&r["stavro_own"])).abs() < 1e-9, "{r}");
            let whole = own + v(&r["gtk_gsk_in_frame"]) + v(&r["delivery_and_clock_wait"]);
            assert!((whole - v(&r["total"])).abs() < 1e-9, "{r}");
        }

        // Negative controls: a slow sample that is lost, or changed, no
        // longer gives the judged maximum.
        let mut lost = c.clone();
        lost.first_inputs[1].sample = None;
        assert_ne!(slowest_sample(&first_samples(&lost)), judged(&lost));
        let mut changed = c.clone();
        changed.first_inputs[1].sample = Some(sample(133_508, (1, 3)));
        assert_ne!(slowest_sample(&first_samples(&changed)), judged(&changed));
    }
}
