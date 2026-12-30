//! Replayable input: one text line per input, in arrival order, each with
//! its own time in milliseconds. The web page sends these lines live; the
//! native hosts can record them (`--record`) and every target replays the
//! fixtures in `assets/replay/` through the same [apply].
//!
//! ```text
//! resize <w> <h> <dpr>
//! click <x> <y> <ms>
//! key <key> <ms>
//! mkey <key> <mods> <ms>
//! zoom <x> <y> <factor> <ms>
//! pan <dx> <dy> <ms>
//! scroll <dx> <dy> <ms>
//! panend <vx> <vy> <ms>
//! pointer <id> <mouse|touch|pen> <down|move|up|cancel> <x> <y> <ms> [p=<0..1>] [tilt=<alt>,<az>] [eraser] [mods=<mods>]
//! predict <id> <ms> <x>,<y> ...
//! preedit <ms> <from>,<to>|- <JSON string>
//! commit <ms> <from>,<to>|- <JSON string>
//! finish <ms>
//! select <ms> <anchor>,<caret>
//! blur <ms>
//! control <tool name|color r,g,b|width w|smooth on/off|undo|redo|clear> <ms>
//! frame <ms>
//! ```
//!
//! Coordinates are view units (CSS pixels, logical points). `pointer` lines
//! received between two frames keep their order: they are the coalesced
//! samples. `preedit`, `commit`, `finish` and `select` are the input method's
//! [TextEdit]s, with UTF-8 byte offsets (`-` for none).
//! `blur` is focus loss: it cancels every captured contact and finishes an
//! open composition.
//! `frame` is one display frame at that time; a replay without any `frame`
//! line never animates, and a host replaying lines live ignores `frame`
//! lines and runs its own display clock instead. `<mods>` is any of `s`
//! (Shift), `a` (Alt) and `c` (the platform's command key: Ctrl, or Cmd on
//! Apple), for example `sc`; `mkey` is [Event::ModifiedKey]. A key name
//! is one word: a space is `Space`.

use crate::chart::FixtureChart;
use crate::ink::{Control, Tool};
use crate::pointers::PointerRouter;
use stavro_application::{
    dispatch, Event, Modifiers, PointerId, PointerKind, PointerPhase, PointerSample, Reply,
    TextEdit, Tilt,
};
use stavro_graphics::Point;
use std::fmt;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Resize { width: f64, height: f64, dpr: f64 },
    Click(Point, f64),
    Key(String, f64),
    ModifiedKey(String, Modifiers, f64),
    Zoom(Point, f64, f64),
    Pan(Point, f64),
    Scroll(Point, f64),
    PanEnd(Point, f64),
    Pointer(PointerSample, f64),
    Predict(PointerId, Vec<Point>, f64),
    Text(OwnedEdit, f64),
    Blur(f64),
    Control(Control, f64),
    Frame(f64),
}

/// Byte offsets into the text, `-` in a line when absent.
pub type TextRange = Option<(usize, usize)>;

/// A [TextEdit] that owns its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnedEdit {
    Preedit(String, TextRange),
    Commit(String, TextRange),
    Finish,
    Select(usize, usize),
}

impl From<TextEdit<'_>> for OwnedEdit {
    fn from(edit: TextEdit<'_>) -> Self {
        match edit {
            TextEdit::Preedit { text, cursor } => OwnedEdit::Preedit(text.to_owned(), cursor),
            TextEdit::Commit { text, replace } => OwnedEdit::Commit(text.to_owned(), replace),
            TextEdit::Finish => OwnedEdit::Finish,
            TextEdit::Select { anchor, caret } => OwnedEdit::Select(anchor, caret),
        }
    }
}

impl OwnedEdit {
    pub fn borrow(&self) -> TextEdit<'_> {
        match self {
            OwnedEdit::Preedit(text, cursor) => TextEdit::Preedit {
                text,
                cursor: *cursor,
            },
            OwnedEdit::Commit(text, replace) => TextEdit::Commit {
                text,
                replace: *replace,
            },
            OwnedEdit::Finish => TextEdit::Finish,
            OwnedEdit::Select(anchor, caret) => TextEdit::Select {
                anchor: *anchor,
                caret: *caret,
            },
        }
    }
}

