//! Replayable input: one text line per input, in arrival order, each with
//! its own time in milliseconds. The web page sends these lines live; the
//! native hosts can record them (`--record`) and every target replays the
//! fixtures in `assets/replay/` through the same [apply].
//!
//! ```text
//! resize <w> <h> <dpr>
//! click <x> <y> <ms>
//! key <key> <ms>
//! zoom <x> <y> <factor> <ms>
//! pan <dx> <dy> <ms>
//! pointer <id> <mouse|touch|pen> <down|move|up|cancel> <x> <y> <ms> [p=<0..1>] [tilt=<alt>,<az>] [eraser]
//! predict <id> <ms> <x>,<y> ...
//! blur <ms>
//! control <tool name|color r,g,b|width w|smooth on/off|undo|redo|clear> <ms>
//! ```
//!
//! Coordinates are view units (CSS pixels, logical points). `pointer` lines
//! received between two frames keep their order: they are the coalesced
//! samples. `blur` is focus loss and cancels every captured contact.

use crate::chart::FixtureChart;
use crate::ink::{Control, Tool};
use crate::pointers::PointerRouter;
use stavro_graphics::{
    dispatch, Event, Point, PointerId, PointerKind, PointerPhase, PointerSample, Reply, Tilt,
};
use std::fmt;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Resize { width: f64, height: f64, dpr: f64 },
    Click(Point, f64),
    Key(String, f64),
    Zoom(Point, f64, f64),
    Pan(Point, f64),
    Pointer(PointerSample, f64),
    Predict(PointerId, Vec<Point>, f64),
    Blur(f64),
    Control(Control, f64),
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
            "key" => arity(2).and_then(|()| Ok(Line::Key(rest[0].to_string(), num(1)?))),
            "zoom" => {
                arity(4).and_then(|()| Ok(Line::Zoom(Point(num(0)?, num(1)?), num(2)?, num(3)?)))
            }
            "pan" => arity(3).and_then(|()| Ok(Line::Pan(Point(num(0)?, num(1)?), num(2)?))),
            "blur" => arity(1).and_then(|()| Ok(Line::Blur(num(0)?))),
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
            | Line::Zoom(_, _, ms)
            | Line::Pan(_, ms)
            | Line::Pointer(_, ms)
            | Line::Predict(_, _, ms)
            | Line::Blur(ms)
            | Line::Control(_, ms) => Some(*ms),
        }
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Line::Resize { width, height, dpr } => write!(f, "resize {width} {height} {dpr}"),
            Line::Click(p, ms) => write!(f, "click {} {} {ms}", p.0, p.1),
            Line::Key(k, ms) => write!(f, "key {k} {ms}"),
            Line::Zoom(p, k, ms) => write!(f, "zoom {} {} {k} {ms}", p.0, p.1),
            Line::Pan(d, ms) => write!(f, "pan {} {} {ms}", d.0, d.1),
            Line::Blur(ms) => write!(f, "blur {ms}"),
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

pub fn time(ms: f64) -> Duration {
    Duration::from_secs_f64(ms.max(0.) / 1000.)
}

/// Apply one line (other than `resize`, which is the host's) to the chart.
pub fn apply(chart: &mut FixtureChart, router: &mut PointerRouter, line: &Line) -> Reply {
    match line {
        Line::Resize { .. } => Reply::default(),
        Line::Click(at, ms) => dispatch(chart, Event::Click(*at), time(*ms)),
        Line::Key(k, ms) => dispatch(chart, Event::Key(k), time(*ms)),
        Line::Zoom(anchor, factor, ms) => dispatch(
            chart,
            Event::Zoom {
                anchor: *anchor,
                factor: *factor,
            },
            time(*ms),
        ),
        Line::Pan(delta, ms) => dispatch(chart, Event::Pan { delta: *delta }, time(*ms)),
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
        Line::Blur(ms) => router.cancel_all(chart, time(*ms)),
        Line::Control(c, _) => chart.control(*c),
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
    serde_json::json!({
        "tool": ink.tool.name(),
        "smoothing": ink.smoothing,
        "open": ink.open_stroke().is_some(),
        "zoom": r3(t.scale),
        "can_undo": ink.can_undo(),
        "can_redo": ink.can_redo(),
        "strokes": strokes,
    })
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
        ] {
            assert!(Line::parse(bad).is_err(), "{bad:?} should not parse");
        }
    }
}
