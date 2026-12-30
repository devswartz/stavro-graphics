//! Images, layers and offscreen rendering (M5).
//!
//! - [Image] is an opaque, reference-counted handle to pixels a backend
//!   owns: a decoded bitmap or the content of an offscreen surface. The
//!   portable side sees only its id, its pixel size and its density; the
//!   backend keeps its own resource (a Skia raster image, a GPU texture, a
//!   recorded op list) behind it. A handle never names a Surface.
//! - [Layer] groups drawing between [Painter::save_layer] and the matching
//!   [Painter::restore], then composites it once with an opacity, a blend
//!   mode, an optional [Mask] and an optional [Shadow].
//! - [Offscreen] draws into a backend surface compatible with the host's
//!   target (a CPU raster, a GPU render target) and returns its content as
//!   an [Image] that a later pass draws, scales, crops, masks or moves
//!   without drawing the content again. [Offscreen::paint] takes a drawing
//!   closure, [Offscreen::render] any [View].
//! - [CountingPainter] counts what a pass draws, so a host or a test can
//!   show that a cached layer costs one image draw and no text.
//!
//! # Lifetime and invalidation
//!
//! An image lives while any clone of its handle does; dropping the last one
//! frees the backend resource. Content never changes under a handle: every
//! render returns an image with a new [ImageId], so a stale cache is
//! visible as an old id. Passing the old (unique) handle back to
//! [Offscreen::paint] or [Offscreen::render] as `recycle` lets the backend
//! reuse its surface instead of allocating a new one; if other clones are
//! still alive the backend allocates and the old content stays valid for
//! them.

use crate::{Paint, Painter, Point, Rect, Rgba, View};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The identity of one image's content. Ids are unique within a process
/// and never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageId(pub u64);

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

struct Inner {
    id: ImageId,
    width: u32,
    height: u32,
    scale: f64,
    backend: Box<dyn Any>,
}

/// An opaque handle to backend pixels. Cloning shares the same content.
#[derive(Clone)]
pub struct Image(Rc<Inner>);

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Image({} {}x{} px @{})",
            self.0.id.0, self.0.width, self.0.height, self.0.scale
        )
    }
}

/// Two handles are equal when they share content (the same id).
impl PartialEq for Image {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}

impl Image {
    /// For backends: wrap a resource of `width` x `height` pixels at
    /// `scale` pixels per logical unit. Each call makes a new id.
    pub fn new(width: u32, height: u32, scale: f64, backend: impl Any) -> Image {
        Image(Rc::new(Inner {
            id: ImageId(NEXT_ID.fetch_add(1, Ordering::Relaxed)),
            width,
            height,
            scale,
            backend: Box::new(backend),
        }))
    }

    /// The identity of this content, shared by all clones of the handle.
    pub fn id(&self) -> ImageId {
        self.0.id
    }

    /// Size in pixels.
    pub fn pixel_size(&self) -> (u32, u32) {
        (self.0.width, self.0.height)
    }

    /// Pixels per logical unit (2 for an offscreen rendered at device
    /// scale 2; 1 for a decoded bitmap unless the decoder says otherwise).
    pub fn scale(&self) -> f64 {
        self.0.scale
    }

    /// Size in logical units: pixels divided by [Image::scale]. `src`
    /// rectangles in [Painter::draw_image] use these units.
    pub fn size(&self) -> (f64, f64) {
        (
            f64::from(self.0.width) / self.0.scale,
            f64::from(self.0.height) / self.0.scale,
        )
    }

    /// The whole image as a `src` rectangle.
    pub fn bounds(&self) -> Rect {
        let (w, h) = self.size();
        Rect(0., 0., w, h)
    }

    /// For backends: the resource behind the handle, if it is a `T`.
    pub fn backend<T: Any>(&self) -> Option<&T> {
        self.0.backend.downcast_ref()
    }

