//! Stavro Graphics provides a portable drawing trait, [Painter], and a
//! portable text measurement trait, [TextMeasure]. [anim] animates values,
//! [viewport] is an optional zoomable, scrollable page transform and [path]
//! holds the vector types (paths, strokes, gradients, affine maps) the
//! painter fills, strokes and clips with, and [image] holds images, layers
//! and offscreen rendering, [mesh] holds textured triangle meshes that
//! deform an image, and [nest] places a child drawing in a parent, and [mod@print] holds physical page geometry (paper
//! sizes in points, margins, pixels at a dpi) for print and export surfaces,
//! and [cache] holds a byte-budget LRU cache with hit, miss and eviction
//! counters for rebuildable resources (rendered pages, layouts), and
//! [text_input] converts between UTF-8 and UTF-16 text offsets, and [work]
//! counts what a frame cost. [record] keeps a drawing as its commands, to
//! replay it, and [tiles] keeps a large one as images under a memory budget.
//!
//! Every text position is a byte offset into the UTF-8 text. The places where
//! text can be inserted are the carets of [Paragraph::carets], never inside a
//! letter with its marks. A layout is plain data: a worker thread can measure
//! and hand it to the thread that draws. It keeps the [FontSetId] it was
//! measured with, and a backend refuses to draw it with other fonts.
//!
//! The feature `test-support` adds the module `recording`: a painter, a
//! surface and an offscreen that record what is drawn, and a synthetic text
//! measure, for tests without a renderer. It is off by default.
//!
//! The host owns a backend-specific Surface, and drawing code borrows a
//! painter from it for one pass. Input, focus, accessibility and scheduling
//! are not here: the optional crate `stavro-application` has them. A backend implements
//! [Painter] for its surfaces and [TextMeasure] over the same font bytes, so a
//! drawing can shape, measure and anchor text without depending on the renderer.
//! The portable traits work without a native window or GPU.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod anim;
pub mod cache;
mod damage;
mod font_data;
pub mod image;
pub mod mesh;
pub mod nest;
mod paragraph;
pub mod path;
pub mod print;
pub mod record;
#[cfg(any(test, feature = "test-support"))]
pub mod recording;
mod text;
pub mod text_input;
pub mod tiles;
pub mod viewport;
pub mod work;

pub use damage::Damage;
pub use font_data::{FontSetId, GlyphMetrics, MetricsError, StaleFonts, Substitution};
pub use image::{
    Blend, CountingPainter, Image, ImageId, Layer, Mask, Offscreen, OffscreenError, PaintCounts,
    Shadow,
};
pub use mesh::{Mesh, MeshError};
pub use path::{
    Affine, Cap, Contour, Dash, FillRule, GradientStop, Join, Paint, Path, Stroke, Verb,
};

pub use paragraph::{
    validate_spans, Affinity, Caret, CaretRect, Cluster, Direction, Grapheme, Paragraph,
    ParagraphLine, TextSpan,
};
pub use record::Recording;
pub use text::{
    GlyphText, LaidOutLine, PlacedRun, ShapedGlyph, ShapedRun, TextError, TextLayout, TextMeasure,
    TextStyle, WordBreak,
};
pub use tiles::{TileStats, Tiles};
pub use work::{Work, WorkMeter};

/// A position or displacement, `(x, y)` in logical units (logical px), x right
/// and y down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point(pub f64, pub f64);

/// Left, top, width and height. Right and bottom edges are excluded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect(pub f64, pub f64, pub f64, pub f64);

impl Rect {
    /// Whether the point is inside: left and top edges are included, right and
    /// bottom are not.
    pub fn contains(self, Point(x, y): Point) -> bool {
        x >= self.0 && y >= self.1 && x < self.0 + self.2 && y < self.1 + self.3
    }
}

/// Uniform document zoom and translation in logical units. The host owns DPI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    /// Where the page origin lands, in view units.
    pub offset: Point,
    /// View units per page unit; 1 is actual size. Must not be zero for
    /// [Transform::to_page].
    pub scale: f64,
}

impl Transform {
    /// No translation and a scale of 1.
    pub const IDENTITY: Transform = Transform {
        offset: Point(0., 0.),
        scale: 1.,
    };

    /// Map a page point to view units: `offset + p * scale`.
    pub fn to_view(self, Point(x, y): Point) -> Point {
        Point(
            self.offset.0 + x * self.scale,
            self.offset.1 + y * self.scale,
        )
    }
    /// Map a view point to page units, the inverse of [Transform::to_view]. A
    /// zero scale gives non-finite coordinates.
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
    /// Glyph index in the face of the run it is drawn with.
    pub id: GlyphId,
    /// The glyph's origin on the baseline, in the painter's current logical
    /// coordinates.
    pub baseline: Point,
}

