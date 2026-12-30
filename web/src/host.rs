//! The web host's portable half. The page reports sizes and input as short
//! text lines (CSS pixels, which are the view's logical units, and the
//! `performance.now()` time of each event); this module turns them into
//! calls on the shared [ChartArea] (M11): pointer samples, keys (the area
//! routes them to the text card, the catalog shortcuts or the chart),
//! catalog commands, focus and accessibility actions.
//! `devicePixelRatio` only scales the raster surface, so the logical layout
//! never depends on it.

use stavro_application::access::{AccessAction, AccessId, AccessRole};
use stavro_application::DrawingArea;
use stavro_application::{Event, Modifiers, Reply, View};
use stavro_graphics::Rect;
use stavro_graphics_chart::area::ChartArea;
use stavro_graphics_chart::chart::FixtureChart;
use stavro_graphics_chart::commands::{Command, CATALOG};
use stavro_graphics_chart::replay::{self, Line};
use stavro_graphics_skia::{fonts::bundled, FontBook};
use std::time::Duration;

pub use stavro_graphics_chart::area::LYRIC_SIZE;

/// A chart configuration for the parity checks.
pub fn config(width: f64, lyric_size: f64) -> stavro_graphics_chart::chart::ChartConfig<'static> {
    stavro_graphics_chart::chart::ChartConfig::bundled(width, lyric_size)
}

/// The largest device pixel ratio honoured (bounds the raster surface).
pub const MAX_DPR: f64 = 4.;

/// The raster size and the ratio used for a `width` x `height` canvas, as
/// [Host::pixel_size] gives them, known before the page is laid out.
pub fn pixel_size(width: f64, height: f64, dpr: f64) -> Result<(u32, u32, f64), String> {
    check(width, height, dpr)?;
    let dpr = dpr.min(MAX_DPR);
    let px = |v: f64| (v * dpr).ceil().clamp(1., 32_768.) as u32;
    Ok((px(width), px(height), dpr))
}

/// One input line from the page: the shared replay format
/// ([stavro_graphics_chart::replay]), so a recorded page session replays on
/// every target. `resize` and the M11 lines (`command`, `focus`, `access`)
/// are handled here.
pub use stavro_graphics_chart::replay::Line as Input;

fn time(ms: f64) -> Duration {
    replay::time(ms)
}

/// The canvas behind the page.
pub const BACKGROUND: [u8; 4] = [226, 224, 220, 255];

/// The drawing area, its fonts and the canvas geometry.
pub struct Host {
    /// The bundled fonts the area was built with.
    pub book: FontBook,
    /// The drawing area that handles input and renders.
    pub area: ChartArea,
    /// Canvas size in CSS pixels.
    pub css: (f64, f64),
    /// Device pixels per CSS pixel, capped at [MAX_DPR].
    pub dpr: f64,
    /// How many times the chart was laid out (1 after `new`).
    pub layouts: u32,
}

fn check(width: f64, height: f64, dpr: f64) -> Result<(), String> {
    let ok = |v: f64| v.is_finite() && v > 0.;
    if ok(width) && ok(height) && ok(dpr) {
        Ok(())
    } else {
        Err(format!("canvas {width} x {height} at ratio {dpr}"))
    }
}

fn num(s: &str, line: &str) -> Result<f64, String> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{line:?}: bad number {s:?}"))
}

impl Host {
    /// A host for a `width` x `height` CSS px canvas at pixel ratio `dpr`. `Err`
    /// if any of the three is not finite and positive, or fonts or layout fail.
    pub fn new(width: f64, height: f64, dpr: f64) -> Result<Self, String> {
        check(width, height, dpr)?;
        let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
        let dpr = dpr.min(MAX_DPR);
        let area = ChartArea::new((width, height), dpr, book.clone())
            .map_err(|e| e.to_string())?
            .with_backdrop(BACKGROUND);
        Ok(Self {
            book,
            area,
            css: (width, height),
            dpr,
            layouts: 1,
        })
    }

    /// The chart shown in the area.
    pub fn chart(&self) -> &FixtureChart {
        self.area.chart()
    }

