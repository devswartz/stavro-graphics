//! [DrawingArea]: the demo chart as one embeddable native control (M11).
//!
//! A native host (a GTK4 `GtkDrawingArea`, a Win32 child window, an AppKit
//! `NSView`, a web `<canvas>`) owns one area per control. The host keeps
//! its own menus, toolbar and status bar built from
//! [crate::commands::CATALOG] and [DrawingArea::controls]; the area draws
//! only the page (no toolbar inside it) and takes the host's portable input:
//!
//! | Host event | Call |
//! | --- | --- |
//! | resize, display change | [DrawingArea::resize], [DrawingArea::set_scale] |
//! | pointer, wheel, pinch | [DrawingArea::input] (pointer samples go through the shared [PointerRouter]) |
//! | key down | [DrawingArea::key]; `handled == false` leaves the key to the host |
//! | focus in/out | [DrawingArea::focus] (focus-out cancels every contact, the M6 path) |
//! | menu item, toolbar button | [DrawingArea::command], states from [DrawingArea::command_state] |
//! | frame callback | [DrawingArea::frame], only while [DrawingArea::wants_frame] |
//! | paint | [DrawingArea::render_rgba] (CPU) or [DrawingArea::render_with] (the host's surface) |
//! | accessibility | [DrawingArea::access_tree], [DrawingArea::access_action] |
//! | close | [DrawingArea::dispose] (dropping it is equally correct) |
//!
//! ## Key and focus routing
//!
//! Ctrl (Cmd on macOS) accelerators are the host's menu shortcuts unless
//! the focused text card takes them: a host asks
//! [DrawingArea::takes_shortcut] before running a menu accelerator, or
//! offers the key to [DrawingArea::key] first and runs its accelerator only
//! when the reply is not handled. While the text card has focus every key
//! is a text key (typing, arrows, Backspace, Ctrl/Cmd+Z/Y/A); otherwise
//! plain keys are the catalog's shortcuts and the chart's own keys. While
//! the print preview is open (M9) it is modal: plain keys are the preview's
//! (`+`, `-`, `0`, `A`, arrows, Escape), the ink shortcuts stand aside and
//! `takes_shortcut` is true for them; Ctrl/Cmd keys and Tab stay the host's.
//! Characters arrive as typed (`"+"`, `"S"`), named keys by their DOM names
//! (`"ArrowUp"`, `"Escape"`, `"Backspace"`, `"Delete"`, `"Enter"`, `"Home"`,
//! `"End"`, `" "`). Hosts forward OS key repeat only for named keys; a held
//! character types once (the window host's rule).
//!
//! ## Resources
//!
//! Every area is counted in [live]: areas, CPU raster surfaces, offscreen
//! surfaces held by its caches, and the document's cache entries and bytes.
//! After [DrawingArea::dispose] or a drop, all of them return to what they
//! were before the area was created; the integration check proves it over
//! 50 create/dispose cycles.

use crate::chart::{ChartConfig, ChartError, FixtureChart};
use crate::commands::{Card, Command, CommandState};
use crate::host::Session;
use crate::ink::{Control, Tool, PALETTE, WIDTHS};
use crate::pointers::PointerRouter;
use stavro_graphics::access::{AccessAction, AccessId, AccessTree};
use stavro_graphics::{Event, Modifiers, Offscreen, Painter, Rect, Reply, Rgba, View};
use stavro_graphics_skia::{FontBook, OffscreenPool, OffscreenStats, RasterSurface};
use std::ops::{Deref, DerefMut};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Lyric size of the interactive chart (the window host's).
pub const LYRIC_SIZE: f64 = 16.;
/// Margin between the area's edge and the page, each side.
pub const PAGE_ORIGIN: f64 = 24.;
/// The page never wraps narrower than this.
pub const MIN_PAGE_WIDTH: f64 = 320.;
/// The colour behind the page.
pub const BACKDROP: Rgba = [200, 200, 200, 255];

/// The page width the chart wraps to in an area `logical_width` wide.
pub fn page_width(logical_width: f64) -> f64 {
    (logical_width - 2. * PAGE_ORIGIN).max(MIN_PAGE_WIDTH)
}

static AREAS: AtomicUsize = AtomicUsize::new(0);
static RASTER: AtomicUsize = AtomicUsize::new(0);
static OFFSCREEN: AtomicUsize = AtomicUsize::new(0);
static CACHE_ENTRIES: AtomicUsize = AtomicUsize::new(0);
static CACHE_BYTES: AtomicUsize = AtomicUsize::new(0);

/// Resources every [DrawingArea] in the process holds now.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LiveCounts {
    pub areas: usize,
    /// CPU raster surfaces kept for [DrawingArea::render_rgba].
    pub raster_surfaces: usize,
    /// Offscreen surfaces held by cached images (M5 board and desk caches).
    pub offscreen_surfaces: usize,
    /// Document layout and page cache entries and their bytes.
    pub cache_entries: usize,
    pub cache_bytes: usize,
}

/// Resources every [DrawingArea] in the process holds now (thread-safe).
pub fn live() -> LiveCounts {
    LiveCounts {
        areas: AREAS.load(Ordering::SeqCst),
        raster_surfaces: RASTER.load(Ordering::SeqCst),
        offscreen_surfaces: OFFSCREEN.load(Ordering::SeqCst),
        cache_entries: CACHE_ENTRIES.load(Ordering::SeqCst),
        cache_bytes: CACHE_BYTES.load(Ordering::SeqCst),
    }
}

