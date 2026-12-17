//! The drawing area's engine side, as the GTK host sees it. Until the shared
//! `stavro_graphics_demo::area::DrawingArea` lands this wraps the existing
//! `Session` (the winit host's view and counters), a pointer router and the
//! CPU Skia raster surface, behind the same shape of API, so swapping it in
//! touches only this file.

use crate::catalog::{Card, Command};
use stavro_graphics::{Event, Modifiers, Painter, Point, PointerSample, Rect, Reply, View};
use stavro_graphics_demo::chart::{ChartConfig, FixtureChart};
use stavro_graphics_demo::host::Session;
use stavro_graphics_demo::ink::{self, Control, Tool};
use stavro_graphics_demo::pointers::PointerRouter;
use stavro_graphics_skia::{fonts::bundled, FontBook, OffscreenPool, RasterSurface};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const LYRIC_SIZE: f64 = 16.;
const PAGE_ORIGIN: f64 = 24.;
const MIN_PAGE_WIDTH: f64 = 320.;
const BACKDROP: [u8; 4] = [200, 200, 200, 255];

thread_local! {
    static LIVE: Cell<usize> = const { Cell::new(0) };
}

/// Drawing areas alive in this process (created and not yet disposed).
pub fn live() -> usize {
    LIVE.with(Cell::get)
}

/// What the native controls show.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlState {
    pub card: Card,
    pub zoom: f64,
    pub tool: Tool,
    pub colour: usize,
    pub width: f64,
    pub smoothing: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub text_focused: bool,
}

pub struct Core {
    book: FontBook,
    session: Session,
    router: PointerRouter,
    offscreen: OffscreenPool,
    size: (f64, f64),
    scale: f64,
    card: Card,
    back: Vec<Card>,
    forward: Vec<Card>,
    pixels: Vec<u8>,
    disposed: bool,
}

fn config(page_width: f64) -> ChartConfig<'static> {
    ChartConfig::bundled(page_width, LYRIC_SIZE)
}

impl Core {
    pub fn new(size: (f64, f64), scale: f64) -> Result<Self, String> {
        let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
        let width = (size.0 - 2. * PAGE_ORIGIN).max(MIN_PAGE_WIDTH);
        let mut session = Session::new(&config(width), &book).map_err(|e| format!("chart: {e}"))?;
        session.set_text_measure(Rc::new(book.clone()));
        let view = Rect(0., 0., size.0, size.1);
        session.set_view(view);
        LIVE.with(|l| l.set(l.get() + 1));
        Ok(Self {
            book,
            session,
            router: PointerRouter::new(view),
            offscreen: OffscreenPool::new(),
            size,
            scale,
            card: Card::Chart,
            back: Vec::new(),
            forward: Vec::new(),
            pixels: Vec::new(),
            disposed: false,
        })
    }

    pub fn chart(&self) -> &FixtureChart {
        self.session.chart()
    }

    pub fn book(&self) -> &FontBook {
        &self.book
    }

    pub fn size(&self) -> (f64, f64) {
        self.size
    }

    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// A new logical size: the page re-wraps to the width.
    pub fn resize(&mut self, size: (f64, f64)) -> Result<(), String> {
        if size == self.size {
            return Ok(());
        }
        self.size = size;
        let view = Rect(0., 0., size.0, size.1);
        self.router.set_bounds(view);
        self.session.set_view(view);
        let width = (size.0 - 2. * PAGE_ORIGIN).max(MIN_PAGE_WIDTH);
        if (width - self.session.chart().page_size().0).abs() > 0.5 {
            self.session
                .resize(&config(width), &self.book)
                .map_err(|e| format!("re-layout: {e}"))?;
        }
        self.session.invalidate();
        Ok(())
    }

    /// A new display density: the logical layout stays, pixels change.
    pub fn set_scale(&mut self, scale: f64) {
        if scale != self.scale {
            self.scale = scale;
            self.session.invalidate();
        }
    }

    pub fn input(&mut self, event: Event<'_>, now: Duration) -> Reply {
        self.session.input(event, now)
    }

    pub fn pointer(&mut self, sample: PointerSample, now: Duration) -> Reply {
        let router = &mut self.router;
        self.session.apply(|c| router.route(c, sample, now))
    }