/// `<a>,<b>` in bytes, or `-`.
fn offsets(field: &str, line: &str) -> Result<TextRange, String> {
    if field == "-" {
        return Ok(None);
    }
    field
        .split_once(',')
        .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
        .map(Some)
        .ok_or_else(|| format!("{line:?}: expected byte offsets a,b in {field:?}"))
}

/// The fields after `preedit` or `commit`: time, offsets, JSON string.
fn text_fields(line: &str) -> Result<(f64, TextRange, String), String> {
    let mut it = line.trim().splitn(4, char::is_whitespace).skip(1);
    let mut next = || it.next().ok_or_else(|| format!("{line:?}: missing field"));
    let ms = finite(next()?, line)?;
    let at = offsets(next()?, line)?;
    let text = serde_json::from_str(next()?).map_err(|e| format!("{line:?}: bad text: {e}"))?;
    Ok((ms, at, text))
}

/// `s`, `a` and `c` for Shift, Alt and the command key.
pub fn mods_name(m: Modifiers) -> String {
    let mut s = String::new();
    for (on, c) in [(m.shift, 's'), (m.alt, 'a'), (m.command, 'c')] {
        if on {
            s.push(c);
        }
    }
    s
}

fn parse_mods(text: &str, line: &str) -> Result<Modifiers, String> {
    let mut m = Modifiers::NONE;
    for c in text.chars() {
        match c {
            's' => m.shift = true,
            'a' => m.alt = true,
            'c' => m.command = true,
            _ => return Err(format!("{line:?}: unknown modifier {c:?}")),
        }
    }
    if m.any() {
        Ok(m)
    } else {
        Err(format!("{line:?}: no modifier"))
    }
}

/// A key name as a line field: the space key is `Space`.
pub fn key_field(key: &str) -> &str {
    if key == " " {
        "Space"
    } else {
        key
    }
}

fn key_from_field(field: &str) -> String {
    if field == "Space" {
        " ".into()
    } else {
        field.into()
    }
}

fn kind_name(k: PointerKind) -> &'static str {
    match k {
        PointerKind::Mouse => "mouse",
        PointerKind::Touch => "touch",
        PointerKind::Pen => "pen",
    }
}

fn phase_name(p: PointerPhase) -> &'static str {
    match p {
        PointerPhase::Down => "down",
        PointerPhase::Move => "move",
        PointerPhase::Up => "up",
        PointerPhase::Cancel => "cancel",
    }
}

fn finite(s: &str, line: &str) -> Result<f64, String> {
    let v: f64 = s
        .parse()
        .map_err(|_| format!("{line:?}: bad number {s:?}"))?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("{line:?}: non-finite {s:?}"))
    }
}

fn pair(s: &str, line: &str) -> Result<(f64, f64), String> {
    let (a, b) = s
        .split_once(',')
        .ok_or_else(|| format!("{line:?}: expected a,b in {s:?}"))?;
    Ok((finite(a, line)?, finite(b, line)?))
}