static EXCLUSIVE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Hold while judging [live] against a baseline: other code creating areas
/// on other threads (parallel tests) takes it too, so counts don't move
/// underneath the judge.
pub fn exclusive() -> std::sync::MutexGuard<'static, ()> {
    EXCLUSIVE.lock().unwrap_or_else(|e| e.into_inner())
}

fn adjust(counter: &AtomicUsize, from: usize, to: usize) {
    if to > from {
        counter.fetch_add(to - from, Ordering::SeqCst);
    } else if from > to {
        counter.fetch_sub(from - to, Ordering::SeqCst);
    }
}

/// What [DrawingArea::dispose] released and found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisposeReport {
    /// Wall time of the dispose.
    pub took: Duration,
    /// Offscreen surfaces still alive after the view was dropped (0 unless
    /// something outside the area kept an image).
    pub offscreen_left: usize,
    /// What the area held just before it was disposed.
    pub held: LiveCounts,
}

/// Which child of the area has keyboard focus, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusedChild {
    /// A block of the M8 text card (its index).
    Text { block: usize },
    /// A child view of the M7 desk.
    Desk(crate::desk::Kid),
}

/// What a host's toolbar, menus and status bar show.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlState {
    /// The card in view (or the open document).
    pub card: Card,
    /// The displayed zoom, as a percentage (100 at actual size).
    pub zoom_percent: f64,
    pub tool: Tool,
    /// Index into [PALETTE] of the pen colour, if it is one.
    pub color: Option<usize>,
    /// Index into [WIDTHS] of the current width, if it is one.
    pub width: Option<usize>,
    pub smoothing: bool,
    /// Undo and redo for the focused text, else for the ink.
    pub can_undo: bool,
    pub can_redo: bool,
    pub eased: bool,
    pub print_preview: bool,
    pub document: bool,
    /// True while the area has keyboard focus.
    pub has_focus: bool,
    /// The child inside the area that takes keys.
    pub focused: Option<FocusedChild>,
}

/// A frame of pixels from [DrawingArea::render_rgba].
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    pub width: u32,
    pub height: u32,
    /// RGBA, rows top first, `width * height * 4` bytes. Every pixel is
    /// opaque (the frame is drawn over the opaque [BACKDROP]), so the bytes
    /// are both premultiplied and unpremultiplied.
    pub data: &'a [u8],
}

#[derive(Debug, Default, Clone, Copy)]
struct Held {
    raster: bool,
    offscreen: usize,
    entries: usize,
    bytes: usize,
}

/// The demo chart as an embeddable control. See the module docs.
pub struct DrawingArea {
    session: Option<Session>,
    router: PointerRouter,
    book: FontBook,
    size: (f64, f64),
    scale: f64,
    focused: bool,
    surface: Option<RasterSurface>,
    buffer: Vec<u8>,
    pool: OffscreenPool,
    held: Held,
    /// How the page is laid out; kept across resizes.
    layout: AreaLayout,
}

impl DrawingArea {
    /// An area `size` logical units wide and high at `device_scale` pixels
    /// per unit, laid out with the faces of `book` (the bundled book unless
    /// the host has its own). Allocates no pixels until the first render.
    pub fn new(size: (f64, f64), device_scale: f64, book: FontBook) -> Result<Self, ChartError> {
        Self::with_layout(size, device_scale, book, AreaLayout::default())
    }

    /// Like [DrawingArea::new] with the page laid out as `layout` says,
    /// across every resize: the M0 cases are `AreaLayout::fixed(768., 16.)`
    /// (iPad portrait), `fixed(1000., 16.)` (mac window) and
    /// `fixed(440., 10.)` (print), and the replay and perf checks' fixed
    /// widths likewise.
    pub fn with_layout(
        size: (f64, f64),
        device_scale: f64,
        book: FontBook,
        layout: AreaLayout,
    ) -> Result<Self, ChartError> {
        let size = (size.0.max(1.), size.1.max(1.));
        let layout = layout.sane();
        let mut session = Session::new(&layout.config(size.0), &book)?;
        session.set_text_measure(Rc::new(book.clone()));
        let view = Rect(0., 0., size.0, size.1);
        session.set_view(view);
        AREAS.fetch_add(1, Ordering::SeqCst);
        Ok(Self {
            session: Some(session),
            router: PointerRouter::new(view),
            book,
            size,
            scale: sane_scale(device_scale),
            focused: false,
            surface: None,
            buffer: Vec::new(),
            pool: OffscreenPool::new(),
            held: Held::default(),
            layout,
        })
    }

    fn session(&self) -> &Session {
        self.session.as_ref().expect("a live area has a session")
    }

    fn session_mut(&mut self) -> &mut Session {
        self.session.as_mut().expect("a live area has a session")
    }

    /// The chart (read only), for hosts' status text and tests.
    pub fn chart(&self) -> &FixtureChart {
        self.session().chart()
    }

    /// The width the page wraps to now.
    pub fn page_width(&self) -> f64 {
        self.layout.width(self.size.0)
    }