    /// New canvas size or pixel ratio. Re-wraps when the page width changes
    /// (keeping zoom, pan and selection). Returns true when a repaint is due.
    pub fn resize(&mut self, width: f64, height: f64, dpr: f64) -> Result<bool, String> {
        check(width, height, dpr)?;
        let dpr = dpr.min(MAX_DPR);
        let changed = (width, height, dpr) != (self.css.0, self.css.1, self.dpr);
        let before = self.chart().page_size().0;
        if (width, height) != self.css {
            self.area.resize(width, height).map_err(|e| e.to_string())?;
        }
        if dpr != self.dpr {
            self.area.set_scale(dpr);
        }
        if (self.chart().page_size().0 - before).abs() >= 0.5 {
            self.layouts += 1;
        }
        self.css = (width, height);
        self.dpr = dpr;
        Ok(changed)
    }

    /// Apply one input line in order.
    pub fn input(&mut self, line: &str) -> Result<Reply, String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let mut reply = match words.as_slice() {
            ["command", id, ms] => {
                let c = Command::from_id(id).ok_or_else(|| format!("{line:?}: unknown command"))?;
                self.area.command(c, time(num(ms, line)?))
            }
            ["focus", on, ms] => self.area.focus(*on == "1", time(num(ms, line)?)),
            ["access", id, action, ms] => {
                let id: u64 = id.parse().map_err(|_| format!("{line:?}: bad node id"))?;
                let action = match *action {
                    "click" => AccessAction::Click,
                    "focus" => AccessAction::Focus,
                    "increment" => AccessAction::Increment,
                    "decrement" => AccessAction::Decrement,
                    "scroll" => AccessAction::ScrollIntoView,
                    a => return Err(format!("{line:?}: unknown action {a:?}")),
                };
                self.area
                    .access_action(AccessId(id), action, time(num(ms, line)?))
            }
            _ => match Line::parse(line)? {
                Line::Resize { width, height, dpr } => {
                    let redraw = self.resize(width, height, dpr)?;
                    Reply {
                        handled: true,
                        redraw,
                        ..Reply::default()
                    }
                }
                Line::Key(k, ms) => self.area.key(&k, Modifiers::NONE, time(ms)),
                Line::ModifiedKey(k, m, ms) => self.area.key(&k, m, time(ms)),
                Line::Click(at, ms) => self.area.input(Event::Click(at), time(ms)),
                Line::Zoom(anchor, factor, ms) => {
                    self.area.input(Event::Zoom { anchor, factor }, time(ms))
                }
                Line::Pan(delta, ms) => self.area.input(Event::Pan { delta }, time(ms)),
                Line::Scroll(delta, ms) => self.area.input(Event::Scroll { delta }, time(ms)),
                Line::PanEnd(velocity, ms) => self.area.input(Event::PanEnd { velocity }, time(ms)),
                Line::Pointer(s, ms) => self.area.input(Event::Pointer(s), time(ms)),
                Line::Predict(id, points, ms) => self.area.input(
                    Event::Predicted {
                        id,
                        points: &points,
                    },
                    time(ms),
                ),
                Line::Text(edit, ms) => self.area.input(Event::Text(edit.borrow()), time(ms)),
                Line::Blur(ms) => self.area.focus(false, time(ms)),
                Line::Frame(ms) => self.area.frame(time(ms)),
                Line::Control(c, ms) => {
                    // Replay files keep their `control` lines; each is the
                    // matching catalog command.
                    use stavro_graphics_chart::ink::{Control, PALETTE, WIDTHS};
                    let cmd = match c {
                        Control::Tool(t) => Some(Command::Tool(t)),
                        Control::Color(rgba) => {
                            PALETTE.iter().position(|p| *p == rgba).map(Command::Color)
                        }
                        Control::Width(w) => {
                            WIDTHS.iter().position(|x| *x == w).map(Command::Width)
                        }
                        Control::Smoothing(on) => {
                            (on != self.chart().ink().smoothing).then_some(Command::Smoothing)
                        }
                        Control::Undo => Some(Command::Undo),
                        Control::Redo => Some(Command::Redo),
                        Control::Clear => Some(Command::Clear),
                    };
                    match cmd {
                        Some(c) => self.area.command(c, time(ms)),
                        None => return Err(format!("{line:?}: no catalog command for it")),
                    }
                }
            },
        };
        if self.area.take_redraw() {
            reply.redraw = true;
        }
        Ok(reply)
    }

    /// The controls' state for the page (JSON): the older ink fields the
    /// tests read, the M11 [ControlState](stavro_graphics_chart::area::ControlState)
    /// and every catalog command's enabled and checked state.
    pub fn ink_state(&self) -> String {
        use stavro_graphics_chart::area::FocusedChild;
        let c = self.area.controls();
        let chart = self.chart();
        let ink = chart.ink();
        let cmds: serde_json::Map<String, serde_json::Value> = CATALOG
            .iter()
            .map(|e| {
                let s = self.area.command_state(e.command);
                (
                    e.id.to_owned(),
                    serde_json::json!({"enabled": s.enabled, "checked": s.checked}),
                )
            })
            .collect();
        serde_json::json!({
            "tool": c.tool.name(),
            "color": ink.color,
            "color_index": c.color,
            "width": ink.width,
            "width_index": c.width,
            "smoothing": c.smoothing,
            "can_undo": c.can_undo,
            "can_redo": c.can_redo,
            "pen_seen": ink.pen_seen(),
            // While the text card has focus the area routes keys as text.
            "text_focused": matches!(c.focused, Some(FocusedChild::Text { .. })) || chart.text_focused(),
            "preview_open": c.print_preview,
            "paper": chart.page().map_or("letter", |p| p.paper().name()),
            "card": c.card.name(),
            "zoom_percent": c.zoom_percent,
            "eased": c.eased,
            "document": c.document,
            "has_focus": c.has_focus,
            "commands": cmds,
            // What the page's hidden text field edits (UTF-8 offsets).
            "ime": self.area.text_target().map(|t| {
                let Rect(x, y, w, h) = t.candidate;
                serde_json::json!({
                    "value": t.value, "anchor": t.anchor, "caret": t.caret,
                    "marked": t.marked, "candidate": [x, y, w, h],
                })
            }),
        })
        .to_string()
    }

    /// One display frame at `ms`.
    pub fn frame(&mut self, ms: f64) -> Reply {
        let mut r = self.area.frame(time(ms));
        if self.area.take_redraw() {
            r.redraw = true;
        }
        r
    }

    /// Raster size in device pixels.
    pub fn pixel_size(&self) -> (u32, u32) {
        self.area.pixel_size()
    }
}