impl Line {
    pub fn parse(line: &str) -> Result<Self, String> {
        let mut it = line.split_whitespace();
        let kind = it.next().ok_or("empty input line")?;
        let rest: Vec<&str> = it.collect();
        let num = |i: usize| -> Result<f64, String> {
            finite(
                rest.get(i)
                    .ok_or_else(|| format!("{line:?}: missing field"))?,
                line,
            )
        };
        let arity = |n: usize| {
            if rest.len() == n {
                Ok(())
            } else {
                Err(format!("{line:?}: expected {n} fields"))
            }
        };
        match kind {
            "resize" => arity(3).and_then(|()| {
                Ok(Line::Resize {
                    width: num(0)?,
                    height: num(1)?,
                    dpr: num(2)?,
                })
            }),
            "click" => arity(3).and_then(|()| Ok(Line::Click(Point(num(0)?, num(1)?), num(2)?))),
            "key" => arity(2).and_then(|()| Ok(Line::Key(key_from_field(rest[0]), num(1)?))),
            "mkey" => arity(3).and_then(|()| {
                Ok(Line::ModifiedKey(
                    key_from_field(rest[0]),
                    parse_mods(rest[1], line)?,
                    num(2)?,
                ))
            }),
            "zoom" => {
                arity(4).and_then(|()| Ok(Line::Zoom(Point(num(0)?, num(1)?), num(2)?, num(3)?)))
            }
            "pan" => arity(3).and_then(|()| Ok(Line::Pan(Point(num(0)?, num(1)?), num(2)?))),
            "scroll" => arity(3).and_then(|()| Ok(Line::Scroll(Point(num(0)?, num(1)?), num(2)?))),
            "panend" => arity(3).and_then(|()| Ok(Line::PanEnd(Point(num(0)?, num(1)?), num(2)?))),
            "preedit" => {
                let (ms, cursor, text) = text_fields(line)?;
                Ok(Line::Text(OwnedEdit::Preedit(text, cursor), ms))
            }
            "commit" => {
                let (ms, replace, text) = text_fields(line)?;
                Ok(Line::Text(OwnedEdit::Commit(text, replace), ms))
            }
            "finish" => arity(1).and_then(|()| Ok(Line::Text(OwnedEdit::Finish, num(0)?))),
            "select" => arity(2).and_then(|()| {
                let (a, c) = offsets(rest[1], line)?
                    .ok_or_else(|| format!("{line:?}: expected anchor,caret"))?;
                Ok(Line::Text(OwnedEdit::Select(a, c), num(0)?))
            }),
            "blur" => arity(1).and_then(|()| Ok(Line::Blur(num(0)?))),
            "frame" => arity(1).and_then(|()| Ok(Line::Frame(num(0)?))),
            "pointer" => {
                if rest.len() < 6 {
                    return Err(format!("{line:?}: expected at least 6 fields"));
                }
                let id: u64 = rest[0]
                    .parse()
                    .map_err(|_| format!("{line:?}: bad pointer id"))?;
                let kind = match rest[1] {
                    "mouse" => PointerKind::Mouse,
                    "touch" => PointerKind::Touch,
                    "pen" => PointerKind::Pen,
                    k => return Err(format!("{line:?}: unknown device {k:?}")),
                };
                let phase = match rest[2] {
                    "down" => PointerPhase::Down,
                    "move" => PointerPhase::Move,
                    "up" => PointerPhase::Up,
                    "cancel" => PointerPhase::Cancel,
                    p => return Err(format!("{line:?}: unknown phase {p:?}")),
                };
                let mut s = PointerSample::new(PointerId(id), kind, phase, Point(num(3)?, num(4)?));
                let ms = num(5)?;
                for opt in &rest[6..] {
                    if let Some(p) = opt.strip_prefix("p=") {
                        s.pressure = Some(finite(p, line)?);
                    } else if let Some(t) = opt.strip_prefix("tilt=") {
                        let (altitude, azimuth) = pair(t, line)?;
                        s.tilt = Some(Tilt { altitude, azimuth });
                    } else if *opt == "eraser" {
                        s.eraser = true;
                    } else if let Some(m) = opt.strip_prefix("mods=") {
                        s.modifiers = parse_mods(m, line)?;
                    } else {
                        return Err(format!("{line:?}: unknown option {opt:?}"));
                    }
                }
                Ok(Line::Pointer(s, ms))
            }
            "predict" => {
                if rest.len() < 2 {
                    return Err(format!("{line:?}: expected id and time"));
                }
                let id: u64 = rest[0]
                    .parse()
                    .map_err(|_| format!("{line:?}: bad pointer id"))?;
                let points = rest[2..]
                    .iter()
                    .map(|p| pair(p, line).map(|(x, y)| Point(x, y)))
                    .collect::<Result<_, _>>()?;
                Ok(Line::Predict(PointerId(id), points, num(1)?))
            }
            "control" => {
                let ms = rest
                    .last()
                    .ok_or_else(|| format!("{line:?}: missing time"))?;
                let ms = finite(ms, line)?;
                let args = &rest[..rest.len() - 1];
                let c = match args {
                    ["undo"] => Control::Undo,
                    ["redo"] => Control::Redo,
                    ["clear"] => Control::Clear,
                    ["smooth", "on"] => Control::Smoothing(true),
                    ["smooth", "off"] => Control::Smoothing(false),
                    ["width", w] => Control::Width(finite(w, line)?),
                    ["color", c] => {
                        let parts: Vec<&str> = c.split(',').collect();
                        let [r, g, b] = parts[..] else {
                            return Err(format!("{line:?}: colour is r,g,b"));
                        };
                        let byte = |s: &str| {
                            s.parse::<u8>()
                                .map_err(|_| format!("{line:?}: bad colour {s:?}"))
                        };
                        Control::Color([byte(r)?, byte(g)?, byte(b)?, 255])
                    }
                    [t] => Control::Tool(
                        Tool::parse(t).ok_or_else(|| format!("{line:?}: unknown control"))?,
                    ),
                    _ => return Err(format!("{line:?}: unknown control")),
                };
                Ok(Line::Control(c, ms))
            }
            other => Err(format!("unknown input {other:?}")),
        }
    }

