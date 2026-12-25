//! Stavro Graphics provides two portable traits, [View] and [Painter], and a
//! portable text measurement trait, [TextMeasure]. [anim] animates values,
//! [viewport] is an optional zoomable, scrollable page transform and [path]
//! holds the vector types (paths, strokes, gradients, affine maps) the
//! painter fills, strokes and clips with, and [image] holds images, layers
//! and offscreen rendering, [mesh] holds textured triangle meshes that
//! deform an image, and [nest] places child views in a parent and
//! routes input to them, and [mod@print] holds physical page geometry (paper
//! sizes in points, margins, pixels at a dpi) for print and export surfaces,
//! and [cache] holds a byte-budget LRU cache with hit, miss and eviction
//! counters for rebuildable resources (rendered pages, layouts), and
//! [text_input] is the composition model hosts translate input methods to.
//!
//! The host handles input and timing and owns a backend-specific Surface.
//! The view borrows a painter for one render call. A backend implements
//! [Painter] for its surfaces and [TextMeasure] over the same font bytes, so a
//! view can shape, measure and anchor text without depending on the renderer.
//! The portable traits work without a native window or GPU.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::time::Duration;

pub mod access;
pub mod anim;
pub mod cache;
mod damage;
pub mod image;
pub mod mesh;
pub mod nest;
mod paragraph;
pub mod path;
pub mod pointer;
pub mod print;
pub mod recording;
mod text;
pub mod text_input;
pub mod viewport;

pub use damage::Damage;
pub use image::{
    Blend, CountingPainter, Image, ImageId, Layer, Mask, Offscreen, OffscreenError, PaintCounts,
    Shadow,
};
pub use mesh::{Mesh, MeshError};
pub use path::{
    Affine, Cap, Contour, Dash, FillRule, GradientStop, Join, Paint, Path, Stroke, Verb,
};
pub use pointer::{PointerId, PointerKind, PointerPhase, PointerSample, Tilt, VelocityTracker};

pub use paragraph::{
    validate_spans, Affinity, Caret, CaretRect, Cluster, Direction, Grapheme, Motion, Paragraph,
    ParagraphLine, TextSpan,
};
pub use text::{
    GlyphText, LaidOutLine, PlacedRun, ShapedGlyph, ShapedRun, TextError, TextLayout, TextMeasure,
    TextStyle, WordBreak,
};
pub use text_input::{TextEdit, TextTarget};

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
/// [Painter::glyphs_with_text] is not listed; its default draws the glyphs.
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
/// concrete Surface without exposing that type to a [View].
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

/// Each true flag requests work. False never cancels a pending request.
/// Hosts can coalesce redraw requests while preserving ordered input samples.
/// A final paint can leave next_frame false.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Reply {
    /// The view used the input.
    pub handled: bool,
    /// Something on screen changed and needs painting; [Reply::damage] says
    /// where.
    pub redraw: bool,
    /// What `redraw` repaints; meaningless without it. A view that does not
    /// say (the default) asks for all of itself.
    pub damage: Damage,
    /// Ask the host for another [Event::Frame].
    pub next_frame: bool,
    /// Meaningful on a [PointerPhase::Down]: the view claims this contact.
    /// The host keeps delivering its samples, also outside the drawing
    /// area, until up or cancel (web `setPointerCapture`, the OS's implicit
    /// grab on desktop, UIKit's touch ownership) and runs none of its own
    /// gestures (click, pan) for it.
    pub capture: bool,
}

impl Reply {
    /// A repaint of `damage` only, not handled and without another frame.
    pub fn repaint(damage: Damage) -> Reply {
        Reply {
            redraw: true,
            damage,
            ..Reply::default()
        }
    }

    /// The same reply with its damage changed by `f`, if it redraws.
    pub fn map_damage(self, f: impl FnOnce(Damage) -> Damage) -> Reply {
        let damage = if self.redraw {
            f(self.damage)
        } else {
            self.damage
        };
        Reply { damage, ..self }
    }