/// The command catalog as JSON for the page's toolbar (ids exactly as the
/// core names them).
pub fn catalog_json() -> String {
    use stavro_graphics_chart::commands::{Kind, Shortcut};
    use stavro_graphics_chart::ink::PALETTE;
    let key = |s: Option<Shortcut>| {
        s.map(|s| {
            serde_json::json!({"key": s.key, "shift": s.modifiers.shift, "alt": s.modifiers.alt, "command": s.modifiers.command})
        })
    };
    let items: Vec<_> = CATALOG
        .iter()
        .map(|e| {
            let mut v = serde_json::json!({
                "id": e.id,
                "label": e.label,
                "group": e.group.name(),
                "kind": match e.kind { Kind::Action => "action", Kind::Radio => "radio", Kind::Check => "check" },
                "shortcut": key(e.shortcut),
            });
            if let Command::Color(i) = e.command {
                let [r, g, b, _] = PALETTE[i];
                v["css"] = format!("rgb({r},{g},{b})").into();
            }
            v
        })
        .collect();
    let alt: Vec<_> = stavro_graphics_chart::commands::ALTERNATE_SHORTCUTS
        .iter()
        .map(|(s, id)| serde_json::json!({"id": id, "shortcut": key(Some(*s))}))
        .collect();
    serde_json::json!({"commands": items, "alternates": alt}).to_string()
}

