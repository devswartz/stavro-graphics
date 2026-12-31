//! UniFFI edge crate: the demo [FixtureChart] view as one small object API
//! for native Swift hosts (an AppKit `NSView` on macOS, a UIKit `UIView`
//! wrapped for SwiftUI on iPad).
//!
//! # Why this crate is not `forbid(unsafe_code)`
//!
//! UniFFI's proc macros (`setup_scaffolding!`, `#[uniffi::export]`,
//! `derive(uniffi::Record)` …) expand to `extern "C"` functions and pointer
//! handling, which are `unsafe` code. `forbid` would reject that expansion,
//! and `forbid` cannot be relaxed by the generated `#[allow]`s. This is the
//! one crate where `docs/REVISIONS.md` allows unsafe code, and only the
//! generated kind: the hand-written code below is checked with
//! `#![deny(unsafe_code)]`, which still rejects any `unsafe` written here.
//! All portable crates keep `forbid(unsafe_code)` and know nothing about
//! UniFFI.
//!
//! # Threading
//!
//! Skia's surfaces and font collections are not `Send`, but a UniFFI object
//! must be `Send + Sync`. Rather than assert thread safety with `unsafe impl`,
//! each [ChartEngine] owns a worker thread that holds every Skia object; a
//! call sends a job over a channel and waits for its answer. The engine can
//! be called from any thread (the apps use the main thread), and dropping it
//! stops the worker. If the worker dies (a panic), input calls return an
//! empty [Reply] and fallible calls return [EngineError::Stopped], so the
//! failure is visible instead of silently ignored.
//!
//! # Coordinates and time
//!
//! Input points are logical view points (AppKit/UIKit points, top-left
//! origin, y down); the host never converts them to pixels. `device_scale`
//! maps points to the pixels of the rendered frame. Times are seconds on the
//! host's monotonic clock (`ProcessInfo.systemUptime`, `CACurrentMediaTime`,
//! `NSEvent.timestamp`, `UITouch.timestamp`); input and frames must use the
//! same clock.
#![deny(unsafe_code)]

use stavro_application::{dispatch, Event, PointerId, PointerRouter, Stats};
use stavro_graphics::{self as graphics, Damage, Point, WorkMeter};
use stavro_graphics_chart::area::{AreaLayout, ChartArea};
use stavro_graphics_chart::chart::{self as chart, IPAD_PORTRAIT, MAC_WINDOW};
use stavro_graphics_chart::export;
use stavro_graphics_chart::ink::{self, Control};
use stavro_graphics_chart::replay;
use stavro_graphics_skia::{
    fonts::bundled, purge_caches, FontBook, OffscreenPool, PixelRect, RetainedError, RetainedFrame,
};
use std::sync::mpsc;
use std::time::{Duration, Instant};

uniffi::setup_scaffolding!();

mod app;
pub use app::*;
mod input;
pub use input::*;

/// Lyric size in the interactive hosts (points per em).
const LYRIC_SIZE: f64 = 16.;
/// The narrowest page the chart will wrap to.
const MIN_PAGE_WIDTH: f64 = 240.;
/// Largest frame edge in pixels.
const MAX_PIXELS: f64 = 16384.;
/// Neutral background around the page.
const BACKGROUND: graphics::Rgba = [226, 224, 220, 255];

/// How wide the chart page is laid out.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum PageWidth {
    /// 768 points, the iPad portrait fixture width.
    IpadPortrait,
    /// 1000 points, the Mac window fixture width.
    MacWindow,
    /// A fixed width in points.
    Fixed { width: f64 },
    /// The view width minus 48 points; the chart re-wraps on resize.
    FollowView,
}

/// What the host should do after an input or frame. Each true flag is a
/// request; false never cancels an earlier one. A host can coalesce
/// repaints. While `wants_frame` is true the host drives display-link frames
/// and calls [ChartEngine::frame]; when a frame reply says false it stops.
/// `capture` is set when a pointer down started ink: UIKit and AppKit
/// already deliver every later sample of that touch or drag to the view
/// (implicit capture), so the host only has to keep sending them, also
/// outside the view's bounds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Record)]
pub struct Reply {
    pub handled: bool,
    pub repaint: bool,
    pub wants_frame: bool,
    pub capture: bool,
}

impl Reply {
    fn merge(self, other: Reply) -> Reply {
        Reply {
            handled: self.handled || other.handled,
            repaint: self.repaint || other.repaint,
            wants_frame: self.wants_frame || other.wants_frame,
            capture: self.capture || other.capture,
        }
    }
}

impl From<stavro_application::Reply> for Reply {
    fn from(r: stavro_application::Reply) -> Self {
        Reply {
            handled: r.handled,
            repaint: r.redraw,
            wants_frame: r.next_frame,
            capture: r.capture,
        }
    }
}

/// What [ChartEngine::purge] released.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Record)]
pub struct PurgeReport {
    /// Offscreen surfaces freed: the cached page images of the document,
    /// board, desk and book.
    pub released_surfaces: u32,
    /// Cached page layouts of the open document dropped.
    pub released_layouts: u32,
}

/// One rendered frame: tightly packed RGBA8 rows, top row first, sRGB.
/// Every pixel is opaque, so premultiplied and straight alpha agree (use
/// `CGImageAlphaInfo.premultipliedLast` or `.noneSkipLast`).
#[derive(Debug, Clone, uniffi::Record)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub bytes_per_row: u32,
    pub device_scale: f64,
    pub rgba: Vec<u8>,
}