    /// The line's time in milliseconds (`resize` has none).
    pub fn ms(&self) -> Option<f64> {
        match self {
            Line::Resize { .. } => None,
            Line::Click(_, ms)
            | Line::Key(_, ms)
            | Line::ModifiedKey(_, _, ms)
            | Line::Zoom(_, _, ms)
            | Line::Pan(_, ms)
            | Line::Scroll(_, ms)
            | Line::PanEnd(_, ms)
            | Line::Pointer(_, ms)
            | Line::Predict(_, _, ms)
            | Line::Text(_, ms)
            | Line::Blur(ms)
            | Line::Frame(ms)
            | Line::Control(_, ms) => Some(*ms),
        }
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Line::Resize { width, height, dpr } => write!(f, "resize {width} {height} {dpr}"),
            Line::Click(p, ms) => write!(f, "click {} {} {ms}", p.0, p.1),
            Line::Key(k, ms) => write!(f, "key {} {ms}", key_field(k)),
            Line::ModifiedKey(k, m, ms) => {
                write!(f, "mkey {} {} {ms}", key_field(k), mods_name(*m))
            }
            Line::Zoom(p, k, ms) => write!(f, "zoom {} {} {k} {ms}", p.0, p.1),
            Line::Pan(d, ms) => write!(f, "pan {} {} {ms}", d.0, d.1),
            Line::Scroll(d, ms) => write!(f, "scroll {} {} {ms}", d.0, d.1),
            Line::PanEnd(v, ms) => write!(f, "panend {} {} {ms}", v.0, v.1),
            Line::Text(edit, ms) => {
                let (kind, at, text) = match edit {
                    OwnedEdit::Preedit(text, at) => ("preedit", at, text),
                    OwnedEdit::Commit(text, at) => ("commit", at, text),
                    OwnedEdit::Finish => return write!(f, "finish {ms}"),
                    OwnedEdit::Select(a, c) => return write!(f, "select {ms} {a},{c}"),
                };
                let text = serde_json::Value::from(text.as_str());
                match at {
                    Some((a, b)) => write!(f, "{kind} {ms} {a},{b} {text}"),
                    None => write!(f, "{kind} {ms} - {text}"),
                }
            }
            Line::Blur(ms) => write!(f, "blur {ms}"),
            Line::Frame(ms) => write!(f, "frame {ms}"),
            Line::Pointer(s, ms) => {
                write!(
                    f,
                    "pointer {} {} {} {} {} {ms}",
                    s.id.0,
                    kind_name(s.kind),
                    phase_name(s.phase),
                    s.at.0,
                    s.at.1
                )?;
                if let Some(p) = s.pressure {
                    write!(f, " p={p}")?;
                }
                if let Some(t) = s.tilt {
                    write!(f, " tilt={},{}", t.altitude, t.azimuth)?;
                }
                if s.eraser {
                    write!(f, " eraser")?;
                }
                if s.modifiers.any() {
                    write!(f, " mods={}", mods_name(s.modifiers))?;
                }
                Ok(())
            }
            Line::Predict(id, pts, ms) => {
                write!(f, "predict {} {ms}", id.0)?;
                for p in pts {
                    write!(f, " {},{}", p.0, p.1)?;
                }
                Ok(())
            }
            Line::Control(c, ms) => {
                match c {
                    Control::Tool(t) => write!(f, "control {}", t.name())?,
                    Control::Color([r, g, b, _]) => write!(f, "control color {r},{g},{b}")?,
                    Control::Width(w) => write!(f, "control width {w}")?,
                    Control::Smoothing(on) => {
                        write!(f, "control smooth {}", if *on { "on" } else { "off" })?
                    }
                    Control::Undo => write!(f, "control undo")?,
                    Control::Redo => write!(f, "control redo")?,
                    Control::Clear => write!(f, "control clear")?,
                }
                write!(f, " {ms}")
            }
        }
    }
}

/// A line's time: whole nanoseconds, rounded, so `50` is exactly 50 ms on
/// every target (no binary-fraction truncation).
pub fn time(ms: f64) -> Duration {
    Duration::from_nanos((ms.max(0.) * 1e6).round() as u64)
}