/// The accessibility tree as JSON for the page's ARIA mirror.
pub fn access_json<V: View>(area: &DrawingArea<V>) -> String {
    let tree = area.access_tree();
    let nodes: Vec<_> = tree
        .nodes
        .iter()
        .map(|n| {
            let (role, level) = match n.role {
                AccessRole::Document => ("document", 0),
                AccessRole::Group => ("group", 0),
                AccessRole::Heading { level } => ("heading", level),
                AccessRole::StaticText => ("text", 0),
                AccessRole::Button => ("button", 0),
                AccessRole::Image => ("image", 0),
                AccessRole::Figure => ("figure", 0),
                AccessRole::TextInput => ("textbox", 0),
            };
            let mut v = serde_json::json!({
                "id": n.id.0,
                "parent": n.parent.map(|p| p.0),
                "role": role,
                "label": n.label,
                "description": n.description,
                "bounds": [n.bounds.0, n.bounds.1, n.bounds.2, n.bounds.3],
                "actions": AccessAction::ALL
                    .iter()
                    .filter(|a| n.actions.contains(**a))
                    .map(|a| match a {
                        AccessAction::Click => "click",
                        AccessAction::Focus => "focus",
                        AccessAction::Increment => "increment",
                        AccessAction::Decrement => "decrement",
                        AccessAction::ScrollIntoView => "scroll",
                    })
                    .collect::<Vec<_>>(),
                "focused": n.focused,
                "selected": n.selected,
            });
            if level > 0 {
                v["level"] = level.into();
            }
            if let Some(t) = &n.text {
                v["value"] = t.value.clone().into();
                v["caret"] = t.caret.into();
                v["selection"] = serde_json::json!(t.selection);
            }
            v
        })
        .collect();
    serde_json::json!({"nodes": nodes, "focus": tree.focus.map(|f| f.0)}).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_follows_css_width_not_pixel_ratio() {
        let mut host = Host::new(816., 600., 1.).unwrap();
        let lines: Vec<_> = host.chart().lyric_lines().to_vec();
        for dpr in [1.25, 2., 3.] {
            host.resize(816., 600., dpr).unwrap();
            assert_eq!(host.layouts, 1, "a pixel-ratio change must not re-wrap");
            assert_eq!(host.chart().lyric_lines(), &lines[..]);
        }
        assert_eq!(host.pixel_size(), (2448, 1800));
    }

    #[test]
    fn pixel_size_is_known_before_the_host() {
        for (w, h, dpr) in [
            (1100., 220., 1.),
            (815.5, 477.046875, 1.25),
            (816., 600., 9.),
        ] {
            let host = Host::new(w, h, dpr).unwrap();
            let (pw, ph, ratio) = pixel_size(w, h, dpr).unwrap();
            assert_eq!(((pw, ph), ratio), (host.pixel_size(), host.dpr));
        }
        assert!(pixel_size(0., 10., 1.).is_err());
    }

    #[test]
    fn commands_and_catalog_round_trip() {
        let mut host = Host::new(816., 640., 2.).unwrap();
        host.input("command pen.pen 0").unwrap();
        host.input("pointer 1 pen down 100 100 10 p=0.5").unwrap();
        host.input("pointer 1 pen up 140 120 16 p=0.7").unwrap();
        assert!(host.ink_state().contains("\"can_undo\":true"));
        assert!(host.input("command nope 1").is_err());
        assert!(catalog_json().contains("view.zoom-in"));
        assert!(access_json(&host.area).contains("nodes"));
    }

    #[test]
    fn composition_lines_reach_the_text_card() {
        let mut host = Host::new(820., 1000., 1.).unwrap();
        host.input("key 8 0").unwrap();
        host.input("preedit 1 - \"x\"").unwrap();
        assert!(host.area.text_target().is_none(), "no text focus yet");
        let id = stavro_application::access::AccessId(100);
        let focus = stavro_application::access::AccessAction::Focus;
        host.area.access_action(id, focus, time(2.));
        let before = host.area.text_target().unwrap().value;
        host.input("preedit 3 0,3 \"하\"").unwrap();
        assert_eq!(host.area.text_target().unwrap().marked, Some((0, 3)));
        host.input("commit 4 - \"한\"").unwrap();
        let t = host.area.text_target().unwrap();
        assert_eq!((t.value, t.marked), (format!("한{before}"), None));
    }

    #[test]
    fn bundled_fixtures_match_through_the_web_host() {
        for (name, script, expected) in replay::FIXTURES {
            let mut host = Host::new(replay::VIEW.0, replay::VIEW.1, 1.).unwrap();
            for l in replay::parse_script(script).unwrap() {
                host.input(&l.to_string()).unwrap();
            }
            let want: serde_json::Value = serde_json::from_str(expected).unwrap();
            replay::compare(&want, &replay::ink_summary(host.chart()), 1e-3)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}