/// One pinch or magnify sample: a relative factor about a focal point.
/// Hosts send every OS sample in order, with its own time, even when many
/// arrive between two repaints.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ZoomSample {
    /// Relative scale since the previous sample (1.0 = no change).
    pub factor: f64,
    pub focal_x: f64,
    pub focal_y: f64,
    pub time: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PointerKind {
    Mouse,
    Touch,
    Pen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PointerPhase {
    Down,
    Move,
    Up,
    Cancel,
}

/// One pointer sample in view points. Send coalesced samples (UIKit
/// `coalescedTouches(for:)`, every AppKit drag event) in order, each with
/// its own time. `id` stays the same for one contact from down to up.
/// Optional fields are `nil` when the device does not report them:
/// `pressure` is 0 through 1 (`UITouch.force / maximumPossibleForce`,
/// `NSEvent.pressure` for tablet events); `altitude` and `azimuth` are
/// radians (`altitudeAngle`, `azimuthAngle(in:)`).
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PointerSample {
    pub id: u64,
    pub kind: PointerKind,
    pub phase: PointerPhase,
    pub x: f64,
    pub y: f64,
    pub time: f64,
    pub pressure: Option<f64>,
    pub altitude: Option<f64>,
    pub azimuth: Option<f64>,
    /// The pen's eraser end (Apple Pencil has none; Wacom tablets on macOS do).
    pub eraser: bool,
    /// Keyboard modifiers held with the sample (M8: Shift extends a text
    /// selection). `command` is Cmd on Apple platforms.
    #[uniffi(default = false)]
    pub shift: bool,
    #[uniffi(default = false)]
    pub alt: bool,
    #[uniffi(default = false)]
    pub command: bool,
}

impl PointerSample {
    fn portable(&self) -> stavro_application::PointerSample {
        let mut s = stavro_application::PointerSample::new(
            PointerId(self.id),
            match self.kind {
                PointerKind::Mouse => stavro_application::PointerKind::Mouse,
                PointerKind::Touch => stavro_application::PointerKind::Touch,
                PointerKind::Pen => stavro_application::PointerKind::Pen,
            },
            match self.phase {
                PointerPhase::Down => stavro_application::PointerPhase::Down,
                PointerPhase::Move => stavro_application::PointerPhase::Move,
                PointerPhase::Up => stavro_application::PointerPhase::Up,
                PointerPhase::Cancel => stavro_application::PointerPhase::Cancel,
            },
            Point(self.x, self.y),
        );
        s.pressure = self.pressure;
        if let (Some(altitude), Some(azimuth)) = (self.altitude, self.azimuth) {
            s.tilt = Some(stavro_application::Tilt { altitude, azimuth });
        }
        s.eraser = self.eraser;
        s.with_modifiers(stavro_application::Modifiers {
            shift: self.shift,
            alt: self.alt,
            command: self.command,
        })
    }
}

/// A point in view points (predicted touches).
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ViewPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum InkTool {
    Select,
    Pen,
    Highlighter,
    Eraser,
}

impl InkTool {
    fn demo(self) -> ink::Tool {
        match self {
            InkTool::Select => ink::Tool::Select,
            InkTool::Pen => ink::Tool::Pen,
            InkTool::Highlighter => ink::Tool::Highlighter,
            InkTool::Eraser => ink::Tool::Eraser,
        }
    }
    fn from_demo(t: ink::Tool) -> Self {
        match t {
            ink::Tool::Select => InkTool::Select,
            ink::Tool::Pen => InkTool::Pen,
            ink::Tool::Highlighter => InkTool::Highlighter,
            ink::Tool::Eraser => InkTool::Eraser,
        }
    }
}

/// A native control changed (toolbar, menu, shortcut).
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum InkControl {
    Tool {
        tool: InkTool,
    },
    /// Pen colour, 0 through 255 per channel.
    Color {
        r: u8,
        g: u8,
        b: u8,
    },
    /// Nominal width in page points for the current ink tool.
    Width {
        width: f64,
    },
    Smoothing {
        on: bool,
    },
    Undo,
    Redo,
    Clear,
}

/// A pen colour offered by the controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct InkColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// A rectangle in logical points.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TextRole {
    Title,
    Section,
    Chord,
    Lyric,
    Staff,
}

/// One piece of chart text for VoiceOver, in reading order, with its bounds
/// in logical view points at the current zoom and pan. `visible` is false
/// when the element lies wholly outside the view.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TextElement {
    pub role: TextRole,
    pub text: String,
    pub bounds: Bounds,
    pub visible: bool,
}

/// A snapshot for toolbars, tests and diagnostics.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EngineState {
    pub zoom: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub page_width: f64,
    pub page_height: f64,
    pub view_width: f64,
    pub view_height: f64,
    pub device_scale: f64,
    pub pixel_width: u32,
    pub pixel_height: u32,
    /// True while the highlight fade runs (the host should be driving frames).
    pub animating: bool,
    pub selected_word: Option<String>,
    pub ink_strokes: u32,
    pub tool: InkTool,
    pub pen_color: InkColor,
    pub pen_width: f64,
    pub smoothing: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Contacts currently down.
    pub active_pointers: u32,
    /// Chart layouts so far (1 after creation; +1 per re-wrap).
    pub layouts: u64,
    /// Frames rendered so far.
    pub renders: u64,
    /// The M8 text card has keyboard focus: send keys with
    /// [ChartEngine::text_key] and keep the ink shortcuts out of the way.
    pub text_focused: bool,
    /// The M9 print preview is open: it takes zoom, pan, `+` `-` `0`, `a`
    /// (paper) and `Escape`; pointers do not ink.
    pub preview_open: bool,
    /// The M9 page's paper (`letter` or `a4`).
    pub paper: String,
}

/// A saved print sheet.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PdfExport {
    pub path: String,
    pub bytes: u64,
    pub page_width: f64,
    pub page_height: f64,
    pub word: String,
    pub upper: Bounds,
    pub lower: Bounds,
    /// The same JSON line `stavro-graphics-demo --export-pdf` prints, which
    /// `scripts/validate-pdf.py` reads.
    pub summary_json: String,
}

/// A bundled face as loaded by the backend.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FontInfo {
    pub label: String,
    pub family: String,
    pub glyphs: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Error)]
pub enum EngineError {
    /// A bundled font did not load.
    Fonts { message: String },
    /// The chart did not lay out.
    Layout { message: String },
    /// A size or scale was zero, negative, non-finite or too large.
    InvalidSize { message: String },
    /// The renderer reported errors (for example a missing glyph).
    Render { message: String },
    /// Writing or validating the PDF failed.
    Export { message: String },
    /// The engine's worker thread is gone.
    Stopped,
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::Fonts { message } => write!(f, "fonts: {message}"),
            EngineError::Layout { message } => write!(f, "layout: {message}"),
            EngineError::InvalidSize { message } => write!(f, "invalid size: {message}"),
            EngineError::Render { message } => write!(f, "render: {message}"),
            EngineError::Export { message } => write!(f, "export: {message}"),
            EngineError::Stopped => write!(f, "the engine worker has stopped"),
        }
    }
}

impl std::error::Error for EngineError {}

/// Monotonic seconds to the view's time base. Negative or non-finite times
/// are rejected (the input is reported unhandled).
fn time(seconds: f64) -> Option<Duration> {
    Duration::try_from_secs_f64(seconds).ok()
}

fn bounds(r: graphics::Rect) -> Bounds {
    Bounds {
        x: r.0,
        y: r.1,
        width: r.2,
        height: r.3,
    }
}

fn region((x, y, width, height): (f64, f64, f64, f64)) -> Bounds {
    Bounds {
        x,
        y,
        width,
        height,
    }
}

/// The state the worker thread owns. Everything Skia lives here.
///
/// M11: the chart is the shared [ChartArea] (the same control the GTK,
/// Win32 and web hosts embed): input, keys, commands, focus, control state
/// and the accessibility tree all go through it. The engine keeps its own
/// window frame and offscreen pool (its frames are the M0 pixels on
/// [BACKGROUND], and `offscreen_summary` reports that pool), and paints
/// with the area's two-step `refresh_caches` / `render`: only what changed
/// since the last frame, to the pixels of a full repaint.
struct Inner {
    book: FontBook,
    area: ChartArea,
    view: (f64, f64),
    scale: f64,
    frame: RetainedFrame,
    /// The pixels of the last frame handed out, 0 before the first.
    frame_pixels: u64,
    /// M5: the board's page caches render into surfaces from this pool.
    offscreen: OffscreenPool,
    layouts: u64,
    renders: u64,
    /// The next frame must be drawn whole.
    repaint_all: bool,
    /// What the frames and the caches cost, counted apart, and how long
    /// each frame took to draw.
    work: Meters,
    stats: Stats,
    /// M11 live counts: this worker, its window surface, its offscreens.
    _worker: app::Live,
    surface_live: Option<app::Live>,
    offscreens_counted: i64,
}

#[derive(Default)]
struct Meters {
    frames: WorkMeter,
    caches: WorkMeter,
}

impl Meters {
    /// An empty window frame that counts here.
    fn frame(&self) -> RetainedFrame {
        let mut frame = RetainedFrame::default();
        frame.set_meter(Some(self.frames.clone()));
        frame
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        app::LIVE_OFFSCREENS
            .fetch_sub(self.offscreens_counted, std::sync::atomic::Ordering::SeqCst);
    }
}

