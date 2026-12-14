//! Stavro Graphics provides two portable traits, [View] and [Painter], and a
//! portable text measurement trait, [TextMeasure].
//!
//! The host handles input and timing and owns a backend-specific Surface.
//! The view borrows a painter for one render call. A backend implements
//! [Painter] for its surfaces and [TextMeasure] over the same font bytes, so a
//! view can shape, measure and anchor text without depending on the renderer.
//! The portable traits work without a native window or GPU.
#![forbid(unsafe_code)]

use std::time::Duration;

pub mod recording;
mod text;

pub use text::{
    LaidOutLine, PlacedRun, ShapedGlyph, ShapedRun, TextError, TextLayout, TextMeasure, TextStyle,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point(pub f64, pub f64);

/// Left, top, width and height. Right and bottom edges are excluded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect(pub f64, pub f64, pub f64, pub f64);

impl Rect {
    pub fn contains(self, Point(x, y): Point) -> bool {
        x >= self.0 && y >= self.1 && x < self.0 + self.2 && y < self.1 + self.3
    }
}

/// Uniform document zoom and translation in logical units. The host owns DPI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub offset: Point,
    pub scale: f64,
}

impl Transform {
    pub const IDENTITY: Transform = Transform {
        offset: Point(0., 0.),
        scale: 1.,
    };

    pub fn to_view(self, Point(x, y): Point) -> Point {
        Point(
            self.offset.0 + x * self.scale,
            self.offset.1 + y * self.scale,
        )
    }
    pub fn to_page(self, Point(x, y): Point) -> Point {
        Point(
            (x - self.offset.0) / self.scale,
            (y - self.offset.1) / self.scale,
        )
    }
}

/// Red, green, blue and alpha in that order, each from 0 through 255.
/// Colors are unpremultiplied sRGB.
pub type Rgba = [u8; 4];

/// Key into the backend's font resources. The backend assigns it when it
/// loads a face from bundled bytes; [TextMeasure] and [Painter] use the same
/// key for the same face. One `FontId` names exactly one face, never a
/// system lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FontId(pub u32);

/// An OpenType glyph index in a particular face. `0` is `.notdef` and is
/// never a valid glyph to draw.
pub type GlyphId = u16;

/// One glyph positioned at its baseline origin, in the painter's current
/// logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub id: GlyphId,
    pub baseline: Point,
}

/// Draw into the current target. A backend can supply this through its
/// concrete Surface without exposing that type to a [View].
/// All coordinates are logical, top-left origin, x right and y down.
/// Save and restore cover both transform and clip.
pub trait Painter {
    fn save(&mut self);
    fn restore(&mut self);
    /// Compose with the current mapping. A child point p maps to parent(child(p)).
    /// A transform leaves the existing clip fixed in the target's coordinates.
    fn transform(&mut self, transform: Transform);
    /// Intersect the existing clip with this rectangle under the current transform.
    fn clip(&mut self, rect: Rect);
    fn fill(&mut self, rect: Rect, color: Rgba);
    /// A stroked segment with butt caps.
    fn line(&mut self, from: Point, to: Point, width: f64, color: Rgba);
    /// One positioned glyph run in one face at one size (in logical units per
    /// em). Glyph IDs belong to `font`, usually obtained from [TextMeasure].
    /// A backend reports an unknown font or an invalid glyph through its
    /// Surface rather than substituting another face.
    fn glyphs(&mut self, font: FontId, size: f64, glyphs: &[Glyph], color: Rgba);
}

/// Each true flag requests work. False never cancels a pending request.
/// Hosts can coalesce redraw requests while preserving ordered input samples.
/// A final paint can leave next_frame false.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reply {
    pub handled: bool,
    pub redraw: bool,
    pub next_frame: bool,
}

/// A deliberately small set of interactions. Native details remain in the host.
#[non_exhaustive]
#[derive(Debug, Clone, Copy)]
pub enum Event<'a> {
    /// One completed primary activation in view coordinates. Exclude cancelled drags.
    Click(Point),
    /// One unmodified logical key press, excluding auto-repeat and text composition.
    Key(&'a str),
    /// Relative scale since the preceding sample. Preserve fractional factors
    /// and the logical anchor of each sample, including those between frames.
    Zoom {
        anchor: Point,
        factor: f64,
    },
    Frame,
}

/// A view borrows a [Painter] for the duration of each render call.
/// Rendering reads a snapshot. Only callbacks update state.
/// A static view can implement render alone.
pub trait View {
    fn render(&self, painter: &mut dyn Painter);
    fn on_click(&mut self, _at: Point, _now: Duration) -> Reply {
        Reply::default()
    }
    fn on_key(&mut self, _key: &str, _now: Duration) -> Reply {
        Reply::default()
    }
    fn on_zoom(&mut self, _anchor: Point, _factor: f64, _now: Duration) -> Reply {
        Reply::default()
    }
    fn on_frame(&mut self, _now: Duration) -> Reply {
        Reply::default()
    }
}

/// Both native input and headless tests use this synchronous entry point.
/// Pass each input's monotonic sample time (or receipt time if unavailable).
/// Preserve delivery order for equal timestamps. Frames use the same time base.
pub fn dispatch(view: &mut dyn View, event: Event<'_>, now: Duration) -> Reply {
    match event {
        Event::Click(p) => view.on_click(p, now),
        Event::Key(k) => view.on_key(k, now),
        Event::Zoom { anchor, factor } => view.on_zoom(anchor, factor, now),
        Event::Frame => view.on_frame(now),
    }
}