    /// Combine two replies: each requested flag survives, and the damage
    /// covers what both repaint.
    pub fn merge(self, other: Reply) -> Reply {
        Reply {
            damage: match (self.redraw, other.redraw) {
                (true, true) => self.damage.union(other.damage),
                (false, true) => other.damage,
                _ => self.damage,
            },
            handled: self.handled || other.handled,
            redraw: self.redraw || other.redraw,
            next_frame: self.next_frame || other.next_frame,
            capture: self.capture || other.capture,
        }
    }
}

/// Modifier keys held during a key press or pointer sample, as far as the
/// host knows them. `command` is Control on Windows and Linux and Command
/// on Apple platforms (the platform's shortcut key).
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Modifiers {
    /// Shift is held.
    pub shift: bool,
    /// Alt (Option on Apple platforms) is held.
    pub alt: bool,
    /// The platform's shortcut key is held: Control, or Command on Apple
    /// platforms.
    pub command: bool,
}

impl Modifiers {
    /// No modifiers held.
    pub const NONE: Modifiers = Modifiers {
        shift: false,
        alt: false,
        command: false,
    };
    /// Shift alone.
    pub const SHIFT: Modifiers = Modifiers {
        shift: true,
        alt: false,
        command: false,
    };
    /// Whether any modifier is held.
    pub fn any(self) -> bool {
        self.shift || self.alt || self.command
    }
}