fn check_view(width: f64, height: f64, scale: f64) -> Result<(u32, u32), EngineError> {
    let ok = |v: f64| v.is_finite() && v > 0.;
    if !(ok(width) && ok(height) && ok(scale)) {
        return Err(EngineError::InvalidSize {
            message: format!("view {width} x {height} pt at scale {scale}"),
        });
    }
    let (pw, ph) = ((width * scale).ceil(), (height * scale).ceil());
    if pw > MAX_PIXELS || ph > MAX_PIXELS {
        return Err(EngineError::InvalidSize {
            message: format!("{pw} x {ph} px exceeds {MAX_PIXELS} px"),
        });
    }
    Ok((pw as u32, ph as u32))
}

/// The area layout for a page width: the fixed fixture widths, or the
/// area's own follow-the-view rule (the view minus [FOLLOW_MARGIN], never
/// narrower than the core's `area::MIN_PAGE_WIDTH`).
fn layout(page: PageWidth) -> Result<AreaLayout, EngineError> {
    let w = match page {
        PageWidth::IpadPortrait => IPAD_PORTRAIT.1,
        PageWidth::MacWindow => MAC_WINDOW.1,
        PageWidth::Fixed { width } => width,
        PageWidth::FollowView => return Ok(AreaLayout::default()),
    };
    if !(w.is_finite() && w >= MIN_PAGE_WIDTH) {
        return Err(EngineError::InvalidSize {
            message: format!("page width {w} pt (minimum {MIN_PAGE_WIDTH})"),
        });
    }
    Ok(AreaLayout::fixed(w, LYRIC_SIZE))
}

impl Inner {
    fn new(page: PageWidth, width: f64, height: f64, scale: f64) -> Result<Self, EngineError> {
        check_view(width, height, scale)?;
        let book = bundled::book().map_err(|e| EngineError::Fonts {
            message: e.to_string(),
        })?;
        // M8: the area's text card measures with the same shaping it
        // renders with (the area sets that up from the book).
        let area = ChartArea::with_layout((width, height), scale, book.clone(), layout(page)?)
            .map_err(|e| EngineError::Layout {
                message: e.to_string(),
            })?;
        let work = Meters::default();
        let frame = work.frame();
        let mut offscreen = OffscreenPool::new();
        offscreen.set_meter(Some(work.caches.clone()));
        Ok(Self {
            book,
            area,
            view: (width, height),
            scale,
            frame,
            frame_pixels: 0,
            offscreen,
            layouts: 1,
            renders: 0,
            repaint_all: true,
            work,
            stats: Stats::default(),
            _worker: app::Live::new(&app::LIVE_WORKERS),
            surface_live: None,
            offscreens_counted: 0,
        })
    }

    fn resize(&mut self, width: f64, height: f64, scale: f64) -> Result<Reply, EngineError> {
        check_view(width, height, scale)?;
        let changed = (width, height, scale) != (self.view.0, self.view.1, self.scale);
        let before = self.area.page_width();
        self.area
            .resize(width, height)
            .map_err(|e| EngineError::Layout {
                message: e.to_string(),
            })?;
        if self.area.page_width() != before {
            self.layouts += 1;
        }
        if scale != self.scale {
            self.area.set_scale(scale);
        }
        self.view = (width, height);
        self.scale = scale;
        Ok(Reply {
            handled: true,
            repaint: changed,
            ..Reply::default()
        })
    }

    fn render(&mut self) -> Result<Frame, EngineError> {
        let began = Instant::now();
        let (width, height) = check_view(self.view.0, self.view.1, self.scale)?;
        // M5: re-render stale offscreen caches first (usually nothing; only
        // while the image board is in view).
        let cached = self.offscreen.stats().renders;
        let refreshed = self
            .area
            .refresh_caches(&mut self.offscreen.raster(&self.book));
        self.count_offscreens();
        let mut damage = self.area.take_damage();
        // After a failure the frame before is not one to add to.
        let failed = std::mem::replace(&mut self.repaint_all, true);
        refreshed.map_err(|message| EngineError::Render { message })?;
        if failed || self.offscreen.stats().renders != cached {
            damage = Damage::All;
        }
        let area = &self.area;
        let painted = self.frame.paint(
            (width, height),
            self.scale,
            BACKGROUND,
            &self.book,
            damage,
            |p| area.render(p),
        );
        match (self.frame.is_allocated(), &self.surface_live) {
            (true, None) => self.surface_live = Some(app::Live::new(&app::LIVE_SURFACES)),
            (false, Some(_)) => self.surface_live = None,
            _ => {}
        }
        painted.map_err(|e| match e {
            RetainedError::Surface => EngineError::InvalidSize {
                message: format!("could not allocate a {width} x {height} raster surface"),
            },
            RetainedError::Paint(errors) => EngineError::Render {
                message: errors
                    .iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("; "),
            },
        })?;
        let rgba = self.frame.data().to_vec();
        self.repaint_all = false;
        self.frame_pixels = PixelRect::full(width, height).area();
        self.renders += 1;
        self.stats.frames_drawn += 1;
        self.stats
            .draw_micros
            .push(began.elapsed().as_micros() as u64);
        Ok(Frame {
            width,
            height,
            bytes_per_row: width * 4,
            device_scale: self.scale,
            rgba,
        })
    }

    /// The host showed the last frame, which it always does whole.
    fn presented(&mut self) {
        let pixels = self.frame_pixels;
        self.work.frames.record(|w| w.presented_pixels += pixels);
    }

    fn work_summary(&self) -> String {
        use stavro_graphics_chart::perf_check::work_json;
        let draw = self.stats.draw_ms().map(
            |(min, median, max)| serde_json::json!({"min": min, "median": median, "max": max}),
        );
        serde_json::json!({
            "frames_drawn": self.stats.frames_drawn,
            "draw_ms": draw,
            "work": {
                "frames": work_json(&self.work.frames.work()),
                "caches": work_json(&self.work.caches.work()),
            },
        })
        .to_string()
    }

    /// Bring the M11 live count up to date with the pool.
    fn count_offscreens(&mut self) {
        let live = self.offscreen.stats().live_surfaces as i64;
        app::LIVE_OFFSCREENS.fetch_add(
            live - self.offscreens_counted,
            std::sync::atomic::Ordering::SeqCst,
        );
        self.offscreens_counted = live;
    }

    fn purge(&mut self) -> PurgeReport {
        let surfaces = self.offscreen.stats().live_surfaces;
        let mut layouts = 0;
        self.area.apply(|chart, _| {
            chart.drop_caches();
            if let Some(d) = chart.document_mut() {
                layouts = d.purge_layouts();
            }
            stavro_application::Reply::default()
        });
        // The kept frame: its surface and its pixels, as large as the view
        // each. The next one has nothing to add to.
        self.frame = self.work.frame();
        self.surface_live = None;
        self.repaint_all = true;
        // The renderer's process-wide font, glyph and image caches.
        purge_caches();
        self.count_offscreens();
        PurgeReport {
            released_surfaces: surfaces.saturating_sub(self.offscreen.stats().live_surfaces) as u32,
            released_layouts: layouts as u32,
        }
    }

    fn chart(&self) -> &chart::FixtureChart {
        self.area.chart()
    }

    fn dispatch(&mut self, event: Event<'_>, at: f64) -> Reply {
        match time(at) {
            Some(now) => self.area.input(event, now).into(),
            None => Reply::default(),
        }
    }