    /// A key while the area has keyboard focus. `handled == false` means the
    /// host may use it (accelerators, focus navigation).
    pub fn key(&mut self, key: &str, m: Modifiers, now: Duration) -> Reply {
        if self.session.chart().text_focused() {
            let named = key.chars().count() > 1;
            let event = if (named && m.any() && key != " ") || m.command || m.alt {
                let k = key.to_lowercase();
                return self.session.input(
                    Event::ModifiedKey {
                        key: &k,
                        modifiers: m,
                    },
                    now,
                );
            } else {
                Event::Key(key)
            };
            return self.session.input(event, now);
        }
        match key {
            "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" if !(m.command || m.alt) => {
                self.session.input(Event::Key(key), now)
            }
            "Escape" if !(m.command || m.alt) => self.session.input(Event::Key(key), now),
            k if k.chars().count() == 1 => {
                if m.command && !m.alt && k.eq_ignore_ascii_case("p") {
                    return self.session.input(
                        Event::ModifiedKey {
                            key: "p",
                            modifiers: m,
                        },
                        now,
                    );
                }
                if !m.alt {
                    if let Some(c) =
                        ink::shortcut(self.session.chart().ink(), k, m.command, m.shift)
                    {
                        return self.control(c, now);
                    }
                }
                if m.command || m.alt {
                    return Reply::default();
                }
                if let Some(card) = Card::ALL.iter().find(|c| c.key() == k) {
                    let reply = self.session.input(Event::Key(k), now);
                    if reply.handled {
                        self.visit(*card);
                    }
                    return reply;
                }
                self.session.input(Event::Key(k), now)
            }
            _ => Reply::default(),
        }
    }

    fn control(&mut self, c: Control, now: Duration) -> Reply {
        self.session.apply(|chart| chart.control(c));
        let _ = now;
        Reply {
            handled: true,
            redraw: true,
            ..Reply::default()
        }
    }

    fn visit(&mut self, card: Card) {
        if card != self.card {
            self.back.push(self.card);
            self.forward.clear();
            self.card = card;
        }
    }

    fn go(&mut self, card: Card, now: Duration) -> Reply {
        let reply = self.session.input(Event::Key(card.key()), now);
        self.card = card;
        reply
    }

    /// Keyboard focus entered or left the area. Leaving cancels every
    /// captured contact so no stroke stays open.
    pub fn focus(&mut self, focused: bool, now: Duration) {
        if !focused {
            let router = &mut self.router;
            self.session.apply(|c| router.cancel_all(c, now));
        }
    }

    pub fn command(&mut self, command: Command, now: Duration) -> Reply {
        let ink = |c: Control, s: &mut Self| s.control(c, now);
        match command {
            Command::Card(card) => {
                self.visit(card);
                self.go(card, now)
            }
            Command::Back => match self.back.pop() {
                Some(card) => {
                    self.forward.push(self.card);
                    self.go(card, now)
                }
                None => Reply::default(),
            },
            Command::Forward => match self.forward.pop() {
                Some(card) => {
                    self.back.push(self.card);
                    self.go(card, now)
                }
                None => Reply::default(),
            },
            Command::ZoomIn => self.session.input(Event::Key("+"), now),
            Command::ZoomOut => self.session.input(Event::Key("-"), now),
            Command::ActualSize => self.session.input(Event::Key("0"), now),
            Command::PrintPreview => self.session.input(
                Event::ModifiedKey {
                    key: "p",
                    modifiers: Modifiers {
                        command: true,
                        ..Modifiers::default()
                    },
                },
                now,
            ),
            Command::Tool(t) => ink(Control::Tool(t), self),
            Command::Colour(i) => ink(Control::Color(ink::PALETTE[i.min(3)]), self),
            Command::Width(w) => ink(Control::Width(w), self),
            Command::Smoothing => {
                let on = !self.session.chart().ink().smoothing;
                ink(Control::Smoothing(on), self)
            }
            Command::Undo => ink(Control::Undo, self),
            Command::Redo => ink(Control::Redo, self),
            Command::Clear => ink(Control::Clear, self),
        }
    }

    pub fn controls(&self) -> ControlState {
        let chart = self.session.chart();
        let i = chart.ink();
        ControlState {
            card: self.card,
            zoom: chart.transform().scale,
            tool: i.tool,
            colour: ink::PALETTE.iter().position(|c| *c == i.color).unwrap_or(0),
            width: i.width,
            smoothing: i.smoothing,
            can_undo: i.can_undo(),
            can_redo: i.can_redo(),
            can_back: !self.back.is_empty(),
            can_forward: !self.forward.is_empty(),
            text_focused: chart.text_focused(),
        }
    }

    pub fn wants_frame(&self) -> bool {
        self.session.wants_frame()
    }

    pub fn frame(&mut self, now: Duration) -> Reply {
        self.session.frame(now)
    }

    pub fn take_redraw(&mut self) -> bool {
        self.session.take_redraw()
    }

    pub fn invalidate(&mut self) {
        self.session.invalidate();
    }

    pub fn stats(&self) -> &stavro_graphics_demo::host::Stats {
        &self.session.stats
    }

    /// Device pixel size of the frame at the current scale.
    pub fn pixel_size(&self) -> (u32, u32) {
        (
            ((self.size.0 * self.scale).ceil() as u32).max(1),
            ((self.size.1 * self.scale).ceil() as u32).max(1),
        )
    }