/// A deliberately small set of interactions. Native details remain in the host.
#[non_exhaustive]
#[derive(Debug, Clone, Copy)]
pub enum Event<'a> {
    /// One completed primary activation in view coordinates. Exclude cancelled drags.
    Click(Point),
    /// One unmodified logical key press, excluding auto-repeat and text composition.
    Key(&'a str),
    /// A key press with at least one modifier held (Shift+ArrowRight to
    /// extend a selection). Hosts send the modified form instead of
    /// [Event::Key], never both; keys the host keeps for itself (its own
    /// shortcuts) are not sent. Navigation keys (arrows, Home, End) repeat
    /// while held, as in a text editor.
    ModifiedKey {
        /// The logical key's name, as in [Event::Key], for example
        /// `"ArrowRight"`.
        key: &'a str,
        /// The modifiers held with it.
        modifiers: Modifiers,
    },
    /// Relative scale since the preceding sample. Preserve fractional factors
    /// and the logical anchor of each sample, including those between frames.
    Zoom {
        /// The fixed point of the zoom, in view units.
        anchor: Point,
        /// Scale relative to the previous sample; above 1 zooms in.
        factor: f64,
    },
    /// A drag or two-finger scroll by `delta` view units. Positive x moves
    /// the content right, positive y moves it down.
    Pan {
        /// Movement of the content in view units.
        delta: Point,
    },
    /// A discrete scroll step (a mouse-wheel notch, a line or page step) by
    /// `delta` view units. Positive y scrolls toward the end of the
    /// document (the content moves up), as a wheel's delta. Continuous,
    /// direct-manipulation scrolling (a trackpad's pixel deltas) is
    /// [Event::Pan]. A view may ease scroll steps.
    Scroll {
        /// Scroll distance in view units.
        delta: Point,
    },
    /// The end of a pan gesture (the drag or two-finger scroll lifted) with
    /// the release velocity in view units per second, in the direction of
    /// [Event::Pan]. A view may continue the motion (inertial panning).
    /// Hosts whose OS already sends momentum as more pans report zero.
    PanEnd {
        /// Release velocity in view units per second.
        velocity: Point,
    },
    /// One committed pointer sample (mouse, touch or pen). Coalesced
    /// samples are sent one by one, in order, each at its own time.
    Pointer(PointerSample),
    /// Opt-in: the OS's predicted continuation of contact `id`, newest last,
    /// in view coordinates. Display only; it replaces any earlier prediction
    /// for the contact and is never part of the committed input. Hosts
    /// without predictions never send it.
    Predicted {
        /// The contact being predicted.
        id: PointerId,
        /// Predicted positions in view units, newest last.
        points: &'a [Point],
    },
    /// A change from an input method: composed, committed or replaced text
    /// (see [text_input]). Hosts send it only while [View::text_target] is
    /// `Some`; a key an input method consumed is not also sent as a key.
    Text(TextEdit<'a>),
    /// An animation tick a view asked for with [Reply::next_frame]; its time is
    /// the `now` it is dispatched with.
    Frame,
}

/// A view borrows a [Painter] for the duration of each render call.
/// Rendering reads a snapshot. Only callbacks update state.
/// A static view can implement render alone.
pub trait View {
    /// Draw the current state in view units. It must not change state.
    fn render(&self, painter: &mut dyn Painter);
    /// A completed primary activation at `_at` in view units. `_now` is the
    /// host's monotonic time, as in every callback. The default ignores it.
    fn on_click(&mut self, _at: Point, _now: Duration) -> Reply {
        Reply::default()
    }
    /// An unmodified key press ([Event::Key]). The default ignores it.
    fn on_key(&mut self, _key: &str, _now: Duration) -> Reply {
        Reply::default()
    }
    /// A key press with modifiers ([Event::ModifiedKey]). The default ignores
    /// it.
    fn on_modified_key(&mut self, _key: &str, _modifiers: Modifiers, _now: Duration) -> Reply {
        Reply::default()
    }
    /// Zoom by the relative `_factor` about `_anchor` in view units
    /// ([Event::Zoom]). The default ignores it.
    fn on_zoom(&mut self, _anchor: Point, _factor: f64, _now: Duration) -> Reply {
        Reply::default()
    }
    /// A direct-manipulation pan by `_delta` view units ([Event::Pan]). The
    /// default ignores it.
    fn on_pan(&mut self, _delta: Point, _now: Duration) -> Reply {
        Reply::default()
    }
    /// A discrete scroll step of `_delta` view units ([Event::Scroll]). The
    /// default ignores it.
    fn on_scroll(&mut self, _delta: Point, _now: Duration) -> Reply {
        Reply::default()
    }
    /// The end of a pan with the release `_velocity` in view units per second
    /// ([Event::PanEnd]). The default ignores it.
    fn on_pan_end(&mut self, _velocity: Point, _now: Duration) -> Reply {
        Reply::default()
    }
    /// One committed pointer sample ([Event::Pointer]). The default ignores it.
    fn on_pointer(&mut self, _sample: PointerSample, _now: Duration) -> Reply {
        Reply::default()
    }
    /// Predicted positions of a contact, for display only ([Event::Predicted]).
    /// The default ignores them.
    fn on_predicted(&mut self, _id: PointerId, _points: &[Point], _now: Duration) -> Reply {
        Reply::default()
    }
    /// A change from an input method ([Event::Text]). The default ignores it.
    fn on_text(&mut self, _edit: TextEdit<'_>, _now: Duration) -> Reply {
        Reply::default()
    }
    /// The text an input method edits now, or `None` while the view wants
    /// none. A host enables its input method (and an on-screen keyboard)
    /// only for `Some`, and asks again after each input it delivers.
    fn text_target(&self) -> Option<TextTarget> {
        None
    }
    /// Advance animations to `_now` ([Event::Frame]). The default does nothing
    /// and asks for no more frames.
    fn on_frame(&mut self, _now: Duration) -> Reply {
        Reply::default()
    }
    /// Describe the content for assistive technology (M11): append nodes
    /// to `tree` in reading order, root first, bounds in view units. The
    /// default describes nothing.
    fn access(&self, _tree: &mut access::AccessTree) {}
    /// An assistive technology's request on node `id` of the latest
    /// [View::access] tree. The default handles nothing.
    fn on_access_action(
        &mut self,
        _id: access::AccessId,
        _action: access::AccessAction,
        _now: Duration,
    ) -> Reply {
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
        Event::ModifiedKey { key, modifiers } => view.on_modified_key(key, modifiers, now),
        Event::Zoom { anchor, factor } => view.on_zoom(anchor, factor, now),
        Event::Pan { delta } => view.on_pan(delta, now),
        Event::Scroll { delta } => view.on_scroll(delta, now),
        Event::PanEnd { velocity } => view.on_pan_end(velocity, now),
        Event::Pointer(sample) => view.on_pointer(sample, now),
        Event::Predicted { id, points } => view.on_predicted(id, points, now),
        Event::Text(edit) => view.on_text(edit, now),
        Event::Frame => view.on_frame(now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Static;
    impl View for Static {
        fn render(&self, _: &mut dyn Painter) {}
    }

    #[derive(Default)]
    struct Log(Vec<String>);
    impl View for Log {
        fn render(&self, _: &mut dyn Painter) {}
        fn on_pan(&mut self, d: Point, now: Duration) -> Reply {
            self.0
                .push(format!("pan {} {} @{}", d.0, d.1, now.as_micros()));
            Reply::default()
        }
        fn on_pointer(&mut self, s: PointerSample, now: Duration) -> Reply {
            self.0.push(format!(
                "pointer {:?} {:?} {:?} @{}",
                s.kind,
                s.phase,
                s.pressure,
                now.as_micros()
            ));
            Reply::default()
        }
    }

    #[test]
    fn pan_and_pointer_default_to_unhandled_and_dispatch_in_order() {
        let sample = PointerSample::new(
            PointerId(1),
            PointerKind::Pen,
            PointerPhase::Down,
            Point(1., 2.),
        )
        .with_pressure(0.25);
        let t = Duration::from_micros(7);
        assert_eq!(
            dispatch(
                &mut Static,
                Event::Pan {
                    delta: Point(1., 1.)
                },
                t
            ),
            Reply::default()
        );
        assert_eq!(
            dispatch(&mut Static, Event::Pointer(sample), t),
            Reply::default()
        );
        assert_eq!(
            dispatch(
                &mut Static,
                Event::Predicted {
                    id: PointerId(1),
                    points: &[Point(3., 3.)]
                },
                t
            ),
            Reply::default()
        );
        let mut log = Log::default();
        dispatch(&mut log, Event::Pointer(sample), t);
        dispatch(
            &mut log,
            Event::Pan {
                delta: Point(-3., 0.5),
            },
            t,
        );
        assert_eq!(log.0, ["pointer Pen Down Some(0.25) @7", "pan -3 0.5 @7"]);
    }

    #[test]
    fn modified_keys_default_to_unhandled_and_reach_the_view() {
        struct Keys(Vec<(String, Modifiers)>);
        impl View for Keys {
            fn render(&self, _: &mut dyn Painter) {}
            fn on_modified_key(&mut self, key: &str, m: Modifiers, _: Duration) -> Reply {
                self.0.push((key.to_owned(), m));
                Reply {
                    handled: true,
                    ..Reply::default()
                }
            }
        }
        let e = Event::ModifiedKey {
            key: "ArrowRight",
            modifiers: Modifiers::SHIFT,
        };
        assert_eq!(dispatch(&mut Static, e, Duration::ZERO), Reply::default());
        let mut k = Keys(Vec::new());
        assert!(dispatch(&mut k, e, Duration::ZERO).handled);
        assert_eq!(k.0, [("ArrowRight".to_owned(), Modifiers::SHIFT)]);
        assert!(Modifiers::SHIFT.any() && !Modifiers::NONE.any());
    }

    #[test]
    fn merged_replies_keep_every_request() {
        let a = Reply {
            redraw: true,
            ..Reply::default()
        };
        let b = Reply {
            capture: true,
            next_frame: true,
            ..Reply::default()
        };
        let m = a.merge(b);
        assert!(m.redraw && m.capture && m.next_frame && !m.handled);
    }
}