    fn pointer(&mut self, s: &PointerSample) -> Reply {
        match time(s.time) {
            Some(now) => self.area.input(Event::Pointer(s.portable()), now).into(),
            None => Reply::default(),
        }
    }

    /// The area's pointer router, read (a closure with no effect on the
    /// chart, so nothing is scheduled).
    fn with_router<R>(&mut self, f: impl FnOnce(&mut PointerRouter) -> R) -> R {
        let mut out = None;
        self.area.apply(|_, r| {
            out = Some(f(r));
            stavro_application::Reply::default()
        });
        out.expect("apply runs its closure")
    }

    fn replay(&mut self, script: &str) -> Result<Reply, EngineError> {
        let fail = |message: String| EngineError::Layout { message };
        let mut merged = Reply::default();
        for line in replay::parse_script(script).map_err(fail)? {
            let r = match line {
                replay::Line::Resize { width, height, .. } => {
                    self.resize(width, height, self.scale)?
                }
                line => self.area.apply(|c, r| replay::apply(c, r, &line)).into(),
            };
            merged = merged.merge(r);
        }
        Ok(merged)
    }

    fn text_elements(&self) -> Vec<TextElement> {
        let t = self.chart().transform();
        let view = graphics::Rect(0., 0., self.view.0, self.view.1);
        self.chart()
            .text_elements()
            .iter()
            .map(|e| {
                let o = t.to_view(Point(e.bounds.0, e.bounds.1));
                let r = graphics::Rect(o.0, o.1, e.bounds.2 * t.scale, e.bounds.3 * t.scale);
                let visible = r.0 < view.2 && r.1 < view.3 && r.0 + r.2 > 0. && r.1 + r.3 > 0.;
                TextElement {
                    role: match e.role {
                        chart::TextRole::Title | chart::TextRole::Subtitle => TextRole::Title,
                        // Paragraphs are prose, not selectable lyrics, until the Swift enum grows a role.
                        chart::TextRole::Paragraph => TextRole::Section,
                        chart::TextRole::Section => TextRole::Section,
                        chart::TextRole::Chord => TextRole::Chord,
                        chart::TextRole::Lyric => TextRole::Lyric,
                        chart::TextRole::Staff => TextRole::Staff,
                    },
                    text: e.text.clone(),
                    bounds: bounds(r),
                    visible,
                }
            })
            .collect()
    }

    fn state(&mut self) -> EngineState {
        let active = self.with_router(|r| r.active() as u32);
        let chart = self.area.chart();
        let t = chart.transform();
        let (page_width, page_height) = chart.page_size();
        let (pixel_width, pixel_height) =
            check_view(self.view.0, self.view.1, self.scale).unwrap_or((0, 0));
        EngineState {
            zoom: t.scale,
            offset_x: t.offset.0,
            offset_y: t.offset.1,
            page_width,
            page_height,
            view_width: self.view.0,
            view_height: self.view.1,
            device_scale: self.scale,
            pixel_width,
            pixel_height,
            animating: chart.animating(),
            selected_word: chart.selected_word().map(|w| w.text.clone()),
            ink_strokes: chart.ink().strokes().len() as u32,
            tool: InkTool::from_demo(chart.ink().tool),
            pen_color: {
                let [r, g, b, _] = chart.ink().color;
                InkColor { r, g, b }
            },
            pen_width: chart.ink().width,
            smoothing: chart.ink().smoothing,
            can_undo: chart.ink().can_undo(),
            can_redo: chart.ink().can_redo(),
            active_pointers: active,
            layouts: self.layouts,
            renders: self.renders,
            text_focused: chart.text_focused(),
            preview_open: chart.preview().is_some(),
            paper: chart
                .page()
                .map_or("letter", |p| p.paper().name())
                .to_owned(),
        }
    }

    fn export_pdf(&self, path: &str) -> Result<PdfExport, EngineError> {
        let fail = |message: String| EngineError::Export { message };
        let sheet = export::print_sheet(&self.book).map_err(fail)?;
        export::write_file(std::path::Path::new(path), &sheet.pdf).map_err(fail)?;
        Ok(PdfExport {
            path: path.to_owned(),
            bytes: sheet.pdf.len() as u64,
            page_width: sheet.page.0,
            page_height: sheet.page.1,
            word: sheet.word.to_owned(),
            upper: region(sheet.upper),
            lower: region(sheet.lower),
            summary_json: sheet.summary_json(path),
        })
    }
}

type Job = Box<dyn FnOnce(&mut Inner) + Send>;

/// The demo chart view, hosted by a native view. Create one per native view.
#[derive(uniffi::Object)]
pub struct ChartEngine {
    /// `None` only while dropping.
    jobs: Option<mpsc::Sender<Job>>,
    worker: Option<std::thread::JoinHandle<()>>,
    _live: app::Live,
}

/// M11: releasing the engine closes the job channel and joins the worker,
/// so its surfaces, offscreens, caches and fonts are freed before the
/// release returns (a closed window's memory is back when it closes).
impl Drop for ChartEngine {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl ChartEngine {
    fn call<R: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Inner) -> R + Send + 'static,
    ) -> Result<R, EngineError> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.jobs
            .as_ref()
            .ok_or(EngineError::Stopped)?
            .send(Box::new(move |inner| {
                let _ = tx.send(f(inner));
            }))
            .map_err(|_| EngineError::Stopped)?;
        rx.recv().map_err(|_| EngineError::Stopped)
    }

    fn input(&self, f: impl FnOnce(&mut Inner) -> Reply + Send + 'static) -> Reply {
        self.call(f).unwrap_or_default()
    }
}