    /// The layout the area was created with.
    pub fn layout(&self) -> AreaLayout {
        self.layout
    }

    /// Escape hatch for hosts with M0–M10 paths that need the chart itself
    /// (replay fixtures, ink/motion/viewport summaries). The guard derefs to
    /// the chart; when it drops the area schedules a repaint and one frame
    /// (the chart rests again after it if nothing animates) and brings
    /// [live] up to date, so the area's caches and counts stay coherent.
    /// Prefer [DrawingArea::apply] when the change returns a [Reply].
    pub fn chart_mut(&mut self) -> ChartMut<'_> {
        ChartMut { area: self }
    }

    /// Escape hatch for the shared pointer router (predicted touches,
    /// `set_fallback`). Same guard rules as [DrawingArea::chart_mut]. To
    /// route or cancel contacts, which need the chart too, use
    /// [DrawingArea::apply].
    pub fn router_mut(&mut self) -> RouterMut<'_> {
        RouterMut { area: self }
    }

    /// Run `f` with the chart and the pointer router (a replay line, a
    /// routed or predicted sample, `cancel_all`). Its reply is counted and
    /// scheduled exactly like [DrawingArea::input], and [live] is synced.
    pub fn apply(
        &mut self,
        f: impl FnOnce(&mut FixtureChart, &mut PointerRouter) -> Reply,
    ) -> Reply {
        let router = &mut self.router;
        let reply = self.session.as_mut().expect("live").apply(|c| f(c, router));
        self.sync_live();
        reply
    }

    /// The area's offscreen pool counters (renders, surfaces created and
    /// reused, live surfaces) for the CPU path ([DrawingArea::render_rgba]).
    pub fn offscreen_stats(&self) -> OffscreenStats {
        self.pool.stats()
    }

    /// The logical size.
    pub fn size(&self) -> (f64, f64) {
        self.size
    }

    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The size in device pixels (each side rounded up).
    pub fn pixel_size(&self) -> (u32, u32) {
        let px = |v: f64| (v * self.scale).ceil().clamp(1., 32_768.) as u32;
        (px(self.size.0), px(self.size.1))
    }

    /// A new logical size: the page rewraps if its width changes; zoom,
    /// scroll and selection survive.
    pub fn resize(&mut self, width: f64, height: f64) -> Result<(), ChartError> {
        let size = (width.max(1.), height.max(1.));
        if self.layout.width(size.0) != self.layout.width(self.size.0) {
            let (book, config) = (self.book.clone(), self.layout.config(size.0));
            self.session_mut().resize(&config, &book)?;
        }
        self.size = size;
        let view = Rect(0., 0., size.0, size.1);
        self.router.set_bounds(view);
        let s = self.session_mut();
        s.set_view(view);
        s.invalidate();
        Ok(())
    }

    /// A new device scale (the window moved to another display).
    pub fn set_scale(&mut self, device_scale: f64) {
        self.scale = sane_scale(device_scale);
        self.session_mut().invalidate();
    }

    /// One portable input event at the host's monotonic `now`. Pointer
    /// samples go through the shared router (capture, pinch, fallback);
    /// everything else is dispatched to the chart.
    pub fn input(&mut self, event: Event<'_>, now: Duration) -> Reply {
        let reply = match event {
            Event::Pointer(s) => {
                let router = &mut self.router;
                self.session
                    .as_mut()
                    .expect("live")
                    .apply(|c| router.route(c, s, now))
            }
            Event::Frame => return self.frame(now),
            e => self.session_mut().input(e, now),
        };
        self.sync_live();
        reply
    }

    /// True if the focused text card takes `key` with `modifiers`, so the
    /// host must not run a menu accelerator for it (see the module docs).
    pub fn takes_shortcut(&self, key: &str, modifiers: Modifiers) -> bool {
        let chart = self.chart();
        if chart.preview_open() {
            // M9: the open print preview is modal and owns its plain keys
            // (zoom, paper, Escape); Tab and Ctrl/Cmd/Alt keys stay the host's.
            return key != "Tab" && !(modifiers.command || modifiers.alt);
        }
        if !chart.text_focused() {
            return false;
        }
        if key == "Tab" {
            // Focus traversal stays the host's.
            return false;
        }
        if !(modifiers.command || modifiers.alt) {
            return true;
        }
        if modifiers.alt {
            return false;
        }
        // The text card's own Ctrl/Cmd keys (Ctrl/Cmd+P stays the host's).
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

    /// A key press (see the module docs for naming and routing). A reply
    /// that is not handled leaves the key to the host (a menu accelerator,
    /// focus traversal).
    pub fn key(&mut self, key: &str, modifiers: Modifiers, now: Duration) -> Reply {
        let reply = self.route_key(key, modifiers, now);
        self.sync_live();
        reply
    }

    fn route_key(&mut self, key: &str, m: Modifiers, now: Duration) -> Reply {
        let named = is_named(key);
        if self.chart().preview_open() {
            // M9: keys in the open preview belong to the preview; the ink
            // shortcuts stand aside. Cmd+P closes it, Cmd+[ and Cmd+] leave it.
            if m.command && !m.alt {
                return match key.to_ascii_lowercase().as_str() {
                    "p" => self.command(Command::PrintPreview, now),
                    "[" => self.command(Command::Previous, now),
                    "]" => self.command(Command::Next, now),
                    _ => Reply::default(),
                };
            }
            if m.alt || key == "Tab" {
                return Reply::default();
            }
            return self.session_mut().input(Event::Key(key), now);
        }
        if self.chart().text_focused() {
            if m.command && !m.alt && key.eq_ignore_ascii_case("p") {
                return self.command(Command::PrintPreview, now);
            }
            if !self.takes_shortcut(key, m) {
                return Reply::default();
            }
            let s = self.session_mut();
            return if m.command || m.alt || (named && m.shift && key != " ") {
                // Characters by their unshifted letter; named keys as named.
                let lower = if named {
                    key.to_owned()
                } else {
                    key.to_lowercase()
                };
                s.input(
                    Event::ModifiedKey {
                        key: &lower,
                        modifiers: m,
                    },
                    now,
                )
            } else {
                s.input(Event::Key(key), now)
            };
        }
        if named {
            if m.command || m.alt {
                return Reply::default();
            }
            return match key {
                "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Escape" => {
                    self.session_mut().input(Event::Key(key), now)
                }
                _ => Reply::default(),
            };
        }
        if m.command && !m.alt {
            match key.to_ascii_lowercase().as_str() {
                "p" => return self.command(Command::PrintPreview, now),
                "[" => return self.command(Command::Previous, now),
                "]" => return self.command(Command::Next, now),
                _ => {}
            }
        }
        let plain = !(m.command || m.alt || m.shift);
        if plain || (m.command && !m.alt) {
            let ink = self.chart().ink();
            if let Some(c) = crate::ink::shortcut(ink, key, m.command, m.shift) {
                return self.control(c);
            }
        }
        if !(m.command || m.alt) {
            // Shift is allowed so `+` (Shift+=) reaches the view.
            return self.session_mut().input(Event::Key(key), now);
        }
        Reply::default()
    }

    fn control(&mut self, c: Control) -> Reply {
        self.session_mut().apply(|chart| chart.control(c))
    }

    /// Keyboard focus moved into (`true`) or out of the area. Focus-out
    /// cancels every contact (no stroke or drag is left open), as the
    /// window host's blur does.
    pub fn focus(&mut self, focused: bool, now: Duration) -> Reply {
        self.focused = focused;
        let mut reply = Reply::default();
        if !focused {
            let router = &mut self.router;
            reply = self
                .session
                .as_mut()
                .expect("live")
                .apply(|c| router.cancel_all(c, now));
        }
        self.session_mut().invalidate();
        self.sync_live();
        reply
    }

    /// Run a catalog command (a menu item, a toolbar button). A command and
    /// its shortcut give the same state and the same drawing.
    pub fn command(&mut self, command: Command, now: Duration) -> Reply {
        let reply = self.run(command, now);
        self.sync_live();
        reply
    }

    fn run(&mut self, command: Command, now: Duration) -> Reply {
        let text = self.chart().text_focused();
        let s = self.session_mut();
        match command {
            Command::Show(card) => s.apply(|c| c.show_card(card, now)),
            Command::Next | Command::Previous => {
                match neighbour(s.chart(), command == Command::Next) {
                    Some(card) => s.apply(|c| c.show_card(card, now)),
                    None => Reply::default(),
                }
            }
            Command::ZoomIn => s.apply(|c| c.view_key("+", now)),
            Command::ZoomOut => s.apply(|c| c.view_key("-", now)),
            Command::ZoomActual => s.apply(|c| c.view_key("0", now)),
            Command::Zoom125 => s.apply(|c| c.view_key("z", now)),
            Command::Eased => s.apply(|c| c.view_key("i", now)),
            Command::PrintPreview => s.input(
                Event::ModifiedKey {
                    key: "p",
                    modifiers: Modifiers {
                        command: true,
                        ..Modifiers::NONE
                    },
                },
                now,
            ),
            Command::Undo | Command::Redo if text => s.input(
                Event::ModifiedKey {
                    key: "z",
                    modifiers: Modifiers {
                        command: true,
                        shift: command == Command::Redo,
                        alt: false,
                    },
                },
                now,
            ),
            Command::Undo => s.apply(|c| c.control(Control::Undo)),
            Command::Redo => s.apply(|c| c.control(Control::Redo)),
            Command::Clear => s.apply(|c| c.control(Control::Clear)),
            Command::Tool(t) => s.apply(|c| c.control(Control::Tool(t))),
            Command::Color(i) => match crate::commands::color(i) {
                Some(rgba) => s.apply(|c| c.control(Control::Color(rgba))),
                None => Reply::default(),
            },
            Command::Width(i) => match crate::commands::width(i) {
                Some(w) => s.apply(|c| c.control(Control::Width(w))),
                None => Reply::default(),
            },
            Command::Narrower | Command::Wider => {
                let key = if command == Command::Wider { "]" } else { "[" };
                match crate::ink::shortcut(s.chart().ink(), key, false, false) {
                    Some(ctl) => s.apply(|c| c.control(ctl)),
                    None => Reply::default(),
                }
            }
            Command::Smoothing => {
                let on = !s.chart().ink().smoothing;
                s.apply(|c| c.control(Control::Smoothing(on)))
            }
        }
    }

    /// Whether `command` can run now and whether its menu item is checked.
    pub fn command_state(&self, command: Command) -> CommandState {
        let chart = self.chart();
        let ink = chart.ink();
        let c = self.controls();
        let on = |checked| CommandState {
            enabled: true,
            checked,
        };
        let enabled = |enabled| CommandState {
            enabled,
            checked: false,
        };
        match command {
            Command::Show(Card::Document) => CommandState {
                enabled: chart.document_available(),
                checked: chart.document_open(),
            },
            Command::Show(card) => enabled(chart.card_top(card).is_some()),
            Command::Next => enabled(neighbour(chart, true).is_some()),
            Command::Previous => enabled(neighbour(chart, false).is_some()),
            Command::ZoomIn | Command::ZoomOut | Command::ZoomActual => enabled(true),
            Command::Zoom125 => on(chart.transform().scale == 1.25),
            Command::Eased => on(chart.eased()),
            Command::PrintPreview => on(chart.preview_open()),
            Command::Tool(t) => on(ink.tool == t),
            Command::Color(i) => CommandState {
                enabled: i < PALETTE.len(),
                checked: c.color == Some(i),
            },
            Command::Width(i) => CommandState {
                enabled: i < WIDTHS.len(),
                checked: c.width == Some(i),
            },
            Command::Narrower => enabled(ink.width > WIDTHS[0]),
            Command::Wider => enabled(ink.width < WIDTHS[WIDTHS.len() - 1]),
            Command::Smoothing => on(ink.smoothing),
            Command::Undo => enabled(c.can_undo),
            Command::Redo => enabled(c.can_redo),
            Command::Clear => enabled(!ink.strokes().is_empty()),
        }
    }

    /// What the host's controls show now.
    pub fn controls(&self) -> ControlState {
        let chart = self.chart();
        let ink = chart.ink();
        let text = chart.text().filter(|_| chart.text_focused());
        let (can_undo, can_redo) = match text {
            Some(t) => {
                let (u, r) = t.undo_depth();
                (u > 0, r > 0)
            }
            None => (ink.can_undo(), ink.can_redo()),
        };
        let focused = match text.and_then(|t| t.focus) {
            Some(block) => Some(FocusedChild::Text { block }),
            None => chart.desk().and_then(|d| d.focus()).map(FocusedChild::Desk),
        };
        ControlState {
            card: chart.current_card(),
            zoom_percent: chart.transform().scale * 100.,
            tool: ink.tool,
            color: PALETTE.iter().position(|c| *c == ink.color),
            width: WIDTHS.iter().position(|w| *w == ink.width),
            smoothing: ink.smoothing,
            can_undo,
            can_redo,
            eased: chart.eased(),
            print_preview: chart.preview_open(),
            document: chart.document_open(),
            has_focus: self.focused,
            focused,
        }
    }

    /// The accessibility tree now (bounds in the area's logical units).
    pub fn access_tree(&self) -> AccessTree {
        let mut tree = AccessTree::new();
        self.chart().access(&mut tree);
        tree
    }

    /// Run an assistive technology's action on node `id`.
    pub fn access_action(&mut self, id: AccessId, action: AccessAction, now: Duration) -> Reply {
        let reply = self
            .session_mut()
            .apply(|c| c.on_access_action(id, action, now));
        self.sync_live();
        reply
    }

    /// Deliver a frame callback. A host schedules one only while
    /// [DrawingArea::wants_frame]; otherwise this does nothing.
    pub fn frame(&mut self, now: Duration) -> Reply {
        let reply = self.session_mut().frame(now);
        self.sync_live();
        reply
    }

    /// True while an animation wants another frame.
    pub fn wants_frame(&self) -> bool {
        self.session().wants_frame()
    }

    /// True once if the area needs repainting; clears the flag.
    pub fn take_redraw(&mut self) -> bool {
        self.session_mut().take_redraw()
    }

    /// Paint into the host's own surface with `painter` (already scaled to
    /// logical units), lending `offscreen` for cache refreshes. The host
    /// clears the backdrop; the area draws the page only.
    pub fn render_with(
        &mut self,
        painter: &mut dyn Painter,
        offscreen: &mut dyn Offscreen,
    ) -> Result<(), String> {
        self.refresh_caches(offscreen)?;
        self.render(painter);
        Ok(())
    }

    /// The first half of [DrawingArea::render_with]: bring the caches up to
    /// date in `offscreen` (a host's GPU offscreen, e.g. the web's
    /// `GlSurface::offscreen`) at the area's device scale.
    pub fn refresh_caches(&mut self, offscreen: &mut dyn Offscreen) -> Result<(), String> {
        let scale = self.scale;
        self.session_mut()
            .refresh_caches(offscreen, scale)
            .map_err(|e| format!("offscreen: {e}"))?;
        self.sync_live();
        Ok(())
    }

    /// The second half of [DrawingArea::render_with]: draw the page with
    /// `painter` (already scaled to logical units). Call
    /// [DrawingArea::refresh_caches] first in the same pass.
    pub fn render(&self, painter: &mut dyn Painter) {
        self.session().chart().render(painter);
    }

    /// Draw a frame on the CPU into the area's kept raster surface and
    /// buffer, at [DrawingArea::pixel_size].
    pub fn render_rgba(&mut self) -> Result<Frame<'_>, String> {
        let began = Instant::now();
        let (w, h) = self.pixel_size();
        if self
            .surface
            .as_ref()
            .is_none_or(|s| (s.width(), s.height()) != (w, h))
        {
            self.surface = None;
            self.surface = Some(
                RasterSurface::new(w, h, self.scale).ok_or("could not create a raster surface")?,
            );
        }
        {
            let mut offscreen = self.pool.raster(&self.book);
            let session = self.session.as_mut().expect("live");
            session
                .refresh_caches(&mut offscreen, self.scale)
                .map_err(|e| format!("offscreen: {e}"))?;
        }
        let surface = self.surface.as_mut().expect("created above");
        surface.clear(BACKDROP);
        {
            let mut painter = surface.painter(&self.book);
            self.session
                .as_ref()
                .expect("live")
                .chart()
                .render(&mut painter);
        }
        let errors = surface.take_errors();
        if !errors.is_empty() {
            return Err(format!("paint errors: {errors:?}"));
        }
        // Read premultiplied: the frame is opaque, so the bytes are the
        // unpremultiplied ones without dividing every pixel by its alpha.
        surface.read_premul_rgba_into(&mut self.buffer);
        self.session_mut().drew(began.elapsed());
        self.sync_live();
        Ok(Frame {
            width: w,
            height: h,
            data: &self.buffer,
        })
    }

    /// The host's frame counters (frames requested and drawn, draw times).
    pub fn stats(&self) -> &crate::host::Stats {
        &self.session().stats
    }

    /// Release everything the area holds and report it. Dropping the area
    /// releases the same resources.
    pub fn dispose(mut self) -> DisposeReport {
        let began = Instant::now();
        let held = self.held_counts();
        self.release();
        DisposeReport {
            took: began.elapsed(),
            offscreen_left: self.pool.stats().live_surfaces,
            held,
        }
    }

    fn held_counts(&self) -> LiveCounts {
        LiveCounts {
            areas: usize::from(self.session.is_some()),
            raster_surfaces: usize::from(self.held.raster),
            offscreen_surfaces: self.held.offscreen,
            cache_entries: self.held.entries,
            cache_bytes: self.held.bytes,
        }
    }

    /// After an escape-hatch guard: repaint, one frame, sync [live].
    fn after_escape(&mut self) {
        if let Some(s) = self.session.as_mut() {
            s.absorb(Reply {
                redraw: true,
                next_frame: true,
                ..Reply::default()
            });
        }
        self.sync_live();
    }

    /// Bring this area's share of [live] up to date.
    fn sync_live(&mut self) {
        let Some(s) = &self.session else { return };
        let (entries, bytes) = s.chart().document_stats().map_or((0, 0), |d| {
            (
                d.layout_cache.entries + d.page_cache.entries,
                d.layout_cache.bytes + d.page_cache.bytes,
            )
        });
        let now = Held {
            raster: self.surface.is_some(),
            offscreen: self.pool.stats().live_surfaces,
            entries,
            bytes,
        };
        let was = self.held;
        adjust(&RASTER, usize::from(was.raster), usize::from(now.raster));
        adjust(&OFFSCREEN, was.offscreen, now.offscreen);
        adjust(&CACHE_ENTRIES, was.entries, now.entries);
        adjust(&CACHE_BYTES, was.bytes, now.bytes);
        self.held = now;
    }

    fn release(&mut self) {
        if self.session.is_none() {
            return;
        }
        self.session = None;
        self.surface = None;
        self.buffer = Vec::new();
        let was = self.held;
        adjust(&RASTER, usize::from(was.raster), 0);
        adjust(&OFFSCREEN, was.offscreen, self.pool.stats().live_surfaces);
        adjust(&CACHE_ENTRIES, was.entries, 0);
        adjust(&CACHE_BYTES, was.bytes, 0);
        self.held = Held {
            offscreen: self.pool.stats().live_surfaces,
            ..Held::default()
        };
        AREAS.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Drop for DrawingArea {
    fn drop(&mut self) {
        self.release();
        // Anything still counted (an image kept outside the area) leaves the
        // process count with the pool.
        adjust(&OFFSCREEN, self.held.offscreen, 0);
        self.held.offscreen = 0;
    }
}

/// How an area lays its page out. The default follows the area's width
/// ([page_width]) at [LYRIC_SIZE], the interactive window's layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaLayout {
    /// `None` wraps to [page_width] of the area; `Some(w)` wraps to `w`
    /// whatever the area's size.
    pub page_width: Option<f64>,
    /// Lyric font size in points.
    pub lyric_size: f64,
}