/// Apply one line (other than `resize`, which is the host's) to the chart.
pub fn apply(chart: &mut FixtureChart, router: &mut PointerRouter, line: &Line) -> Reply {
    match line {
        Line::Resize { .. } => Reply::default(),
        Line::Click(at, ms) => dispatch(chart, Event::Click(*at), time(*ms)),
        Line::Key(k, ms) => dispatch(chart, Event::Key(k), time(*ms)),
        Line::ModifiedKey(k, m, ms) => dispatch(
            chart,
            Event::ModifiedKey {
                key: k,
                modifiers: *m,
            },
            time(*ms),
        ),
        Line::Zoom(anchor, factor, ms) => dispatch(
            chart,
            Event::Zoom {
                anchor: *anchor,
                factor: *factor,
            },
            time(*ms),
        ),
        Line::Pan(delta, ms) => dispatch(chart, Event::Pan { delta: *delta }, time(*ms)),
        Line::Scroll(delta, ms) => dispatch(chart, Event::Scroll { delta: *delta }, time(*ms)),
        Line::PanEnd(velocity, ms) => dispatch(
            chart,
            Event::PanEnd {
                velocity: *velocity,
            },
            time(*ms),
        ),
        Line::Pointer(s, ms) => router.route(chart, *s, time(*ms)),
        Line::Predict(id, pts, ms) => {
            if router.is_claimed(*id) {
                dispatch(
                    chart,
                    Event::Predicted {
                        id: *id,
                        points: pts,
                    },
                    time(*ms),
                )
            } else {
                Reply::default()
            }
        }
        Line::Text(edit, ms) => dispatch(chart, Event::Text(edit.borrow()), time(*ms)),
        Line::Blur(ms) => {
            let finished = dispatch(chart, Event::Text(TextEdit::Finish), time(*ms));
            router.cancel_all(chart, time(*ms)).merge(finished)
        }
        Line::Control(c, _) => chart.control(*c),
        Line::Frame(ms) => dispatch(chart, Event::Frame, time(*ms)),
    }
}

/// Parse a whole replay file: blank lines and `#` comments are skipped.
pub fn parse_script(text: &str) -> Result<Vec<Line>, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(Line::parse)
        .collect()
}

/// Round to 1/1000 so every target prints the same digits.
fn r3(v: f64) -> f64 {
    (v * 1000.).round() / 1000.
}