#[uniffi::export]
impl ChartEngine {
    /// Lay out the fixture chart for a view of `view_width` x `view_height`
    /// points at `device_scale` pixels per point.
    #[uniffi::constructor]
    pub fn new(
        page: PageWidth,
        view_width: f64,
        view_height: f64,
        device_scale: f64,
    ) -> Result<std::sync::Arc<Self>, EngineError> {
        let (jobs, rx) = mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("stavro-chart-engine".into())
            .spawn(move || {
                let mut inner = match Inner::new(page, view_width, view_height, device_scale) {
                    Ok(inner) => {
                        let _ = ready_tx.send(Ok(()));
                        inner
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                // Runs until every Sender (the engine) is dropped.
                for job in rx {
                    job(&mut inner);
                }
            })
            .map_err(|e| EngineError::Layout {
                message: format!("could not start the engine thread: {e}"),
            })?;
        ready_rx.recv().map_err(|_| EngineError::Stopped)??;
        Ok(std::sync::Arc::new(Self {
            jobs: Some(jobs),
            worker: Some(worker),
            _live: app::Live::new(&app::LIVE_ENGINES),
        }))
    }

    /// The view's size or backing scale changed. Document zoom and pan are
    /// kept; a `FollowView` page re-wraps.
    pub fn resize(
        &self,
        view_width: f64,
        view_height: f64,
        device_scale: f64,
    ) -> Result<Reply, EngineError> {
        self.call(move |i| i.resize(view_width, view_height, device_scale))?
    }

    /// The system is short of memory: drop every cached image and layout.
    /// The document, ink, selection, zoom and all other view state stay,
    /// and the next [ChartEngine::render] rebuilds what is visible to the
    /// same pixels. The host should repaint.
    pub fn purge(&self) -> Result<PurgeReport, EngineError> {
        self.call(Inner::purge)
    }

    /// Render the current state to an RGBA frame at the view's pixel size.
    pub fn render(&self) -> Result<Frame, EngineError> {
        self.call(Inner::render)?
    }

    /// One completed primary click or tap at a view point.
    pub fn click(&self, x: f64, y: f64, time: f64) -> Reply {
        self.input(move |i| i.dispatch(Event::Click(Point(x, y)), time))
    }

    /// One unmodified key press (not auto-repeat). The demo uses "z".
    pub fn key(&self, key: String, time: f64) -> Reply {
        self.input(move |i| i.dispatch(Event::Key(&key), time))
    }

    /// A key for the M8 text card while it has focus
    /// ([EngineState::text_focused]): named editing keys (`ArrowLeft`,
    /// `ArrowRight`, `ArrowUp`, `ArrowDown`, `Home`, `End`, `Backspace`,
    /// `Delete`, `Enter`, `Escape`), or the typed characters (`" "` for
    /// space). With a modifier it is sent as a modified key (Shift+arrows
    /// extend the selection, Cmd+Z / Cmd+Shift+Z undo and redo, Cmd+A
    /// selects all). Hosts send auto-repeats of the named motion and
    /// deletion keys; `handled` is false when the card did not take it.
    pub fn text_key(&self, key: String, shift: bool, alt: bool, command: bool, time: f64) -> Reply {
        self.input(move |i| {
            let modifiers = stavro_application::Modifiers {
                shift,
                alt,
                command,
            };
            let plain = stavro_application::Modifiers::default();
            // Shift with a typed character is just its shifted form.
            let event = if modifiers == plain || (key.chars().count() == 1 && !alt && !command) {
                Event::Key(&key)
            } else {
                Event::ModifiedKey {
                    key: &key,
                    modifiers,
                }
            };
            i.dispatch(event, time)
        })
    }

    /// Pinch or magnify samples, dispatched in the given order.
    pub fn zoom(&self, samples: Vec<ZoomSample>) -> Reply {
        self.input(move |i| {
            samples.iter().fold(Reply::default(), |r, s| {
                r.merge(i.dispatch(
                    Event::Zoom {
                        anchor: Point(s.focal_x, s.focal_y),
                        factor: s.factor,
                    },
                    s.time,
                ))
            })
        })
    }

    /// Move the page by a view-point delta (drag, pan gesture, scroll).
    pub fn pan(&self, dx: f64, dy: f64, time: f64) -> Reply {
        self.input(move |i| {
            i.dispatch(
                Event::Pan {
                    delta: Point(dx, dy),
                },
                time,
            )
        })
    }

    /// A discrete scroll step (non-precise wheel notch, arrow key) in view
    /// points, positive y toward the end of the document. The demo eases it.
    pub fn scroll(&self, dx: f64, dy: f64, time: f64) -> Reply {
        self.input(move |i| {
            i.dispatch(
                Event::Scroll {
                    delta: Point(dx, dy),
                },
                time,
            )
        })
    }

    /// A pan gesture ended with a release velocity (view points per
    /// second, the [ChartEngine::pan] direction): the demo flings.
    pub fn pan_end(&self, vx: f64, vy: f64, time: f64) -> Reply {
        self.input(move |i| {
            i.dispatch(
                Event::PanEnd {
                    velocity: Point(vx, vy),
                },
                time,
            )
        })
    }

    /// Pointer samples (mouse, touch, pen), routed in the given order. A
    /// down inside the view that the chart claims (ink) sets
    /// [Reply::capture]; every later sample of that contact is drawn, also
    /// outside the view. Unclaimed contacts fall back to click and drag-pan
    /// unless [ChartEngine::set_pointer_fallback] turned that off.
    pub fn pointer(&self, samples: Vec<PointerSample>) -> Reply {
        self.input(move |i| {
            samples
                .iter()
                .fold(Reply::default(), |r, s| r.merge(i.pointer(s)))
        })
    }

    /// Predicted continuation of contact `id` (UIKit `predictedTouches`).
    /// Drawn until the next sample, never committed to a stroke.
    pub fn predicted(&self, id: u64, points: Vec<ViewPoint>, time: f64) -> Reply {
        self.input(move |i| {
            let Some(now) = self::time(time) else {
                return Reply::default();
            };
            let pts: Vec<Point> = points.iter().map(|p| Point(p.x, p.y)).collect();
            i.area
                .apply(|c, r| {
                    if !r.is_claimed(PointerId(id)) {
                        return stavro_application::Reply::default();
                    }
                    let event = Event::Predicted {
                        id: PointerId(id),
                        points: &pts,
                    };
                    dispatch(c, event, now)
                })
                .into()
        })
    }

    /// Cancel every contact (the window lost key status, the app moved to
    /// the background, `touchesCancelled`). Open strokes are dropped.
    pub fn cancel_pointers(&self, time: f64) -> Reply {
        self.input(move |i| match self::time(time) {
            Some(now) => i.area.apply(|c, r| r.cancel_all(c, now)).into(),
            None => Reply::default(),
        })
    }

    /// Tap-to-click and drag-to-pan for contacts the chart does not claim.
    /// On by default (AppKit mouse); UIKit hosts turn it off and keep their
    /// gesture recognizers.
    pub fn set_pointer_fallback(&self, on: bool) {
        let _ = self.call(move |i| {
            i.with_router(|r| *r = PointerRouter::new(r.bounds()).with_fallback(on));
        });
    }

    /// Apply an ink control.
    pub fn control(&self, control: InkControl) -> Reply {
        let c = match control {
            InkControl::Tool { tool } => Control::Tool(tool.demo()),
            InkControl::Color { r, g, b } => Control::Color([r, g, b, 255]),
            InkControl::Width { width } => Control::Width(width),
            InkControl::Smoothing { on } => Control::Smoothing(on),
            InkControl::Undo => Control::Undo,
            InkControl::Redo => Control::Redo,
            InkControl::Clear => Control::Clear,
        };
        self.input(move |i| i.area.apply(|chart, _| chart.control(c)).into())
    }

    /// The shared ink keyboard shortcuts (V P H E, 1-4, `[` `]`, S, and
    /// Cmd+Z / Cmd+Shift+Z / Cmd+Y). `handled` is false when `key` is not
    /// one, so the host can pass the event on.
    /// The shared ink keyboard shortcuts (V P H E, 1-4, `[` `]`, S, and
    /// Cmd+Z / Cmd+Shift+Z / Cmd+Y). `handled` is false when `key` is not
    /// one, so the host can pass the event on.
    pub fn shortcut(&self, key: String, command: bool, shift: bool) -> Reply {
        self.input(
            move |i| match ink::shortcut(i.chart().ink(), &key, command, shift) {
                Some(c) => i.area.apply(|chart, _| chart.control(c)).into(),
                None => Reply::default(),
            },
        )
    }

    /// M9: hosts offer every key here before their other shortcuts. Cmd+P
    /// (Ctrl+P elsewhere) opens and closes the print preview; while it is
    /// open it takes every key (`+` `-` `0` zoom, `a` paper, `Escape`
    /// closes; others are swallowed so the ink shortcuts stay off).
    /// `handled` is false when the key is not the preview's.
    pub fn preview_key(&self, key: String, command: bool, shift: bool, time: f64) -> Reply {
        self.input(move |i| {
            let open = i.chart().preview().is_some();
            if !(open || (command && !shift && key.eq_ignore_ascii_case("p"))) {
                return Reply::default();
            }
            let modifiers = stavro_application::Modifiers {
                shift,
                alt: false,
                command,
            };
            let event = if command {
                Event::ModifiedKey {
                    key: &key,
                    modifiers,
                }
            } else {
                Event::Key(&key)
            };
            i.dispatch(event, time)
        })
    }

    /// Replay a recorded input script (the `assets/replay/*.txt` format).
    pub fn replay(&self, script: String) -> Result<Reply, EngineError> {
        self.call(move |i| i.replay(&script))?
    }

    /// The ink as the JSON every target compares after a replay.
    pub fn ink_summary(&self) -> String {
        self.call(|i| replay::ink_summary(i.chart()).to_string())
            .unwrap_or_default()
    }

    /// The M2 motion tile's state as JSON (position relative to home,
    /// scale, opacity, colour, live contributions, completions).
    pub fn motion_summary(&self) -> String {
        self.call(|i| replay::motion_summary(i.chart().motion()).to_string())
            .unwrap_or_default()
    }

    /// The M3 viewport as JSON (displayed and target transform, settled,
    /// selected word, navigation counts).
    pub fn viewport_summary(&self) -> String {
        self.call(|i| replay::viewport_summary(i.chart()).to_string())
            .unwrap_or_default()
    }

    /// The M5 offscreen pool's counters as JSON (`renders`,
    /// `surfaces_created`, `surfaces_reused`, `live_surfaces`): a host can
    /// show that moving the cached page renders nothing offscreen.
    pub fn offscreen_summary(&self) -> String {
        self.call(|i| {
            let s = i.offscreen.stats();
            serde_json::json!({
                "renders": s.renders,
                "surfaces_created": s.surfaces_created,
                "surfaces_reused": s.surfaces_reused,
                "live_surfaces": s.live_surfaces,
            })
            .to_string()
        })
        .unwrap_or_default()
    }

    /// The host showed the last rendered frame: counts its pixels as
    /// presented in [ChartEngine::work_summary]. Does not wait.
    pub fn presented(&self) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Box::new(Inner::presented));
        }
    }

    /// What drawing has cost so far, as JSON: the frames drawn, the time to
    /// draw one (`draw_ms`: min, median, max) and the library's work
    /// counters, `work.frames` for the window and `work.caches` for the
    /// cached page images, as the other hosts report them.
    pub fn work_summary(&self) -> String {
        self.call(|i| i.work_summary()).unwrap_or_default()
    }

    /// The M8 text card as JSON for host tests: focus, caret and anchor
    /// (offset and affinity), selection, the blocks' text, layouts, undo
    /// depth, caret and selection boxes in view points, and probe points
    /// (a click target and a drag across the right-to-left block).
    pub fn text_summary(&self) -> String {
        self.call(|i| stavro_graphics_chart::text_check::summary(i.chart()).to_string())
            .unwrap_or_default()
    }

    /// A display-link frame at `time`.
    pub fn frame(&self, time: f64) -> Reply {
        self.input(move |i| i.dispatch(Event::Frame, time))
    }

    /// Chart text with view-point bounds, in reading order (accessibility).
    pub fn text_elements(&self) -> Vec<TextElement> {
        self.call(|i| i.text_elements()).unwrap_or_default()
    }

    pub fn state(&self) -> Result<EngineState, EngineError> {
        self.call(|i| i.state())
    }

    /// Write the Letter print sheet (100% above, 125% with a selected word
    /// below) to `path`, flushed before returning. Independent of the live
    /// view's zoom, pan, selection and ink.
    pub fn export_pdf(&self, path: String) -> Result<PdfExport, EngineError> {
        self.call(move |i| i.export_pdf(&path))?
    }
}