/// A [Painter] operation that a backend may not have: one per method that
/// has a default and draws something else, or nothing, without an override.
/// [Painter::glyphs_with_text] and [Painter::glyph_run] are not listed; their
/// defaults draw the glyphs.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    /// [Painter::polyline]
    Polyline,
    /// [Painter::concat] with rotation, skew or a non-uniform scale
    Concat,
    /// [Painter::clip_path]
    ClipPath,
    /// [Painter::fill_path]
    FillPath,
    /// [Painter::stroke_path]
    StrokePath,
    /// [Painter::draw_image]
    DrawImage,
    /// [Painter::save_layer] with opacity, blend, mask or shadow
    SaveLayer,
    /// [Painter::draw_mesh]
    DrawMesh,
}

impl Capability {
    /// Every capability this version knows, for a test of a complete backend.
    pub const ALL: &'static [Capability] = &[
        Capability::Polyline,
        Capability::Concat,
        Capability::ClipPath,
        Capability::FillPath,
        Capability::StrokePath,
        Capability::DrawImage,
        Capability::SaveLayer,
        Capability::DrawMesh,
    ];
}

/// Draw into the current target. A backend can supply this through its
/// concrete Surface without exposing that type to the
/// drawing code.
/// All coordinates are logical, top-left origin, x right and y down.
/// Save and restore cover both transform and clip.
///
/// Only the methods without a default are required: `save` through `glyphs`,
/// the first published set. Every method added since has a default, and so
/// will every later one, so a painter written against an older version keeps
/// compiling. A default that cannot do the whole operation says so through
/// [Painter::unsupported], and [Painter::supports] answers beforehand. A
/// painter that forwards to another forwards those two as well.
pub trait Painter {
    /// Push the current transform and clip.
    fn save(&mut self);
    /// Return to the transform and clip of the matching [Painter::save] or
    /// [Painter::save_layer]; after a layer, this also composites it.
    fn restore(&mut self);
    /// Compose with the current mapping. A child point p maps to parent(child(p)).
    /// A transform leaves the existing clip fixed in the target's coordinates.
    fn transform(&mut self, transform: Transform);
    /// Intersect the existing clip with this rectangle under the current transform.
    fn clip(&mut self, rect: Rect);
    /// Fill the rectangle with a colour, under the current transform and clip.
    fn fill(&mut self, rect: Rect, color: Rgba);
    /// A stroked segment with butt caps.
    fn line(&mut self, from: Point, to: Point, width: f64, color: Rgba);
    /// One positioned glyph run in one face at one size (in logical units per
    /// em). Glyph IDs belong to `font`, usually obtained from [TextMeasure].
    /// A backend reports an unknown font or an invalid glyph through its
    /// Surface rather than substituting another face.
    fn glyphs(&mut self, font: FontId, size: f64, glyphs: &[Glyph], color: Rgba);
    /// [Painter::glyphs] with the text they spell. Only a Surface that keeps
    /// text (PDF) uses it; elsewhere this is `glyphs`.
    fn glyphs_with_text(
        &mut self,
        font: FontId,
        size: f64,
        glyphs: &[Glyph],
        _text: &GlyphText,
        color: Rgba,
    ) {
        self.glyphs(font, size, glyphs, color);
    }
    /// A run of a measured text, as [PlacedRun::draw] draws it. A backend
    /// that knows its fonts compares them with [PlacedRun::fonts] and, when
    /// they differ, draws nothing and reports [StaleFonts] through its
    /// Surface; [Painter::glyphs] cannot make that check. A painter that
    /// forwards to another forwards this too, or the check is lost.
    ///
    /// Default: [Painter::glyphs_with_text], without a check.
    fn glyph_run(&mut self, run: &PlacedRun, color: Rgba) {
        self.glyphs_with_text(run.font, run.size, &run.glyphs, &run.source, color);
    }
    /// Whether this painter draws `capability` as documented. The default is
    /// no, which matches the default methods: a painter that overrides one
    /// overrides this too. A view asks when it has another way to draw.
    fn supports(&self, _capability: Capability) -> bool {
        false
    }
    /// A default method could not do what it was asked. A backend with an
    /// error list records this there, so the missing drawing is visible;
    /// the default ignores it, because the trait has nowhere to put it.
    fn unsupported(&mut self, _capability: Capability) {}
    /// A stroked polyline with round caps and round joins, drawn as one
    /// shape: a translucent color covers each pixel once. A single point
    /// draws a round dot of diameter `width`. An empty slice draws nothing.
    ///
    /// Default: draws nothing and reports [Capability::Polyline].
    fn polyline(&mut self, points: &[Point], width: f64, color: Rgba) {
        let _ = (width, color);
        if !points.is_empty() {
            self.unsupported(Capability::Polyline);
        }
    }
    /// Compose a general affine map (rotation, skew, non-uniform scale)
    /// with the current mapping, like [Painter::transform]: a child point p
    /// maps to parent(m(p)). The existing clip stays fixed in the target.
    /// A singular or non-finite map is reported by the backend and ignored.
    ///
    /// Default: a translation with a uniform scale is a
    /// [Painter::transform]; any other map is ignored and reported as
    /// [Capability::Concat].
    fn concat(&mut self, m: Affine) {
        if m.b == 0. && m.c == 0. && m.a == m.d && m.a > 0. && m.is_finite() {
            self.transform(Transform {
                offset: Point(m.e, m.f),
                scale: m.a,
            });
        } else {
            self.unsupported(Capability::Concat);
        }
    }
    /// Intersect the existing clip with the path's interior (by its fill
    /// rule) under the current transform, anti-aliased like a fill.
    ///
    /// Default: clips to the path's bounds, which hold all of its interior,
    /// and reports [Capability::ClipPath].
    fn clip_path(&mut self, path: &Path) {
        self.clip(path.control_bounds().unwrap_or(Rect(0., 0., 0., 0.)));
        self.unsupported(Capability::ClipPath);
    }
    /// Fill the path's interior by its fill rule. Open subpaths are closed
    /// implicitly. One call draws the whole compound path as one shape.
    ///
    /// Default: draws nothing and reports [Capability::FillPath].
    fn fill_path(&mut self, path: &Path, paint: &Paint) {
        let _ = paint;
        if !path.is_empty() {
            self.unsupported(Capability::FillPath);
        }
    }
    /// Outline the path with `stroke` (width, joins, caps, dashes), drawn
    /// as one shape: overlaps and joins cover each pixel once.
    ///
    /// Default: draws nothing and reports [Capability::StrokePath].
    fn stroke_path(&mut self, path: &Path, stroke: &Stroke, paint: &Paint) {
        let _ = (stroke, paint);
        if !path.is_empty() {
            self.unsupported(Capability::StrokePath);
        }
    }
    /// Draw the `src` region of `image` (in the image's logical units, see
    /// [Image::size]) scaled into `dst`, with `opacity` from 0 through 1,
    /// sampled bilinearly. `src` is clamped to the image; an empty `src` or
    /// `dst` draws nothing. An image the backend did not make (another
    /// backend's handle) is reported by the backend and not drawn.
    ///
    /// Default: draws nothing and reports [Capability::DrawImage].
    fn draw_image(&mut self, image: &Image, src: Rect, dst: Rect, opacity: f64) {
        let _ = (image, src, dst, opacity);
        self.unsupported(Capability::DrawImage);
    }
    /// Start a group that the matching [Painter::restore] composites once
    /// with the layer's opacity, blend mode, mask and shadow. It also saves
    /// the transform and clip like [Painter::save].
    ///
    /// Default: [Painter::save], so the matching restore still balances.
    /// The content is drawn without the layer's effects, and a layer that
    /// has any is reported as [Capability::SaveLayer].
    fn save_layer(&mut self, layer: &Layer) {
        self.save();
        let plain = Layer {
            bounds: layer.bounds,
            ..Layer::default()
        };
        if *layer != plain {
            self.unsupported(Capability::SaveLayer);
        }
    }
    /// Draw `image` through the triangles of `mesh` (see [mesh]): each
    /// triangle shows the image region under its texture coordinates,
    /// mapped linearly onto its positions, multiplied by the interpolated
    /// vertex colours if any, with `opacity` from 0 through 1. Sampling is
    /// bilinear like [Painter::draw_image]. An invalid mesh
    /// ([Mesh::validate]) or another backend's image is reported by the
    /// backend and not drawn.
    ///
    /// Default: draws nothing and reports [Capability::DrawMesh].
    fn draw_mesh(&mut self, image: &Image, mesh: &Mesh, opacity: f64) {
        let _ = (image, opacity);
        if !mesh.is_empty() {
            self.unsupported(Capability::DrawMesh);
        }
    }
}