    /// Render the whole area on the CPU and return straight-alpha RGBA8
    /// rows (`width * 4` bytes each). The buffer is kept between frames.
    pub fn render_rgba(&mut self) -> Result<(&[u8], u32, u32), String> {
        let began = std::time::Instant::now();
        let (w, h) = self.pixel_size();
        let mut offscreen = self.offscreen.raster(&self.book);
        self.session
            .refresh_caches(&mut offscreen, self.scale)
            .map_err(|e| format!("offscreen: {e}"))?;
        let mut raster =
            RasterSurface::new(w, h, self.scale).ok_or("could not create a raster surface")?;
        raster.clear(BACKDROP);
        {
            let mut painter = raster.painter(&self.book);
            painter.save();
            painter.clip(Rect(0., 0., self.size.0, self.size.1));
            self.session.chart().render(&mut painter);
            painter.restore();
        }
        let errors = raster.take_errors();
        if !errors.is_empty() {
            return Err(format!("paint errors: {errors:?}"));
        }
        raster.read_rgba_into(&mut self.pixels);
        self.session.drew(began.elapsed());
        Ok((&self.pixels, w, h))
    }

    /// The view's word/heading elements in view units (for accessibility).
    pub fn view_point(&self, page: Point) -> Point {
        self.session.chart().transform().to_view(page)
    }

    /// Release everything. Returns the live count after disposal.
    pub fn dispose(mut self) -> usize {
        self.disposed = true;
        drop(self);
        live()
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        LIVE.with(|l| l.set(l.get() - 1));
    }
}

/// What an accessible node is (provisional: mapped from the shared
/// `AccessTree` roles when the core lands).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeRole {
    Heading(u8),
    Paragraph,
    LyricLine,
    Chord,
    Word,
    Staff,
    TextInput,
}

/// One accessible node in view units.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: String,
    pub role: NodeRole,
    pub label: String,
    pub description: String,
    pub bounds: Rect,
    /// The node's one action (a word's "click", the text input's "focus").
    pub action: Option<&'static str>,
    pub selected: bool,
    pub focused: bool,
}

impl Core {
    /// The area's accessible nodes in reading order, view units.
    pub fn access_nodes(&self) -> Vec<Node> {
        use stavro_graphics_demo::chart::TextRole;
        let chart = self.session.chart();
        let t = chart.transform();
        let view = |r: Rect| {
            let a = t.to_view(Point(r.0, r.1));
            let b = t.to_view(Point(r.0 + r.2, r.1 + r.3));
            Rect(a.0, a.1, b.0 - a.0, b.1 - a.1)
        };
        let mut out = Vec::new();
        for (i, e) in chart.text_elements().iter().enumerate() {
            let role = match e.role {
                TextRole::Title => NodeRole::Heading(1),
                TextRole::Section => NodeRole::Heading(2),
                TextRole::Subtitle | TextRole::Paragraph => NodeRole::Paragraph,
                TextRole::Chord => NodeRole::Chord,
                TextRole::Lyric => NodeRole::LyricLine,
                TextRole::Staff => NodeRole::Staff,
            };
            let description = match role {
                NodeRole::LyricLine => "Lyric line",
                NodeRole::Chord => "Chord",
                NodeRole::Staff => "Staff",
                _ => "",
            };
            out.push(Node {
                id: format!("text-{i}"),
                role,
                label: e.text.clone(),
                description: description.to_owned(),
                bounds: view(e.bounds),
                action: None,
                selected: false,
                focused: false,
            });
        }
        let selected = chart.selected_word().map(|w| w as *const _);
        for (i, w) in chart.words().iter().enumerate() {
            let Some(r) = w.rects.first() else { continue };
            out.push(Node {
                id: format!("word-{i}"),
                role: NodeRole::Word,
                label: w.text.clone(),
                description: "Word: click to select".to_owned(),
                bounds: view(*r),
                action: Some("click"),
                selected: selected == Some(w as *const _),
                focused: false,
            });
        }
        if chart.text().is_some() && chart.text_shown() {
            let card = chart.text().unwrap();
            let b = chart.text_bounds();
            out.push(Node {
                id: "text-input".into(),
                role: NodeRole::TextInput,
                label: "Rich text".into(),
                description: card.status_text(),
                bounds: view(b),
                action: Some("focus"),
                selected: false,
                focused: chart.text_focused(),
            });
        }
        out
    }

    /// Run a node's action. Returns the reply (unhandled if the node is gone).
    pub fn access_action(&mut self, id: &str, now: Duration) -> Reply {
        let Some(node) = self.access_nodes().into_iter().find(|n| n.id == id) else {
            return Reply::default();
        };
        if node.action.is_none() {
            return Reply::default();
        }
        let r = node.bounds;
        let at = match node.role {
            // The start of the text: a click there focuses the input.
            NodeRole::TextInput => Point(r.0 + r.2 * 0.25, r.1 + r.3 * 0.3),
            _ => Point(r.0 + r.2 / 2., r.1 + r.3 / 2.),
        };
        self.session.input(Event::Click(at), now)
    }
}