/// The bundled faces, loaded through the platform's font manager (on Apple
/// that is CoreText parsing the bundled bytes; see docs/APPLE.md).
#[uniffi::export]
pub fn bundled_fonts() -> Result<Vec<FontInfo>, EngineError> {
    let book = bundled::book().map_err(|e| EngineError::Fonts {
        message: e.to_string(),
    })?;
    Ok([bundled::TEXT, bundled::KOREAN, bundled::MUSIC]
        .into_iter()
        .map(|id| FontInfo {
            label: book.label(id).unwrap_or_default().to_owned(),
            family: book.family_name(id).unwrap_or_default(),
            glyphs: book.glyph_count(id).unwrap_or(0) as u32,
        })
        .collect())
}

/// Pen colours the controls offer.
#[uniffi::export]
pub fn pen_palette() -> Vec<InkColor> {
    ink::PALETTE
        .iter()
        .map(|&[r, g, b, _]| InkColor { r, g, b })
        .collect()
}

/// Widths the controls offer, in page points.
#[uniffi::export]
pub fn pen_widths() -> Vec<f64> {
    ink::WIDTHS.to_vec()
}

/// One bundled input recording and the ink it must produce.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReplayFixture {
    pub name: String,
    /// Replay lines (`assets/replay/<name>.txt`).
    pub script: String,
    /// The expected [ChartEngine::ink_summary] JSON.
    pub expected: String,
}

/// The fixtures every target replays: build a [ChartEngine] with
/// `PageWidth::Fixed { width: 768 }` and an 816 x 640 view at scale 1, call
/// [ChartEngine::replay], then [compare_ink].
#[uniffi::export]
pub fn replay_fixtures() -> Vec<ReplayFixture> {
    replay::FIXTURES
        .iter()
        .map(|(name, script, expected)| ReplayFixture {
            name: (*name).to_owned(),
            script: (*script).to_owned(),
            expected: (*expected).to_owned(),
        })
        .collect()
}

/// Compare two ink summaries (page units, tolerance 0.001). `None` when they
/// match, otherwise the first difference.
#[uniffi::export]
pub fn compare_ink(expected: String, actual: String) -> Option<String> {
    let parse = |s: &str| serde_json::from_str::<serde_json::Value>(s);
    match (parse(&expected), parse(&actual)) {
        (Ok(a), Ok(b)) => replay::compare(&a, &b, 1e-3).err(),
        (Err(e), _) => Some(format!("expected: {e}")),
        (_, Err(e)) => Some(format!("actual: {e}")),
    }
}

/// Run the M2 animation acceptance checks headless (controlled clock: five
/// overlapping moves at several frame rates and late frames, reversed input,
/// a long burst, property changes and drag/release/catch). Returns the JSON
/// report; it carries `"pass": true` when every check held.
#[uniffi::export]
pub fn motion_check() -> Result<String, EngineError> {
    let book = bundled::book().map_err(|e| EngineError::Fonts {
        message: e.to_string(),
    })?;
    stavro_graphics_chart::motion_check::run(&book)
        .map(|v| v.to_string())
        .map_err(|message| EngineError::Layout { message })
}

/// Run the M3 viewport checks headless on a controlled clock (five 10%
/// zooms at several frame rates and late frames, continuous input settling,
/// changing anchors, reversal, scrolling while zoomed, selection and
/// ink/text/hit agreement mid-animation, fling and catch, idle). Returns the
/// JSON report; it carries `"pass": true` when every check held.
#[uniffi::export]
pub fn viewport_check() -> Result<String, EngineError> {
    let book = bundled::book().map_err(|e| EngineError::Fonts {
        message: e.to_string(),
    })?;
    stavro_graphics_chart::viewport_check::run(&book)
        .map(|v| v.to_string())
        .map_err(|message| EngineError::Layout { message })
}