/// The ink after a replay, in page units: what every target compares
/// against the fixture's expected file (`assets/replay/*.ink.json`).
pub fn ink_summary(chart: &FixtureChart) -> serde_json::Value {
    let ink = chart.ink();
    let strokes: Vec<serde_json::Value> = ink
        .strokes()
        .iter()
        .map(|s| {
            let speed = s
                .points
                .iter()
                .map(|p| p.velocity.0.hypot(p.velocity.1))
                .fold(0., f64::max);
            serde_json::json!({
                "kind": format!("{:?}", s.kind),
                "device": format!("{:?}", s.device),
                "color": s.color,
                "width": r3(s.width),
                "max_speed": speed.round(),
                "points": s.points.iter().map(|p| {
                    let mut v = vec![r3(p.at.0), r3(p.at.1)];
                    if let Some(pr) = p.pressure {
                        v.push(r3(pr));
                    }
                    v
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    let t = chart.transform();
    let mut summary = serde_json::json!({
        "tool": ink.tool.name(),
        "smoothing": ink.smoothing,
        "open": ink.open_stroke().is_some(),
        "zoom": r3(t.scale),
        "can_undo": ink.can_undo(),
        "can_redo": ink.can_redo(),
        "strokes": strokes,
    });
    // The M2 motion tile, once a replay has shown it (the ink fixtures
    // never do, so their expected files are unchanged).
    if chart.motion().visible() {
        summary["motion"] = motion_summary(chart.motion());
    }
    // The M3 viewport, once a replay has navigated it with eased or
    // inertial input (Z and pan alone keep the older files unchanged).
    if chart.navigated() {
        summary["viewport"] = viewport_summary(chart);
    }
    summary
}

/// The viewport after a replay: the transform at the last applied time,
/// where it is heading and how many navigations started, finished and
/// were cancelled.
pub fn viewport_summary(chart: &FixtureChart) -> serde_json::Value {
    let v = chart.viewport();
    let (t, to) = (v.transform(), v.target());
    let n = chart.nav_counts();
    serde_json::json!({
        "scale": r6(t.scale),
        "offset": [r3(t.offset.0), r3(t.offset.1)],
        "target_scale": r6(to.scale),
        "target_offset": [r3(to.offset.0), r3(to.offset.1)],
        "settled": v.is_settled(),
        "selected": chart.selected_word().map(|w| w.text.clone()),
        "eased": chart.nav_eased(),
        "started": n.started,
        "finished": n.finished,
        "cancelled": n.cancelled,
    })
}

fn r6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// The motion tile's state in page units: what the motion fixture compares.
pub fn motion_summary(m: &crate::motion::Motion) -> serde_json::Value {
    let p = m.position();
    let s = m.settled_position();
    let c = m.completions();
    serde_json::json!({
        "position": [r3(p.0 - m.home().0), r3(p.1 - m.home().1)],
        "settled": [r3(s.0 - m.home().0), r3(s.1 - m.home().1)],
        "scale": r3(m.scale()),
        "opacity": r3(m.opacity()),
        "color": m.color().map(r3),
        "active": m.active(),
        "capacity": m.capacity(),
        "dragging": m.dragging(),
        "release": format!("{:?}", m.release),
        "started": m.started(),
        "finished": c.finished,
        "returned": c.returned,
        "cancelled": c.cancelled,
        "last_end_ms": m.last_end().map(|t| t.as_nanos() as f64 / 1e6),
    })
}

/// The view every fixture is written for: 816 x 640 view units showing
/// the chart laid out 768 wide (the iPad portrait page) at 100%.
pub const VIEW: (f64, f64) = (816., 640.);
pub const PAGE_WIDTH: f64 = crate::chart::IPAD_PORTRAIT.1;
pub const LYRIC_SIZE: f64 = 16.;

/// The bundled fixtures: name, script, expected ink. Embedded so a packaged
/// app can check them with no files beside it.
pub const FIXTURES: [(&str, &str, &str); 5] = [
    (
        "pen",
        include_str!("../../assets/replay/pen.txt"),
        include_str!("../../assets/replay/pen.ink.json"),
    ),
    (
        "mouse",
        include_str!("../../assets/replay/mouse.txt"),
        include_str!("../../assets/replay/mouse.ink.json"),
    ),
    (
        "touch",
        include_str!("../../assets/replay/touch.txt"),
        include_str!("../../assets/replay/touch.ink.json"),
    ),
    (
        "motion",
        include_str!("../../assets/replay/motion.txt"),
        include_str!("../../assets/replay/motion.ink.json"),
    ),
    (
        "viewport",
        include_str!("../../assets/replay/viewport.txt"),
        include_str!("../../assets/replay/viewport.ink.json"),
    ),
];

/// A chart and router as the fixtures expect them.
pub struct Replayer {
    pub chart: FixtureChart,
    pub router: PointerRouter,
}

impl Replayer {
    pub fn new(measure: &dyn stavro_graphics::TextMeasure) -> Result<Self, String> {
        let chart = FixtureChart::new(
            &crate::chart::ChartConfig::bundled(PAGE_WIDTH, LYRIC_SIZE),
            measure,
        )
        .map_err(|e| e.to_string())?;
        let mut chart = chart;
        chart.set_view(stavro_graphics::Rect(0., 0., VIEW.0, VIEW.1));
        Ok(Self {
            chart,
            router: PointerRouter::new(stavro_graphics::Rect(0., 0., VIEW.0, VIEW.1)),
        })
    }

    /// Apply every line in order; `resize` lines are rejected (the
    /// fixtures have a fixed view).
    pub fn run(&mut self, script: &str) -> Result<Reply, String> {
        let mut merged = Reply::default();
        for line in parse_script(script)? {
            if matches!(line, Line::Resize { .. }) {
                return Err("fixtures have a fixed view; resize is not allowed".into());
            }
            merged = merged.merge(apply(&mut self.chart, &mut self.router, &line));
        }
        Ok(merged)
    }
}

/// Compare two summaries: same shape, strings and booleans exact, numbers
/// within `tol`. Returns the first difference.
pub fn compare(
    expected: &serde_json::Value,
    got: &serde_json::Value,
    tol: f64,
) -> Result<(), String> {
    fn walk(
        a: &serde_json::Value,
        b: &serde_json::Value,
        path: &str,
        tol: f64,
    ) -> Result<(), String> {
        use serde_json::Value as V;
        match (a, b) {
            (V::Number(x), V::Number(y)) => {
                let (x, y) = (
                    x.as_f64().unwrap_or(f64::NAN),
                    y.as_f64().unwrap_or(f64::NAN),
                );
                if (x - y).abs() <= tol {
                    Ok(())
                } else {
                    Err(format!("{path}: expected {x}, got {y}"))
                }
            }
            (V::Array(x), V::Array(y)) => {
                if x.len() != y.len() {
                    return Err(format!(
                        "{path}: expected {} items, got {}",
                        x.len(),
                        y.len()
                    ));
                }
                x.iter()
                    .zip(y)
                    .enumerate()
                    .try_for_each(|(i, (a, b))| walk(a, b, &format!("{path}[{i}]"), tol))
            }
            (V::Object(x), V::Object(y)) => {
                for k in x.keys().chain(y.keys()) {
                    match (x.get(k), y.get(k)) {
                        (Some(a), Some(b)) => walk(a, b, &format!("{path}.{k}"), tol)?,
                        _ => return Err(format!("{path}.{k}: missing on one side")),
                    }
                }
                Ok(())
            }
            _ if a == b => Ok(()),
            _ => Err(format!("{path}: expected {a}, got {b}")),
        }
    }
    walk(expected, got, "$", tol)
}

/// Replay every bundled fixture and compare with its expected ink. One
/// JSON line per fixture; the error names the first mismatch.
pub fn check_fixtures(measure: &dyn stavro_graphics::TextMeasure) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for (name, script, expected) in FIXTURES {
        let mut r = Replayer::new(measure)?;
        r.run(script).map_err(|e| format!("{name}: {e}"))?;
        let got = ink_summary(&r.chart);
        let want: serde_json::Value =
            serde_json::from_str(expected).map_err(|e| format!("{name}.ink.json: {e}"))?;
        compare(&want, &got, 1e-3).map_err(|e| format!("replay {name}: {e}"))?;
        let strokes = got["strokes"].as_array().map_or(0, Vec::len);
        let samples = parse_script(script)
            .map(|l| l.iter().filter(|l| matches!(l, Line::Pointer(..))).count())
            .unwrap_or(0);
        // Raw vs smoothed lag of the first stroke (page units and ms).
        let lag = r
            .chart
            .ink()
            .strokes()
            .first()
            .map(crate::ink::smoothing_lag)
            .map_or("null".to_owned(), |l| {
                format!(
                    "{{\"mean\": {:.3}, \"max\": {:.3}, \"mean_ms\": {:.3}}}",
                    l.mean, l.max, l.mean_ms
                )
            });
        out.push(format!(
            "{{\"replay\": {name:?}, \"pointer_samples\": {samples}, \"strokes\": {strokes}, \"smoothing_lag\": {lag}, \"match\": true}}"
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_round_trip() {
        for l in [
            "resize 816 600 1.25",
            "click 1.5 2 3",
            "key z 5",
            "key Space 6",
            "mkey ArrowRight s 7",
            "mkey z sc 8",
            "pointer 0 mouse down 1 2 3 mods=s",
            "zoom 10.5 20 1.0625 33.25",
            "pan -3 4 9",
            "pointer 7 pen move 10.25 20 16.5 p=0.625 tilt=1.2,0.5",
            "pointer 3 pen down 1 2 3 p=1 eraser",
            "pointer 0 mouse up 1 2 3",
            "predict 7 17 11,21 12.5,22",
            "blur 40",
            "control highlighter 1",
            "control color 24,84,160 2",
            "control width 4 3",
            "control smooth on 4",
            "control undo 5",
        ] {
            let parsed = Line::parse(l).unwrap();
            assert_eq!(parsed.to_string(), l);
            assert_eq!(Line::parse(&parsed.to_string()).unwrap(), parsed);
        }
        for bad in [
            "",
            "warp 1",
            "click 1 NaN 3",
            "click 1 2",
            "pointer 1 pen hover 1 2 3",
            "pointer 1 stylus down 1 2 3",
            "pointer 1 pen down 1 2 3 q=1",
            "control lasso 1",
            "control color 1,2 3",
            "predict 1 2 3",
            "mkey a 1",
            "mkey a x 1",
            "pointer 0 mouse down 1 2 3 mods=",
        ] {
            assert!(Line::parse(bad).is_err(), "{bad:?} should not parse");
        }
    }
}