impl Default for AreaLayout {
    fn default() -> Self {
        Self {
            page_width: None,
            lyric_size: LYRIC_SIZE,
        }
    }
}

impl AreaLayout {
    /// A fixed page width at `lyric_size`.
    pub fn fixed(page_width: f64, lyric_size: f64) -> Self {
        Self {
            page_width: Some(page_width),
            lyric_size,
        }
    }

    fn sane(self) -> Self {
        Self {
            page_width: self.page_width.filter(|w| w.is_finite() && *w > 0.),
            lyric_size: if self.lyric_size.is_finite() && self.lyric_size > 0. {
                self.lyric_size
            } else {
                LYRIC_SIZE
            },
        }
    }

    /// The page width in an area `logical_width` wide.
    pub fn width(&self, logical_width: f64) -> f64 {
        self.page_width.unwrap_or_else(|| page_width(logical_width))
    }

    fn config(&self, logical_width: f64) -> ChartConfig<'static> {
        ChartConfig::bundled(self.width(logical_width), self.lyric_size)
    }
}

/// [DrawingArea::chart_mut]'s guard. Derefs to the chart; on drop the area
/// repaints, runs one frame and syncs [live].
pub struct ChartMut<'a> {
    area: &'a mut DrawingArea,
}

impl Deref for ChartMut<'_> {
    type Target = FixtureChart;
    fn deref(&self) -> &FixtureChart {
        self.area.chart()
    }
}