/// Run the M4 vector path checks headless: joins meet at several scales,
/// fill-rule holes stay open, nested transforms and clips restore, paths
/// scale cleanly under the viewport, the M0 glyphs are unchanged, and the
/// gallery matches its reference capture. Returns the JSON report; it
/// carries `"pass": true` when every check held.
#[uniffi::export]
pub fn paths_check() -> Result<String, EngineError> {
    let book = bundled::book().map_err(|e| EngineError::Fonts {
        message: e.to_string(),
    })?;
    stavro_graphics_chart::paths_check::run(&book)
        .map(|v| v.to_string())
        .map_err(|message| EngineError::Layout { message })
}

/// Run the M5 image and offscreen checks headless: cached and directly
/// rendered pages agree at 1x, 1.25x and 2x, moving the cached page repeats
/// no layout or painting, an annotation edit refreshes only its cache, a
/// zoom re-renders the caches once at rest, the layer effects (image mask,
/// multiply, shadow, vignette) and the board's reference capture. Returns
/// the JSON report; it carries `"pass": true` when every check held.
#[uniffi::export]
pub fn images_check() -> Result<String, EngineError> {
    let book = bundled::book().map_err(|e| EngineError::Fonts {
        message: e.to_string(),
    })?;
    stavro_graphics_chart::images_check::run(&book)
        .map(|v| v.to_string())
        .map_err(|message| EngineError::Layout { message })
}

/// Run the M6 nested-view checks headless: moving the desk's page carries
/// every child exactly, child drawing stays inside the parent clips, each
/// interaction reaches the intended child (routing table), a captured drag
/// crosses child boundaries and ends cleanly on cancel, updating one child
/// refreshes only its cache, cached and direct children agree at 1x, 1.25x
/// and 2x, idle, and the desk's reference capture. Returns the JSON
/// report; it carries `"pass": true` when every check held.
#[uniffi::export]
pub fn nested_check() -> Result<String, EngineError> {
    let book = bundled::book().map_err(|e| EngineError::Fonts {
        message: e.to_string(),
    })?;
    stavro_graphics_chart::nested_check::run(&book)
        .map(|v| v.to_string())
        .map_err(|message| EngineError::Layout { message })
}

/// Run the M7 page curl checks headless: the grabbed point follows the
/// pointer, holds still during a pause and reverses without a jump;
/// releases at several positions and velocities complete or cancel the
/// turn; a page is grabbed again during automatic motion; front and back
/// orientation, page order, shadows and ink at 1x, 1.25x and 2x; no page is
/// re-rendered during a turn; idle; the reference curl capture. Returns the
/// JSON report; it carries `"pass": true` when every check held.
#[uniffi::export]
pub fn curl_check() -> Result<String, EngineError> {
    let book = bundled::book().map_err(|e| EngineError::Fonts {
        message: e.to_string(),
    })?;
    stavro_graphics_chart::curl_check::run(&book)
        .map(|v| v.to_string())
        .map_err(|message| EngineError::Layout { message })
}

/// Run the M8 rich text checks headless: layout and line breaks, caret
/// round trips between text and screen with affinity at ambiguous
/// boundaries, left/right/home/end/up/down, click, shift and drag selection
/// across wrapped lines and mixed-direction runs, grapheme clusters and the
/// caret inside a ligature, all at zoom 100%, 125% and 161.051% and device
/// scale 1, 1.25 and 2; chords on their syllables; editing and undo; idle;
/// the reference capture. Returns the JSON report; it carries
/// `"pass": true` when every check held.
#[uniffi::export]
pub fn text_check() -> Result<String, EngineError> {
    let book = bundled::book().map_err(|e| EngineError::Fonts {
        message: e.to_string(),
    })?;
    stavro_graphics_chart::text_check::run(&book)
        .map(|v| v.to_string())
        .map_err(|message| EngineError::Layout { message })
}

/// The M8 paragraph geometry (lines, glyphs, graphemes, carets, chords) as
/// JSON, compared exactly with every other target.
#[uniffi::export]
pub fn text_geometry() -> Result<String, EngineError> {
    let book = bundled::book().map_err(|e| EngineError::Fonts {
        message: e.to_string(),
    })?;
    stavro_graphics_chart::text_check::geometry_text(&book)
        .map_err(|message| EngineError::Layout { message })
}

fn paper(name: &str) -> Result<stavro_graphics_chart::page::Paper, EngineError> {
    stavro_graphics_chart::page::Paper::parse(name).ok_or_else(|| EngineError::Export {
        message: format!("unknown paper {name:?} (letter or a4)"),
    })
}

fn fonts() -> Result<stavro_graphics_skia::FontBook, EngineError> {
    bundled::book().map_err(|e| EngineError::Fonts {
        message: e.to_string(),
    })
}

/// Run the M9 print checks headless: the annotated page to PDF (Letter
/// and A4), the overlay sheets, PNGs at 72/144/300 dpi and the 144 dpi
/// screen preview, all drawing the committed reference ops; the PDFs
/// reopened (page size, embedded subset fonts, raster regions); the
/// 100 mm rule measured; the preview flow; idle; the reference capture.
/// With `dir`, every export is saved there first (`m9-*.pdf`, `m9-*.png`,
/// the ops texts) and the report as `print-check.json`. Returns the JSON
/// report; it carries `"pass": true` when every check held.
#[uniffi::export]
pub fn print_check(dir: Option<String>) -> Result<String, EngineError> {
    use stavro_graphics_chart::{export::write_file, print_check};
    let book = fonts()?;
    let fail = |message: String| EngineError::Export { message };
    let ex = print_check::exports(&book).map_err(fail)?;
    let dir = dir.map(std::path::PathBuf::from);
    if let Some(dir) = &dir {
        for (name, bytes) in &ex.files {
            write_file(&dir.join(name), bytes).map_err(fail)?;
        }
    }
    let report = print_check::run(&book, &ex)
        .map_err(|message| EngineError::Layout { message })?
        .to_string();
    if let Some(dir) = &dir {
        write_file(
            &dir.join("print-check.json"),
            format!("{report}\n").as_bytes(),
        )
        .map_err(fail)?;
    }
    Ok(report)
}

/// The M9 annotated page as a one-page PDF on `paper` (`letter` or `a4`):
/// the paper's MediaBox, fonts embedded as subsets, vector except the
/// documented raster regions. With `overlay`, the overlay sheet instead
/// (registration and crop marks, the 100 mm rule and hairlines over the
/// geometry to compare). Hosts hand these bytes to their print system.
#[uniffi::export]
pub fn print_pdf(paper_name: String, overlay: bool) -> Result<Vec<u8>, EngineError> {
    use stavro_graphics_chart::print_check;
    let book = fonts()?;
    let fail = |message: String| EngineError::Export { message };
    let page = print_check::page(paper(&paper_name)?, &book).map_err(fail)?;
    let e = if overlay {
        print_check::overlay_pdf(&page, &book)
    } else {
        print_check::page_pdf(&page, &book)
    };
    Ok(e.map_err(fail)?.bytes)
}