    /// For backends: take the resource back when this is the only handle
    /// (to recycle its surface). Otherwise the handle is returned.
    pub fn into_backend<T: Any>(self) -> Result<T, Image> {
        if !self.0.backend.is::<T>() {
            return Err(self);
        }
        match Rc::try_unwrap(self.0) {
            Ok(inner) => Ok(*inner
                .backend
                .downcast::<T>()
                .unwrap_or_else(|_| unreachable!("type checked above"))),
            Err(rc) => Err(Image(rc)),
        }
    }

    /// Number of live handles to this content.
    pub fn handles(&self) -> usize {
        Rc::strong_count(&self.0)
    }
}

/// How a layer combines with what is under it. Colours are sRGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Blend {
    /// Source over.
    #[default]
    Normal,
    /// Darkens: a highlighter or ink on paper.
    Multiply,
    /// Lightens.
    Screen,
}

/// A soft mask for a [Layer]: the layer's alpha is multiplied by the mask's
/// alpha at each point, in the coordinates current at `save_layer`. Outside
/// the mask's extent the layer is hidden.
#[derive(Debug, Clone, PartialEq)]
pub enum Mask {
    /// The alpha of a paint, usually a gradient (a fade or a vignette).
    Paint(Paint),
    /// The alpha channel of `image`'s `src` region drawn into `dst`.
    Image {
        /// The image whose alpha channel masks.
        image: Image,
        /// The region of the image used, in the image's logical units.
        src: Rect,
        /// Where that region lands, in the layer's coordinates.
        dst: Rect,
    },
}

/// A drop shadow cast by the layer's content: its alpha, blurred with a
/// Gaussian of standard deviation `blur` logical units, tinted `color` and
/// moved by `offset`, drawn under the content.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    /// How far the shadow is moved from the content, in logical units.
    pub offset: Point,
    /// Standard deviation of the Gaussian blur, in logical units.
    pub blur: f64,
    /// The shadow's tint, unpremultiplied sRGB.
    pub color: Rgba,
}

/// A group composited once when its [Painter::restore] runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// 0 (invisible) through 1.
    pub opacity: f64,
    /// How the group combines with what is under it.
    pub blend: Blend,
    /// Optional soft mask that multiplies the group's alpha.
    pub mask: Option<Mask>,
    /// Optional drop shadow drawn under the group.
    pub shadow: Option<Shadow>,
    /// Optional hint: the content stays inside this rectangle (current
    /// coordinates), so a backend may allocate less. Drawing outside it may
    /// be lost.
    pub bounds: Option<Rect>,
}

impl Default for Layer {
    fn default() -> Self {
        Layer {
            opacity: 1.,
            blend: Blend::Normal,
            mask: None,
            shadow: None,
            bounds: None,
        }
    }
}

impl Layer {
    /// A default layer with this opacity, 0 through 1.
    pub fn opacity(opacity: f64) -> Layer {
        Layer {
            opacity,
            ..Layer::default()
        }
    }
    /// Set the blend mode.
    pub fn blend(mut self, blend: Blend) -> Layer {
        self.blend = blend;
        self
    }
    /// Set the soft mask.
    pub fn mask(mut self, mask: Mask) -> Layer {
        self.mask = Some(mask);
        self
    }
    /// Set the drop shadow.
    pub fn shadow(mut self, shadow: Shadow) -> Layer {
        self.shadow = Some(shadow);
        self
    }
    /// Set the bounds hint (see [Layer::bounds]).
    pub fn bounds(mut self, bounds: Rect) -> Layer {
        self.bounds = Some(bounds);
        self
    }
}

/// Why an offscreen render failed.
#[derive(Debug, Clone, PartialEq)]
pub enum OffscreenError {
    /// A zero, negative, non-finite or oversized surface.
    BadSize(f64, f64, f64),
    /// The backend could not allocate a surface (out of GPU memory, no context).
    Unavailable(String),
    /// The pass drew with errors (the backend's own descriptions).
    Paint(Vec<String>),
}