impl DerefMut for ChartMut<'_> {
    fn deref_mut(&mut self) -> &mut FixtureChart {
        self.area.session_mut().chart_mut()
    }
}

impl Drop for ChartMut<'_> {
    fn drop(&mut self) {
        self.area.after_escape();
    }
}

/// [DrawingArea::router_mut]'s guard. Derefs to the router; syncs on drop
/// like [ChartMut].
pub struct RouterMut<'a> {
    area: &'a mut DrawingArea,
}

impl Deref for RouterMut<'_> {
    type Target = PointerRouter;
    fn deref(&self) -> &PointerRouter {
        &self.area.router
    }
}

impl DerefMut for RouterMut<'_> {
    fn deref_mut(&mut self) -> &mut PointerRouter {
        &mut self.area.router
    }
}

impl Drop for RouterMut<'_> {
    fn drop(&mut self) {
        self.area.after_escape();
    }
}

fn sane_scale(s: f64) -> f64 {
    if s.is_finite() && s > 0. {
        s
    } else {
        1.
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

/// The card after (or before) the one in view, among those shown.
fn neighbour(chart: &FixtureChart, next: bool) -> Option<Card> {
    let cards: Vec<Card> = Card::PAGE_ORDER
        .into_iter()
        .filter(|c| chart.card_top(*c).is_some())
        .collect();
    let here = chart.current_card();
    let i = cards.iter().position(|c| *c == here)?;
    if next {
        cards.get(i + 1).copied()
    } else {
        i.checked_sub(1).map(|j| cards[j])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics::recording;
    use stavro_graphics_skia::fonts::bundled;

    fn area(size: (f64, f64), width: Option<f64>) -> DrawingArea {
        let layout = AreaLayout {
            page_width: width,
            ..AreaLayout::default()
        };
        DrawingArea::with_layout(size, 1., bundled::book().unwrap(), layout).unwrap()
    }

    #[test]
    fn a_fixed_page_width_survives_resizes() {
        let _g = exclusive();
        let mut a = area((900., 600.), Some(768.));
        assert_eq!(a.page_width(), 768.);
        let page = a.chart().page_size();
        a.resize(500., 400.).unwrap();
        assert_eq!(a.page_width(), 768.);
        assert_eq!(a.chart().page_size(), page);
        let mut b = area((900., 600.), None);
        assert_eq!(b.page_width(), page_width(900.));
        b.resize(500., 400.).unwrap();
        assert_eq!(b.page_width(), page_width(500.));
    }

    #[test]
    fn a_rewrap_keeps_the_document_and_preview() {
        let _g = exclusive();
        let now = Duration::from_secs(1);
        let mut a = area((1048., 700.), None);
        a.resize(500., 700.).unwrap();
        assert!(
            a.chart().document_available(),
            "rewrapped chart lost the measure"
        );
        assert!(a.command(Command::Show(Card::Document), now).handled);
        a.resize(900., 700.).unwrap();
        assert!(a.chart().document_open(), "rewrap closed the document");
        a.command(Command::Show(Card::Document), now);
        a.command(Command::PrintPreview, now);
        a.resize(700., 700.).unwrap();
        assert!(a.chart().preview_open(), "rewrap closed the preview");
    }

    #[test]
    fn keys_in_the_open_preview_belong_to_the_preview() {
        let _g = exclusive();
        let now = Duration::from_secs(1);
        let none = Modifiers::default();
        let cmd = Modifiers {
            command: true,
            ..Modifiers::default()
        };
        let mut a = area((1048., 700.), None);
        let tool = a.controls().tool;
        assert!(!a.takes_shortcut("e", none), "closed: e is the host's");
        a.key("p", cmd, now);
        assert!(a.chart().preview_open());
        // Plain keys are the preview's; the host must withdraw accelerators.
        for k in ["p", "e", "h", "+", "a"] {
            assert!(a.takes_shortcut(k, none), "{k} not taken in the preview");
        }
        assert!(!a.takes_shortcut("p", cmd), "Cmd+P stays the host's");
        assert!(!a.takes_shortcut("Tab", none), "Tab stays the host's");
        for k in ["p", "e", "h"] {
            assert!(a.key(k, none, now).handled, "{k} not handled");
            assert_eq!(
                a.controls().tool,
                tool,
                "{k} changed the pen in the preview"
            );
        }
        let zoom = |a: &DrawingArea| a.chart().preview().map(|p| p.zoom);
        let before = zoom(&a);
        a.key(
            "+",
            Modifiers {
                shift: true,
                ..none
            },
            now,
        );
        assert!(zoom(&a) > before, "+ did not zoom the preview");
        a.key("0", none, now);
        assert_eq!(zoom(&a), before, "0 did not reset the preview");
        a.key("Escape", none, now);
        assert!(!a.chart().preview_open(), "Escape did not close it");
        a.key("e", none, now);
        assert_eq!(
            a.controls().tool,
            Tool::Eraser,
            "closed: e picks the eraser"
        );
    }

    #[test]
    fn render_with_is_refresh_then_render() {
        let _g = exclusive();
        let mut a = area((1048., 700.), None);
        let mut one = recording::Surface::default();
        a.render_with(&mut one.painter(), &mut recording::Offscreen::default())
            .unwrap();
        let mut two = recording::Surface::default();
        a.refresh_caches(&mut recording::Offscreen::default())
            .unwrap();
        a.render(&mut two.painter());
        assert_eq!(
            format!("{:?}", recording::flatten(&one.ops)).len(),
            format!("{:?}", recording::flatten(&two.ops)).len()
        );
        assert_eq!(one.ops.len(), two.ops.len());
    }

    #[test]
    fn frames_are_opaque_so_premultiplied_bytes_are_unpremultiplied() {
        let _g = exclusive();
        let mut a = area((1048., 700.), None);
        let opaque = |f: Frame<'_>| f.data.iter().skip(3).step_by(4).all(|&a| a == 255);
        assert!(opaque(a.render_rgba().unwrap()));
        a.chart_mut().show_card(Card::Board, Duration::from_secs(1));
        let mut now = Duration::from_secs(1);
        for _ in 0..200 {
            if !a.wants_frame() {
                break;
            }
            now += Duration::from_millis(16);
            a.frame(now);
            assert!(opaque(a.render_rgba().unwrap()));
        }
    }

    #[test]
    fn escape_hatches_keep_the_area_coherent() {
        let _g = exclusive();
        let base = live();
        let mut a = area((1048., 700.), None);
        a.render_rgba().unwrap();
        while a.take_redraw() {}
        {
            let mut chart = a.chart_mut();
            chart.show_card(Card::Board, Duration::from_secs(1));
        }
        assert!(a.take_redraw(), "chart_mut schedules a repaint");
        assert!(a.wants_frame());
        let mut now = Duration::from_secs(1);
        for _ in 0..200 {
            if !a.wants_frame() {
                break;
            }
            now += Duration::from_millis(16);
            a.frame(now);
        }
        assert!(!a.wants_frame(), "the area rests again");
        a.render_rgba().unwrap();
        assert!(a.offscreen_stats().renders > 0);
        assert_eq!(
            live().offscreen_surfaces,
            base.offscreen_surfaces + a.offscreen_stats().live_surfaces
        );
        {
            let router = a.router_mut();
            let _ = router.active();
        }
        let r = a.apply(|chart, router| router.cancel_all(chart, now));
        assert!(!r.capture);
        drop(a);
        assert_eq!(live(), base);
    }

    /// The replay fixtures through the area as a host drives it: `frame`
    /// lines only when the area asked for one, everything else through
    /// [DrawingArea::apply]. Each must end where the unconditional M3 path
    /// ends (viewport, ink, motion). The viewport fixture's last frame
    /// follows an immediate zoom, whose completion only a requested frame
    /// reports.
    #[test]
    fn replay_fixtures_through_requested_frames() {
        use crate::replay::{self, Line};
        let _g = exclusive();
        let book = bundled::book().unwrap();
        for (name, script, _) in replay::FIXTURES {
            let mut want = replay::Replayer::new(&book).unwrap();
            want.run(script).unwrap();
            let layout = AreaLayout::fixed(replay::PAGE_WIDTH, replay::LYRIC_SIZE);
            let mut a = DrawingArea::with_layout(replay::VIEW, 1., book.clone(), layout).unwrap();
            let mut skipped = 0;
            for line in replay::parse_script(script).unwrap() {
                match line {
                    Line::Frame(ms) => {
                        if a.wants_frame() {
                            a.frame(replay::time(ms));
                        } else {
                            skipped += 1;
                        }
                    }
                    l => {
                        a.apply(|c, r| replay::apply(c, r, &l));
                    }
                }
            }
            assert_eq!(
                replay::viewport_summary(a.chart()),
                replay::viewport_summary(&want.chart),
                "{name}: viewport ({skipped} frames not requested)"
            );
            assert_eq!(
                replay::ink_summary(a.chart()),
                replay::ink_summary(&want.chart),
                "{name}: ink"
            );
            if name == "viewport" {
                let v = replay::viewport_summary(a.chart());
                assert_eq!(v["finished"], 40, "{v:#}");
            }
            // At rest afterwards: no frame requested.
            let mut now = replay::time(10_000.);
            for _ in 0..10 {
                if a.wants_frame() {
                    now += Duration::from_millis(16);
                    a.frame(now);
                }
            }
            assert!(!a.wants_frame(), "{name}: rests");
        }
    }
}