/// The M9 annotated page as a PNG at `dpi`, stating its resolution in a
/// `pHYs` chunk so it opens at actual size.
#[uniffi::export]
pub fn print_png(paper_name: String, dpi: f64) -> Result<Vec<u8>, EngineError> {
    use stavro_graphics_chart::print_check;
    let book = fonts()?;
    let fail = |message: String| EngineError::Export { message };
    let page = print_check::page(paper(&paper_name)?, &book).map_err(fail)?;
    Ok(print_check::page_png(&page, dpi, &book)
        .map_err(fail)?
        .bytes)
}

/// `stavro-graphics-ffi <version>`, for About boxes and smoke tests.
#[uniffi::export]
pub fn library_version() -> String {
    format!("stavro-graphics-ffi {}", env!("CARGO_PKG_VERSION"))
}

/// The app's side of the M10 performance suite: shows each frame in its
/// window. The macOS app turns the RGBA frame into an image on a layer and
/// commits it, so that cost is inside every timed frame.
#[uniffi::export(callback_interface)]
pub trait PerfPresenter: Send + Sync {
    /// Show `frame` (its point size is `width / device_scale` by
    /// `height / device_scale`; resize the window to it if it differs).
    /// Return false if it could not be shown.
    fn present(&self, frame: Frame) -> bool;
}

/// Run the M10 performance suite (`docs/M10-BUDGETS.md`) on the engine's
/// CPU renderer at `device_scale`, presenting every frame through
/// `presenter`: the 100-page document scrolled, zoomed, annotated, resized
/// and turned, with sparks, three runs, a resource loss and recovery per
/// run, and idle. On macOS and iPadOS it is judged against the macOS app
/// budget; on other systems (the Rust tests) it is unbudgeted. With `dir`,
/// the report is also saved there as `m10-perf-macos-app.json`
/// (`m10-perf-ipad-app.json` on an iPad). Returns the JSON
/// report, `"pass": false` when a budget or check missed (not an error).
#[uniffi::export]
pub fn perf_check(
    dir: Option<String>,
    device_scale: f64,
    presenter: Box<dyn PerfPresenter>,
) -> Result<String, EngineError> {
    use stavro_graphics_chart::perf_check::{self, CpuHost, Target};
    let book = fonts()?;
    let skip = perf_check::skip_present();
    let budgeted = perf_check::present_override().is_none();
    let target = match std::env::consts::OS {
        "macos" => Some(Target::MacosApp),
        "ios" => Some(Target::IpadApp),
        _ => None,
    };
    let target = target.filter(|_| budgeted);
    let memory = || memory_stats::memory_stats().map(|m| m.physical_mem as f64 / 1_048_576.);
    let mut host = CpuHost::new(
        &book,
        device_scale,
        target,
        &match perf_check::present_override() {
            None => "Stavro Graphics M0.app (StavroGraphicsKit through the FFI, Skia CPU raster, CALayer present)".to_owned(),
            Some(mode) => format!("Stavro Graphics M0.app (StavroGraphicsKit through the FFI, Skia CPU raster, present override {mode:?}: diagnostic, unbudgeted)"),
        },
        Box::new(memory),
    );
    if !skip {
        host = host.with_presenter(Box::new(move |px, scale| {
            let frame = Frame {
                width: px.width,
                height: px.height,
                bytes_per_row: px.width * 4,
                device_scale: scale,
                rgba: px.data,
            };
            if presenter.present(frame) {
                Ok(())
            } else {
                Err("the app could not present a frame".into())
            }
        }));
    }
    let report = perf_check::run(&mut host, &book, perf_check::runs_from_env())
        .map_err(|message| EngineError::Layout { message })?;
    let text = serde_json::to_string_pretty(&report).unwrap_or_default();
    if let Some(dir) = dir {
        let app = if cfg!(target_os = "ios") {
            "ipad"
        } else {
            "macos"
        };
        let path = std::path::Path::new(&dir).join(format!("m10-perf-{app}-app.json"));
        export::write_file(&path, format!("{text}\n").as_bytes())
            .map_err(|message| EngineError::Export { message })?;
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: u64 = 800 * 600;

    /// An engine that shows a caret, so that a key changes few pixels.
    fn with_caret() -> std::sync::Arc<ChartEngine> {
        let e = ChartEngine::new(PageWidth::MacWindow, 800., 600., 1.).unwrap();
        e.key("8".into(), 1.);
        let mut t = 1.;
        while e.frame(t).wants_frame {
            t += 1. / 60.;
        }
        let text: serde_json::Value = serde_json::from_str(&e.text_summary()).unwrap();
        let at = &text["probes"]["click"]["at"];
        e.click(at[0].as_f64().unwrap(), at[1].as_f64().unwrap(), t);
        assert!(e.state().unwrap().text_focused);
        e.render().unwrap();
        e
    }

    /// Move the caret and draw: how many pixels counted as changed, and how
    /// many were repainted.
    fn move_caret(e: &ChartEngine) -> Result<[u64; 2], EngineError> {
        let count = || {
            let work = e.call(|i| i.work.frames.work()).unwrap();
            [work.damage_pixels, work.repainted_pixels]
        };
        assert!(
            e.text_key("ArrowRight".into(), false, false, false, 9.)
                .handled
        );
        let before = count();
        e.render()?;
        let after = count();
        Ok([after[0] - before[0], after[1] - before[1]])
    }

    #[test]
    fn a_purge_frees_the_kept_frame_and_the_next_one_is_drawn_whole() {
        let e = with_caret();
        assert!(move_caret(&e).unwrap()[1] < WHOLE / 20);
        let held = || {
            let held = |i: &mut Inner| {
                let bytes = i.frame.data().len() as u64;
                (i.frame.is_allocated(), i.surface_live.is_some(), bytes)
            };
            e.call(held).unwrap()
        };
        assert_eq!(held(), (true, true, 4 * WHOLE));
        e.purge().unwrap();
        assert_eq!(held(), (false, false, 0));
        assert_eq!(move_caret(&e).unwrap(), [WHOLE; 2]);
        assert_eq!(held(), (true, true, 4 * WHOLE));
        assert!(move_caret(&e).unwrap()[1] < WHOLE / 20);
    }

    #[test]
    fn a_whole_frame_follows_a_failed_one() {
        let e = with_caret();
        // Text measured with other fonts than the painter's is an error.
        let right = e
            .call(|i| {
                let fonts = [("other", bundled::NOTO_SANS)];
                std::mem::replace(&mut i.book, FontBook::from_bytes(fonts).unwrap()).id()
            })
            .unwrap();
        let failed = move_caret(&e);
        assert!(
            matches!(failed, Err(EngineError::Render { .. })),
            "{failed:?}"
        );
        e.call(|i| i.book = bundled::book().unwrap()).unwrap();
        assert_eq!(e.call(|i| i.book.id()).unwrap(), right);
        assert_eq!(move_caret(&e).unwrap(), [WHOLE; 2]);
        assert!(move_caret(&e).unwrap()[1] < WHOLE / 20);
    }

    /// A host may resize the view between a frame and the word that it is on
    /// the screen.
    #[test]
    fn presented_counts_the_frame_that_was_drawn() {
        let e = ChartEngine::new(PageWidth::MacWindow, 800., 600., 1.).unwrap();
        let shown = || {
            e.presented();
            e.call(|i| i.work.frames.work().presented_pixels).unwrap()
        };
        assert_eq!(shown(), 0);
        e.render().unwrap();
        e.resize(400., 300., 1.).unwrap();
        assert_eq!(shown(), WHOLE);
        e.render().unwrap();
        assert_eq!(shown(), WHOLE + WHOLE / 4);
    }
}