impl std::fmt::Display for OffscreenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadSize(w, h, s) => write!(f, "bad offscreen size {w} x {h} at scale {s}"),
            Self::Unavailable(e) => write!(f, "no offscreen surface: {e}"),
            Self::Paint(e) => write!(f, "offscreen paint errors: {}", e.join("; ")),
        }
    }
}

impl std::error::Error for OffscreenError {}

/// Offscreen rendering, supplied by a host's backend. The surface behind it
/// stays concrete in the backend; the caller sees only the [Image].
pub trait Offscreen {
    /// Render `view` once into a transparent offscreen surface of
    /// `width` x `height` logical units at `scale` pixels per unit (pixel
    /// size rounded up), compatible with the host's target: on a GPU
    /// backend the result stays in GPU memory. `recycle` hands back an
    /// image this backend made earlier; if it is the only handle and has
    /// the same pixel size, its surface is reused.
    fn render(
        &mut self,
        view: &dyn View,
        width: f64,
        height: f64,
        scale: f64,
        recycle: Option<Image>,
    ) -> Result<Image, OffscreenError>;

    /// [Offscreen::render] for a drawing closure instead of a [View]: `draw`
    /// draws the whole content in logical units, and nothing else is asked of
    /// the caller. Size, scale, `recycle` and errors are those of `render`.
    /// `draw` is not called when no surface can be had. A backend may call it
    /// more than once for one image, so it must draw the same each time.
    ///
    /// ```
    /// use stavro_graphics::{recording, Image, Offscreen, OffscreenError, Rect};
    ///
    /// fn badge(o: &mut dyn Offscreen, old: Option<Image>) -> Result<Image, OffscreenError> {
    ///     o.paint(40., 30., 2., old, &mut |p| {
    ///         p.fill(Rect(0., 0., 40., 30.), [90, 160, 40, 255]);
    ///     })
    /// }
    /// let image = badge(&mut recording::Offscreen::default(), None)?;
    /// assert_eq!(image.pixel_size(), (80, 60));
    /// # Ok::<(), OffscreenError>(())
    /// ```
    ///
    /// Default: `render` with a private view that calls `draw`. A backend
    /// whose `render` calls `paint` must implement `paint` itself.
    fn paint(
        &mut self,
        width: f64,
        height: f64,
        scale: f64,
        recycle: Option<Image>,
        draw: &mut dyn FnMut(&mut dyn Painter),
    ) -> Result<Image, OffscreenError> {
        /// `View::render` takes `&self`, the closure `&mut self`. The cell
        /// is borrowed for one call; a painter cannot reach the view, so
        /// the calls do not nest.
        struct Drawing<'a>(RefCell<Draw<'a>>);
        type Draw<'a> = &'a mut dyn FnMut(&mut dyn Painter);
        impl View for Drawing<'_> {
            fn render(&self, painter: &mut dyn Painter) {
                (self.0.borrow_mut())(painter)
            }
        }
        self.render(&Drawing(RefCell::new(draw)), width, height, scale, recycle)
    }
}

/// Pixel size of an offscreen surface, or the error for a bad request.
pub fn pixel_size(width: f64, height: f64, scale: f64) -> Result<(u32, u32), OffscreenError> {
    let px = |v: f64| (v * scale).ceil();
    let ok = [width, height, scale]
        .iter()
        .all(|v| v.is_finite() && *v > 0.)
        && px(width) <= 16384.
        && px(height) <= 16384.;
    if ok {
        Ok((px(width) as u32, px(height) as u32))
    } else {
        Err(OffscreenError::BadSize(width, height, scale))
    }
}

/// Calls a pass made, by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PaintCounts {
    /// Glyph runs (each one shaped run drawn).
    pub glyph_runs: u64,
    /// Glyphs in those runs.
    pub glyphs: u64,
    /// Filled rectangles, lines, polylines and path fills and strokes.
    pub shapes: u64,
    /// Image draws.
    pub images: u64,
    /// Layers started with [Painter::save_layer].
    pub layers: u64,
    /// Mesh draws (each one textured mesh).
    pub meshes: u64,
    /// Every painter call, including save, restore, transforms and clips.
    pub calls: u64,
}

/// A [Painter] that forwards every call to another and counts it.
pub struct CountingPainter<'a> {
    inner: &'a mut dyn Painter,
    counts: &'a Cell<PaintCounts>,
}

impl<'a> CountingPainter<'a> {
    /// Counts accumulate into `counts` (reset it between passes).
    pub fn new(inner: &'a mut dyn Painter, counts: &'a Cell<PaintCounts>) -> Self {
        Self { inner, counts }
    }
    fn bump(&self, f: impl FnOnce(&mut PaintCounts)) {
        let mut c = self.counts.get();
        c.calls += 1;
        f(&mut c);
        self.counts.set(c);
    }
}

impl Painter for CountingPainter<'_> {
    fn supports(&self, capability: crate::Capability) -> bool {
        self.inner.supports(capability)
    }
    fn unsupported(&mut self, capability: crate::Capability) {
        self.inner.unsupported(capability)
    }
    fn save(&mut self) {
        self.bump(|_| {});
        self.inner.save()
    }
    fn restore(&mut self) {
        self.bump(|_| {});
        self.inner.restore()
    }
    fn transform(&mut self, t: crate::Transform) {
        self.bump(|_| {});
        self.inner.transform(t)
    }
    fn clip(&mut self, r: Rect) {
        self.bump(|_| {});
        self.inner.clip(r)
    }
    fn fill(&mut self, r: Rect, color: Rgba) {
        self.bump(|c| c.shapes += 1);
        self.inner.fill(r, color)
    }
    fn line(&mut self, a: Point, b: Point, w: f64, color: Rgba) {
        self.bump(|c| c.shapes += 1);
        self.inner.line(a, b, w, color)
    }
    fn glyphs(&mut self, f: crate::FontId, size: f64, g: &[crate::Glyph], color: Rgba) {
        self.bump(|c| {
            c.glyph_runs += 1;
            c.glyphs += g.len() as u64;
        });
        self.inner.glyphs(f, size, g, color)
    }
    fn glyphs_with_text(
        &mut self,
        f: crate::FontId,
        size: f64,
        g: &[crate::Glyph],
        text: &crate::GlyphText,
        color: Rgba,
    ) {
        self.bump(|c| {
            c.glyph_runs += 1;
            c.glyphs += g.len() as u64;
        });
        self.inner.glyphs_with_text(f, size, g, text, color)
    }
    fn polyline(&mut self, points: &[Point], width: f64, color: Rgba) {
        self.bump(|c| c.shapes += 1);
        self.inner.polyline(points, width, color)
    }
    fn concat(&mut self, m: crate::Affine) {
        self.bump(|_| {});
        self.inner.concat(m)
    }
    fn clip_path(&mut self, path: &crate::Path) {
        self.bump(|_| {});
        self.inner.clip_path(path)
    }
    fn fill_path(&mut self, path: &crate::Path, paint: &Paint) {
        self.bump(|c| c.shapes += 1);
        self.inner.fill_path(path, paint)
    }
    fn stroke_path(&mut self, path: &crate::Path, stroke: &crate::Stroke, paint: &Paint) {
        self.bump(|c| c.shapes += 1);
        self.inner.stroke_path(path, stroke, paint)
    }
    fn draw_image(&mut self, image: &Image, src: Rect, dst: Rect, opacity: f64) {
        self.bump(|c| c.images += 1);
        self.inner.draw_image(image, src, dst, opacity)
    }
    fn save_layer(&mut self, layer: &Layer) {
        self.bump(|c| c.layers += 1);
        self.inner.save_layer(layer)
    }
    fn draw_mesh(&mut self, image: &Image, mesh: &crate::Mesh, opacity: f64) {
        self.bump(|c| c.meshes += 1);
        self.inner.draw_mesh(image, mesh, opacity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_recycling_needs_a_unique_handle() {
        let a = Image::new(4, 2, 2., 7u32);
        let b = Image::new(4, 2, 2., 7u32);
        assert_ne!(a.id(), b.id());
        assert_eq!(a.size(), (2., 1.));
        assert_eq!(a.bounds(), Rect(0., 0., 2., 1.));
        let a2 = a.clone();
        assert_eq!(a, a2);
        assert_eq!(a.handles(), 2);
        let a = a.into_backend::<u32>().expect_err("shared");
        drop(a2);
        assert!(a.clone().into_backend::<String>().is_err());
        assert_eq!(a.into_backend::<u32>().ok(), Some(7));
    }

    #[test]
    fn pixel_sizes_round_up_and_reject_bad_requests() {
        assert_eq!(pixel_size(100., 50.5, 1.25), Ok((125, 64)));
        assert!(pixel_size(0., 1., 1.).is_err());
        assert!(pixel_size(1., 1., f64::NAN).is_err());
        assert!(pixel_size(20000., 1., 1.).is_err());
    }

    /// A backend written before [Offscreen::paint]: it has `render` alone.
    /// Like one that measures first, it runs the view `passes` times.
    struct Old {
        inner: crate::recording::Offscreen,
        passes: u32,
    }

    impl Offscreen for Old {
        fn render(
            &mut self,
            view: &dyn View,
            width: f64,
            height: f64,
            scale: f64,
            recycle: Option<Image>,
        ) -> Result<Image, OffscreenError> {
            for _ in 1..self.passes {
                view.render(&mut crate::recording::Surface::default().painter());
            }
            self.inner.render(view, width, height, scale, recycle)
        }
    }

    #[test]
    fn painting_offscreen_equals_rendering_a_view_with_and_without_the_default() {
        use crate::recording::{self, picture, Op};
        const R: Rect = Rect(1., 2., 3., 4.);
        struct Fill;
        impl View for Fill {
            fn render(&self, p: &mut dyn Painter) {
                p.fill(R, [9; 4]);
            }
        }
        fn check(o: &mut dyn Offscreen, passes: u32) {
            let mut calls = 0;
            let mut paint = |o: &mut dyn Offscreen, w, recycle| {
                o.paint(w, 5., 2., recycle, &mut |p| {
                    calls += 1;
                    p.fill(R, [9; 4]);
                })
            };
            let viewed = o.render(&Fill, 10., 5., 2., None).unwrap();
            let painted = paint(o, 10., None).unwrap();
            assert_eq!(picture(&painted).unwrap().ops, [Op::Fill(R, [9; 4])]);
            assert_eq!(picture(&painted), picture(&viewed));
            assert_eq!((painted.pixel_size(), painted.scale()), ((20, 10), 2.));
            // The old handle goes back to the backend, and errors come out.
            let id = painted.id();
            let again = paint(o, 10., Some(painted)).unwrap();
            assert_ne!(again.id(), id);
            assert_eq!(picture(&again), picture(&viewed));
            let bad = paint(o, -1., None);
            assert_eq!(bad, Err(OffscreenError::BadSize(-1., 5., 2.)));
            assert_eq!(calls, 2 * passes + (passes - 1), "one draw per pass");
        }
        let mut new = recording::Offscreen::default();
        check(&mut new, 1);
        for passes in [1, 2] {
            let mut old = Old {
                inner: recording::Offscreen::default(),
                passes,
            };
            check(&mut old, passes);
            assert_eq!(old.inner, new, "the same renders and reuse");
        }
        assert_eq!((new.renders, new.surfaces_reused), (3, 1));
    }
}
