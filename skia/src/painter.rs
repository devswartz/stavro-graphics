//! [Painter] over a Skia canvas, shared by every Skia Surface.

use crate::offscreen::SkiaImage;
use crate::{FontBook, PixelRect};
use skia_safe::{
    canvas::{SaveLayerRec, SrcRectConstraint},
    dash_path_effect,
    font::Edging as FontEdging,
    gradient, image_filters, paint,
    vertices::VertexMode,
    BlendMode, Canvas, ClipOp, Color, Color4f, FilterMode, Font, FontHinting, Matrix, MipmapMode,
    Paint, PathBuilder, PathFillType, RoundOut, SamplingOptions, TextBlobBuilder, TileMode,
    Vertices,
};
use stavro_graphics::path::{Cap, FillRule, Join, Verb};
use stavro_graphics::{
    Affine, Blend, Capability, FontId, Glyph, GlyphText, Image, Layer, Mask, MeshError,
    Paint as PathPaint, Painter, Path, PlacedRun, Point, Rect, Rgba, StaleFonts, Stroke,
    TextMeasure, Transform, Work, WorkMeter,
};

/// A drawing problem detected during a pass. Surfaces collect these; the
/// host checks them before presenting a frame or saving a file.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum PaintError {
    /// A glyph run named a font the [FontBook] does not have.
    UnknownFont(FontId),
    /// Glyph 0 (.notdef) or an id beyond the face's glyph count.
    InvalidGlyph {
        /// The run's font.
        font: FontId,
        /// The first bad glyph.
        id: u16,
    },
    /// A coordinate, size, width or scale was not finite (or scale <= 0).
    NonFinite(&'static str),
    /// `restore` without a matching `save`; ignored.
    UnbalancedRestore,
    /// The pass ended with this many unmatched `save` calls; they were restored.
    UnbalancedSave(usize),
    /// A `concat` map that cannot be inverted (it would collapse the
    /// drawing); ignored.
    SingularTransform,
    /// A gradient with no stops, decreasing or out-of-range offsets, or a
    /// radius <= 0; the shape is not drawn.
    InvalidPaint(&'static str),
    /// A negative width or miter limit, or an empty, negative or zero-length
    /// dash pattern; the shape is not drawn.
    InvalidStroke(&'static str),
    /// `draw_image` or an image mask with an image this backend did not
    /// make (a recorder picture, or a GPU texture on a CPU surface); not drawn.
    ForeignImage,
    /// A `save_layer` with an opacity outside 0..=1, a non-finite or
    /// negative shadow, or an invalid mask paint. The layer is still opened
    /// (so the matching restore balances) but composites plainly.
    InvalidLayer(&'static str),
    /// A `draw_mesh` whose mesh fails [stavro_graphics::Mesh::validate];
    /// not drawn.
    InvalidMesh(MeshError),
    /// An operation this painter does not draw (see
    /// [stavro_graphics::Painter::unsupported]). It draws all of them now;
    /// one added to the trait later would show up here first.
    Unsupported(Capability),
    /// A run of a text measured with other fonts than this surface draws
    /// with; not drawn. Measure the text again.
    StaleFonts(StaleFonts),
}

impl std::fmt::Display for PaintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for PaintError {}

/// The painter a Skia Surface lends for one draw pass. Dropping it restores
/// the canvas to the state the surface handed over.
pub(crate) struct SkiaPainter<'a> {
    canvas: &'a Canvas,
    fonts: &'a FontBook,
    errors: &'a mut Vec<PaintError>,
    base: usize,
    /// One entry per open `save` / `save_layer`.
    stack: Vec<Entry>,
    /// Apply layer masks as an image filter on the layer instead of a
    /// `DstIn` pass over its pixels (see [SkiaPainter::with_filter_masks]).
    filter_masks: bool,
    /// Keep each run's source text (see [SkiaPainter::with_source_text]).
    source_text: bool,
    /// Leave out what cannot touch these pixels (see [SkiaPainter::with_cull]).
    cull: Option<Cull>,
    /// Where to count what is drawn, if anywhere.
    meter: Option<WorkMeter>,
    /// The canvas draws on a GPU: see [SkiaPainter::draw_rect].
    gpu: bool,
}

/// What the matching `restore` must undo.
enum Entry {
    Save,
    /// A layer; with a mask, an inner save sits on top of it. A shadow draws
    /// its content again elsewhere, so the layer had a wider cull; this is
    /// the one to go back to.
    Layer(Option<Mask>, Option<Cull>),
}

/// Device pixels that must come out right, in up to two areas.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cull([skia_safe::Rect; 2]);

/// Slack around an operation's bounds for antialiasing, hairlines and
/// rounding, in device pixels.
const CULL_SLACK: f32 = 2.;

impl Cull {
    pub(crate) fn to(areas: [PixelRect; 2]) -> Cull {
        Cull(
            areas.map(|r| {
                skia_safe::Rect::from_xywh(r.x as f32, r.y as f32, r.w as f32, r.h as f32)
            }),
        )
    }

    fn grown(self, by: f32) -> Cull {
        Cull(self.0.map(|r| match r.is_empty() {
            true => r,
            false => r.with_outset((by, by)),
        }))
    }

    /// True only if device rectangle `r` is certainly outside.
    fn misses(self, r: skia_safe::Rect) -> bool {
        self.0.iter().all(|c| {
            c.is_empty()
                || r.right + CULL_SLACK <= c.left
                || r.left - CULL_SLACK >= c.right
                || r.bottom + CULL_SLACK <= c.top
                || r.top - CULL_SLACK >= c.bottom
        })
    }
}

impl<'a> SkiaPainter<'a> {
    /// Saves the canvas state, then applies `device_scale` so the view draws
    /// in logical units.
    pub(crate) fn new(
        canvas: &'a Canvas,
        fonts: &'a FontBook,
        errors: &'a mut Vec<PaintError>,
        device_scale: f64,
    ) -> Self {
        let base = canvas.save();
        canvas.scale((device_scale as f32, device_scale as f32));
        Self {
            canvas,
            fonts,
            errors,
            base,
            stack: Vec::new(),
            filter_masks: false,
            source_text: false,
            cull: None,
            meter: None,
            gpu: on_gpu(canvas),
        }
    }

    /// Count each operation that is drawn or left out.
    pub(crate) fn with_meter(mut self, meter: Option<WorkMeter>) -> Self {
        self.meter = meter;
        self
    }

    fn count(&self, add: impl FnOnce(&mut Work)) {
        if let Some(m) = &self.meter {
            m.record(add);
        }
    }

    /// Count something composited over these local bounds, or over the clip.
    fn composited(&self, bounds: Option<&skia_safe::Rect>, add: impl FnOnce(&mut Work)) {
        self.count(|w| {
            add(w);
            let Some(clip) = self.canvas.device_clip_bounds() else {
                return;
            };
            let mut r = skia_safe::Rect::from(clip);
            if let Some(b) = bounds {
                let m = self.canvas.local_to_device_as_3x3();
                if !r.intersect(m.map_rect(*b).0) {
                    return;
                }
            }
            let r: skia_safe::IRect = r.round_out();
            w.composited_pixels += r.width() as u64 * r.height() as u64;
        });
    }

    /// Leave out operations that cannot touch the pixels of `cull` and draw
    /// all others whole. Inside `cull` the result is exactly what drawing
    /// everything gives; outside it is undefined.
    pub(crate) fn with_cull(mut self, cull: Cull) -> Self {
        self.cull = Some(cull);
        self
    }

    /// True if a shape with these local bounds, stroked `reach` beyond them,
    /// can be left out.
    fn culled(&self, bounds: &skia_safe::Rect, reach: f32) -> bool {
        let culled = self.cull.is_some_and(|c| {
            let r = bounds.with_outset((reach, reach));
            let m = self.canvas.local_to_device_as_3x3();
            c.misses(m.map_rect(r).0)
        });
        if culled {
            self.count(|w| w.skipped += 1);
        }
        culled
    }

    /// The device pixels of an image that a partial repaint needs, in areas
    /// that do not overlap. `None` to draw it whole: only an image whose
    /// pixels lie on device pixels, one on one, has no antialiased edge and
    /// no filtering that a clip could change.
    fn damaged_parts(
        &self,
        src_px: &skia_safe::Rect,
        dst: &skia_safe::Rect,
    ) -> Option<[skia_safe::Rect; 2]> {
        let Cull([a, b]) = self.cull?;
        let m = self.canvas.local_to_device_as_3x3();
        let in_layer = self.stack.iter().any(|e| matches!(e, Entry::Layer(..)));
        if in_layer || !m.is_scale_translate() || m.scale_x() <= 0. || m.scale_y() <= 0. {
            return None;
        }
        let d = m.map_rect(dst).0;
        let whole = |v: f32| (v - v.round()).abs() < 1. / 256.;
        let on_pixels = |r: &skia_safe::Rect| [r.left, r.top, r.right, r.bottom].map(whole);
        let same = |a: f32, b: f32| (a - b).abs() < 1. / 128.;
        if on_pixels(&d) != [true; 4]
            || on_pixels(src_px) != [true; 4]
            || !same(d.width(), src_px.width())
            || !same(d.height(), src_px.height())
        {
            return None;
        }
        let d = skia_safe::Rect::from(d.round());
        let cut = |mut r: skia_safe::Rect| match r.intersect(d) {
            true => r,
            false => skia_safe::Rect::default(),
        };
        let (mut a, b) = (cut(a), cut(b));
        if !a.is_empty() && !b.is_empty() && skia_safe::Rect::intersects(&a, b) {
            a.join(b);
            return Some([a, skia_safe::Rect::default()]);
        }
        Some([a, b])
    }

    /// Masks become part of the layer's image filter (content `DstIn` the
    /// mask, then the shadow). The PDF Surface uses this: SkPDF has no
    /// layer pixels to blend a `DstIn` pass into, while it rasterizes a
    /// filtered layer into an image with a soft mask (/SMask). Raster and
    /// GPU surfaces keep the direct pass.
    pub(crate) fn with_filter_masks(mut self) -> Self {
        self.filter_masks = true;
        self
    }

    /// Pass each run's source text and clusters to Skia. SkPDF writes it as
    /// `/ActualText` where a glyph is not simply one character (a ligature,
    /// a shaped or composed form), so search, copy and screen readers get
    /// the source. Pixels do not depend on it, so other surfaces skip it.
    pub(crate) fn with_source_text(mut self) -> Self {
        self.source_text = true;
        self
    }

    /// The image filter that keeps the layer content where `mask` covers
    /// it, in the coordinates current at `save_layer`. `None` (after
    /// recording an error) for an invalid mask paint or a foreign image.
    fn mask_filter(&mut self, mask: &Mask) -> Option<skia_safe::ImageFilter> {
        let coverage = match mask {
            Mask::Paint(p) => match sk_paint(p) {
                Ok(p) => {
                    let shader = p
                        .shader()
                        .unwrap_or_else(|| skia_safe::shaders::color(p.color()));
                    image_filters::shader(shader, None)?
                }
                Err(e) => {
                    self.errors.push(PaintError::InvalidPaint(e));
                    return None;
                }
            },
            Mask::Image { image, src, dst } => {
                let errors = self.errors.len();
                match self.image_rects(image, *src, *dst) {
                    Some((sk, src_px, dst)) => {
                        let sampling = self.sampling(&src_px, &dst);
                        image_filters::image(sk, &src_px, &dst, sampling)?
                    }
                    // A foreign image (error recorded).
                    None if self.errors.len() > errors => return None,
                    // Nothing of the mask is visible: hide the whole layer.
                    None => {
                        image_filters::shader(skia_safe::shaders::color(Color::TRANSPARENT), None)?
                    }
                }
            }
        };
        image_filters::blend(BlendMode::DstIn, None, coverage, None)
    }

    /// Undo the innermost save or layer (the caller checked there is one).
    fn pop(&mut self) {
        match self.stack.pop() {
            Some(Entry::Layer(Some(mask), cull)) => {
                self.cull = cull;
                // Back to the layer's own transform and clip, then keep
                // only the parts of the layer the mask covers.
                self.canvas.restore();
                self.apply_mask(&mask);
                self.canvas.restore();
            }
            Some(Entry::Layer(None, cull)) => {
                self.cull = cull;
                self.canvas.restore();
            }
            Some(Entry::Save) => {
                self.canvas.restore();
            }
            None => {}
        }
    }

    fn apply_mask(&mut self, mask: &Mask) {
        match mask {
            Mask::Paint(p) => match sk_paint(p) {
                Ok(mut p) => {
                    p.set_blend_mode(BlendMode::DstIn);
                    self.canvas.draw_paint(&p);
                }
                Err(e) => self.errors.push(PaintError::InvalidPaint(e)),
            },
            Mask::Image { image, src, dst } => {
                let Some((sk, src_px, dst)) = self.image_rects(image, *src, *dst) else {
                    // Nothing of the mask is visible: hide the whole layer.
                    self.canvas.draw_color(Color::TRANSPARENT, BlendMode::Clear);
                    return;
                };
                // Hard edges on both passes: they cover the same pixel
                // centres, so no partly cleared, partly masked seam is left
                // where `dst` falls between pixels (the mask's own alpha
                // gives the soft edge).
                self.canvas.save();
                self.canvas.clip_rect(dst, ClipOp::Difference, false);
                self.canvas.draw_color(Color::TRANSPARENT, BlendMode::Clear);
                self.canvas.restore();
                let mut p = Paint::default();
                p.set_anti_alias(false);
                p.set_blend_mode(BlendMode::DstIn);
                let sampling = self.sampling(&src_px, &dst);
                self.canvas.draw_image_rect_with_sampling_options(
                    sk,
                    Some((&src_px, SrcRectConstraint::Strict)),
                    dst,
                    sampling,
                    &p,
                );
            }
        }
    }

    /// The Skia image behind `image` with `src` (logical units) clamped to
    /// the image and turned into pixels, and `dst` shrunk to match. `None`
    /// when nothing is left (or an error was recorded).
    fn image_rects(
        &mut self,
        image: &Image,
        src: Rect,
        dst: Rect,
    ) -> Option<(skia_safe::Image, skia_safe::Rect, skia_safe::Rect)> {
        let Some(sk) = image.backend::<SkiaImage>() else {
            self.errors.push(PaintError::ForeignImage);
            return None;
        };
        let sk = sk.image().clone();
        if src.2 <= 0. || src.3 <= 0. || dst.2 <= 0. || dst.3 <= 0. {
            return None;
        }
        // Clamp src to the image, shrinking dst by the same proportion.
        let (w, h) = image.size();
        let x0 = src.0.max(0.);
        let y0 = src.1.max(0.);
        let x1 = (src.0 + src.2).min(w);
        let y1 = (src.1 + src.3).min(h);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let (kx, ky) = (dst.2 / src.2, dst.3 / src.3);
        let d = Rect(
            dst.0 + (x0 - src.0) * kx,
            dst.1 + (y0 - src.1) * ky,
            (x1 - x0) * kx,
            (y1 - y0) * ky,
        );
        let s = image.scale();
        let src_px = skia_safe::Rect::from_ltrb(
            (x0 * s) as f32,
            (y0 * s) as f32,
            (x1 * s) as f32,
            (y1 * s) as f32,
        );
        Some((sk, src_px, rect(d)))
    }

    /// Linear filtering; mipmaps only when the image is drawn smaller than
    /// its pixels (a thumbnail), so 1:1 draws stay exact.
    fn sampling(&self, src_px: &skia_safe::Rect, dst: &skia_safe::Rect) -> SamplingOptions {
        let m = self.canvas.local_to_device_as_3x3();
        let sx = (m.scale_x().abs() + m.skew_x().abs()) * dst.width() / src_px.width();
        let sy = (m.scale_y().abs() + m.skew_y().abs()) * dst.height() / src_px.height();
        if sx < 0.999 || sy < 0.999 {
            SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear)
        } else {
            SamplingOptions::new(FilterMode::Linear, MipmapMode::None)
        }
    }

    /// Fill a rectangle.
    ///
    /// Skia's GPU renderer batches rectangles, and one that is skewed on the
    /// device makes its whole batch compute the edges another way: a stem
    /// under a pixel wide loses its faint side column. A frame drawn in part
    /// has other batches than a whole one, so the two would differ. A skewed
    /// rectangle is therefore drawn as a path, by itself.
    fn draw_rect(&self, r: skia_safe::Rect, p: &Paint) {
        if self.gpu && self.skewed() {
            self.draw_alone(&skia_safe::Path::rect(r, None), p);
        } else {
            self.canvas.draw_rect(r, p);
        }
    }

    fn skewed(&self) -> bool {
        !self
            .canvas
            .local_to_device_as_3x3()
            .preserves_right_angles()
    }

    /// Fill `path` in device coordinates, where Skia does not see that it
    /// was a rectangle.
    fn draw_alone(&self, path: &skia_safe::Path, p: &Paint) {
        let m = self.canvas.local_to_device_as_3x3();
        let mut p = p.clone();
        if let Some(s) = p.shader() {
            p.set_shader(s.with_local_matrix(&m));
        }
        self.canvas.save();
        self.canvas.reset_matrix();
        self.canvas.draw_path(&path.with_transform(&m), &p);
        self.canvas.restore();
    }

    /// Draw a straight stroke on a GPU as the rectangle it covers: Skia's
    /// own line, even an upright one, counts as skewed (see
    /// [SkiaPainter::draw_rect]). False if Skia should stroke it.
    fn draw_segment(&self, a: skia_safe::Point, b: skia_safe::Point, stroke: &Paint) -> bool {
        let half = stroke.stroke_width() / 2.;
        let cap = stroke.stroke_cap();
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let length = dx.hypot(dy);
        if !self.gpu
            || half <= 0.
            || (length <= 0. && cap != paint::Cap::Square)
            || cap == paint::Cap::Round
            || stroke.path_effect().is_some()
        {
            return false;
        }
        let ext = if cap == paint::Cap::Square { half } else { 0. };
        let mut p = stroke.clone();
        p.set_style(paint::Style::Fill);
        if dx == 0. || dy == 0. {
            let along = if dy == 0. { (ext, half) } else { (half, ext) };
            let r = skia_safe::Rect::from_ltrb(a.x, a.y, b.x, b.y).sorted();
            self.draw_rect(r.with_outset(along), &p);
            return true;
        }
        let (cos, sin) = (dx / length, dy / length);
        let turn = Matrix::new_all(cos, -sin, a.x, sin, cos, a.y, 0., 0., 1.);
        if let Some(s) = p.shader() {
            let Some(back) = turn.invert() else {
                return false;
            };
            p.set_shader(s.with_local_matrix(&back));
        }
        self.canvas.save();
        self.canvas.concat(&turn);
        self.draw_rect(
            skia_safe::Rect::from_ltrb(-ext, -half, length + ext, half),
            &p,
        );
        self.canvas.restore();
        true
    }

    fn finite(&mut self, what: &'static str, values: &[f64]) -> bool {
        let ok = values.iter().all(|v| v.is_finite());
        if !ok {
            self.errors.push(PaintError::NonFinite(what));
        }
        ok
    }
}

impl Drop for SkiaPainter<'_> {
    fn drop(&mut self) {
        if !self.stack.is_empty() {
            self.errors
                .push(PaintError::UnbalancedSave(self.stack.len()));
            // Close the layers in order so their masks still apply.
            while !self.stack.is_empty() {
                self.pop();
            }
        }
        self.canvas.restore_to_count(self.base);
    }
}

#[cfg(any(feature = "gl", windows, target_os = "linux"))]
fn on_gpu(canvas: &Canvas) -> bool {
    canvas.recording_context().is_some()
}

/// This build has no GPU renderer.
#[cfg(not(any(feature = "gl", windows, target_os = "linux")))]
fn on_gpu(_: &Canvas) -> bool {
    false
}

fn texcoord_bounds(mesh: &stavro_graphics::Mesh) -> Option<Rect> {
    let first = mesh.texcoords.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.0, first.1, first.0, first.1);
    for p in &mesh.texcoords {
        x0 = x0.min(p.0);
        y0 = y0.min(p.1);
        x1 = x1.max(p.0);
        y1 = y1.max(p.1);
    }
    Some(Rect(x0, y0, x1 - x0, y1 - y0))
}

fn paint(color: Rgba) -> Paint {
    let mut p = Paint::new(color4f(color), None);
    p.set_anti_alias(true);
    p
}

/// Skia's GPU cache keys a path of up to this many verbs by its geometry
/// (`GrStyledShape`), and a longer one by an ID that is new for every path.
const KEYED_BY_GEOMETRY: usize = 10;

/// One Skia path per portable path: a single draw call per shape.
///
/// The path lives for one draw, so a long one is volatile: Skia would
/// otherwise cache its mask under an ID no later draw can ask for, and the
/// mask would hold GPU memory until the cache's byte limit evicted it.
fn sk_path(path: &Path) -> skia_safe::Path {
    let pt = |p: Point| (p.0 as f32, p.1 as f32);
    let mut b = PathBuilder::new();
    b.set_fill_type(match path.fill_rule {
        FillRule::NonZero => PathFillType::Winding,
        FillRule::EvenOdd => PathFillType::EvenOdd,
    });
    for v in &path.verbs {
        match *v {
            Verb::Move(p) => b.move_to(pt(p)),
            Verb::Line(p) => b.line_to(pt(p)),
            Verb::Quad(c, p) => b.quad_to(pt(c), pt(p)),
            Verb::Cubic(c1, c2, p) => b.cubic_to(pt(c1), pt(c2), pt(p)),
            Verb::Close => b.close(),
        };
    }
    let path = b.detach();
    let volatile = path.count_verbs() > KEYED_BY_GEOMETRY;
    path.with_is_volatile(volatile)
}

fn path_finite(path: &Path) -> bool {
    path.points().all(|p| p.0.is_finite() && p.1.is_finite())
}

/// Padded, interpolated unpremultiplied in sRGB (Skia's default).
fn spec<'a>(colors: &'a [Color4f], pos: &'a [f32]) -> gradient::Gradient<'a> {
    gradient::Gradient::new(
        gradient::Colors::new(colors, Some(pos), TileMode::Clamp, None),
        gradient::Interpolation::default(),
    )
}

fn color4f([r, g, b, a]: Rgba) -> Color4f {
    Color4f::new(
        f32::from(r) / 255.,
        f32::from(g) / 255.,
        f32::from(b) / 255.,
        f32::from(a) / 255.,
    )
}

/// A Skia paint for a portable paint, or the reason it is invalid.
fn sk_paint(p: &PathPaint) -> Result<Paint, &'static str> {
    let stops = match p {
        PathPaint::Solid(c) => return Ok(paint(*c)),
        PathPaint::Linear { stops, .. } | PathPaint::Radial { stops, .. } => stops,
    };
    if stops.is_empty() {
        return Err("gradient without stops");
    }
    let mut last = 0.;
    for s in stops {
        if !(s.offset.is_finite() && (0. ..=1.).contains(&s.offset) && s.offset >= last) {
            return Err("gradient stop offsets must rise within 0..=1");
        }
        last = s.offset;
    }
    let colors: Vec<Color4f> = stops.iter().map(|s| color4f(s.color)).collect();
    let pos: Vec<f32> = stops.iter().map(|s| s.offset as f32).collect();
    let shader = match p {
        PathPaint::Linear { start, end, .. } => {
            if ![start.0, start.1, end.0, end.1]
                .iter()
                .all(|v| v.is_finite())
            {
                return Err("gradient points must be finite");
            }
            gradient::shaders::linear_gradient(
                (
                    (start.0 as f32, start.1 as f32),
                    (end.0 as f32, end.1 as f32),
                ),
                &spec(&colors, &pos),
                None,
            )
        }
        PathPaint::Radial { center, radius, .. } => {
            if !(center.0.is_finite() && center.1.is_finite() && radius.is_finite())
                || *radius <= 0.
            {
                return Err("radial gradient needs a finite centre and a radius > 0");
            }
            gradient::shaders::radial_gradient(
                ((center.0 as f32, center.1 as f32), *radius as f32),
                &spec(&colors, &pos),
                None,
            )
        }
        PathPaint::Solid(_) => unreachable!("handled above"),
    };
    let mut out = paint([0, 0, 0, 255]);
    // A degenerate gradient (start == end) has no shader: Skia draws
    // nothing, so neither do we, without an error.
    out.set_shader(shader);
    Ok(out)
}

/// Stroke settings on `p`, or the reason the stroke is invalid. Odd dash
/// lists repeat once, as in SVG.
fn apply_stroke(p: &mut Paint, s: &Stroke) -> Result<(), &'static str> {
    if !(s.width.is_finite() && s.width >= 0.) {
        return Err("stroke width must be finite and >= 0");
    }
    if !(s.miter_limit.is_finite() && s.miter_limit >= 1.) {
        return Err("miter limit must be finite and >= 1");
    }
    p.set_style(paint::Style::Stroke);
    p.set_stroke_width(s.width as f32);
    p.set_stroke_miter(s.miter_limit as f32);
    p.set_stroke_join(match s.join {
        Join::Miter => paint::Join::Miter,
        Join::Round => paint::Join::Round,
        Join::Bevel => paint::Join::Bevel,
    });
    p.set_stroke_cap(match s.cap {
        Cap::Butt => paint::Cap::Butt,
        Cap::Round => paint::Cap::Round,
        Cap::Square => paint::Cap::Square,
    });
    if let Some(d) = &s.dash {
        let ok = !d.intervals.is_empty()
            && d.offset.is_finite()
            && d.intervals.iter().all(|v| v.is_finite() && *v >= 0.)
            && d.intervals.iter().sum::<f64>() > 0.;
        if !ok {
            return Err("dash intervals must be finite, >= 0 and not all zero");
        }
        let mut iv: Vec<f32> = d.intervals.iter().map(|v| *v as f32).collect();
        if iv.len() % 2 == 1 {
            iv.extend_from_within(..);
        }
        let effect = dash_path_effect::new(&iv, d.offset as f32).ok_or("dash pattern rejected")?;
        p.set_path_effect(effect);
    }
    Ok(())
}

fn rect(Rect(x, y, w, h): Rect) -> skia_safe::Rect {
    skia_safe::Rect::from_xywh(x as f32, y as f32, w as f32, h as f32)
}

impl Painter for SkiaPainter<'_> {
    fn supports(&self, _: Capability) -> bool {
        true
    }

    fn unsupported(&mut self, capability: Capability) {
        self.errors.push(PaintError::Unsupported(capability));
    }

    fn save(&mut self) {
        self.canvas.save();
        self.stack.push(Entry::Save);
    }

    fn restore(&mut self) {
        if self.stack.is_empty() {
            self.errors.push(PaintError::UnbalancedRestore);
            return;
        }
        self.pop();
    }

    fn save_layer(&mut self, layer: &Layer) {
        let cull = self.cull;
        if let Some(c) = cull {
            // The clip bounds the composited layer with its shadow.
            let clip = self.canvas.device_clip_bounds();
            if clip.is_none_or(|b| c.misses(b.into())) {
                self.count(|w| w.skipped += 1);
                return self.save();
            }
        }
        let mut p = Paint::default();
        let mut problem = None;
        if layer.opacity.is_finite() && (0. ..=1.).contains(&layer.opacity) {
            p.set_alpha_f(layer.opacity as f32);
        } else {
            problem = Some("layer opacity must be within 0..=1");
        }
        p.set_blend_mode(match layer.blend {
            Blend::Normal => BlendMode::SrcOver,
            Blend::Multiply => BlendMode::Multiply,
            Blend::Screen => BlendMode::Screen,
        });
        let mut mask = layer.mask.clone();
        let mut input = None;
        if self.filter_masks {
            if let Some(m) = mask.take() {
                input = self.mask_filter(&m);
                if input.is_none() {
                    problem.get_or_insert("invalid mask");
                }
            }
        }
        if let Some(s) = &layer.shadow {
            if [s.offset.0, s.offset.1, s.blur]
                .iter()
                .all(|v| v.is_finite())
                && s.blur >= 0.
            {
                let sigma = s.blur as f32;
                let m = self.canvas.local_to_device_as_3x3();
                let stretch = m.scale_x().abs() + m.skew_x().abs() + m.scale_y().abs();
                let stretch = stretch + m.skew_y().abs();
                let throw = (s.offset.0.abs().max(s.offset.1.abs()) + 3. * s.blur) as f32;
                self.cull = cull.map(|c| c.grown(throw * stretch + CULL_SLACK));
                p.set_image_filter(image_filters::drop_shadow(
                    (s.offset.0 as f32, s.offset.1 as f32),
                    (sigma, sigma),
                    color4f(s.color),
                    None,
                    input.take(),
                    None,
                ));
            } else {
                problem = Some("shadow offset and blur must be finite, blur >= 0");
            }
        }
        if let Some(f) = input {
            p.set_image_filter(f);
        }
        let bounds = layer
            .bounds
            .filter(|b| [b.0, b.1, b.2, b.3].iter().all(|v| v.is_finite()))
            .map(rect);
        self.composited(bounds.as_ref(), |w| w.layers += 1);
        let mut rec = SaveLayerRec::default();
        if let Some(b) = &bounds {
            rec = rec.bounds(b);
        }
        if problem.is_some() {
            self.canvas.save_layer(&rec);
        } else {
            self.canvas.save_layer(&rec.paint(&p));
        }
        if let Some(e) = problem {
            self.errors.push(PaintError::InvalidLayer(e));
        }
        if mask.is_some() {
            self.canvas.save();
        }
        self.stack.push(Entry::Layer(mask, cull));
    }

    fn draw_image(&mut self, image: &Image, src: Rect, dst: Rect, opacity: f64) {
        if !self.finite(
            "image",
            &[
                src.0, src.1, src.2, src.3, dst.0, dst.1, dst.2, dst.3, opacity,
            ],
        ) {
            return;
        }
        let Some((sk, src_px, dst)) = self.image_rects(image, src, dst) else {
            return;
        };
        if self.culled(&dst, 0.) {
            return;
        }
        let mut p = Paint::default();
        p.set_anti_alias(true);
        p.set_alpha_f(opacity.clamp(0., 1.) as f32);
        let sampling = self.sampling(&src_px, &dst);
        let draw = || {
            self.canvas.draw_image_rect_with_sampling_options(
                &sk,
                Some((&src_px, SrcRectConstraint::Strict)),
                dst,
                sampling,
                &p,
            );
        };
        let Some(parts) = self.damaged_parts(&src_px, &dst) else {
            self.composited(Some(&dst), |w| w.images += 1);
            if self.gpu && self.skewed() {
                // As with rectangles (see [SkiaPainter::draw_rect]): a layer
                // keeps it out of the batches of other images.
                self.composited(Some(&dst), |_| ());
                self.canvas
                    .save_layer(&SaveLayerRec::default().bounds(&dst));
                draw();
                self.canvas.restore();
                return;
            }
            return draw();
        };
        self.count(|w| w.images += 1);
        let matrix = self.canvas.local_to_device();
        for part in parts.iter().filter(|r| !r.is_empty()) {
            self.canvas.save();
            self.canvas.reset_matrix();
            self.canvas.clip_rect(part, ClipOp::Intersect, false);
            self.canvas.set_matrix(&matrix);
            self.composited(Some(&dst), |_| ());
            draw();
            self.canvas.restore();
        }
    }

    fn draw_mesh(&mut self, image: &Image, mesh: &stavro_graphics::Mesh, opacity: f64) {
        if !self.finite("mesh opacity", &[opacity]) {
            return;
        }
        if let Err(e) = mesh.validate() {
            self.errors.push(PaintError::InvalidMesh(e));
            return;
        }
        let Some(sk) = image.backend::<SkiaImage>() else {
            self.errors.push(PaintError::ForeignImage);
            return;
        };
        if mesh.is_empty() || mesh.bounds().is_some_and(|b| self.culled(&rect(b), 0.)) {
            return;
        }
        let pt = |p: &Point| skia_safe::Point::new(p.0 as f32, p.1 as f32);
        let positions: Vec<_> = mesh.positions.iter().map(pt).collect();
        let texs: Vec<_> = mesh.texcoords.iter().map(pt).collect();
        let colors: Vec<Color> = match &mesh.colors {
            Some(c) => c
                .iter()
                .map(|&[r, g, b, a]| Color::from_argb(a, r, g, b))
                .collect(),
            None => vec![Color::WHITE; positions.len()],
        };
        let vertices = Vertices::new_copy(
            VertexMode::Triangles,
            &positions,
            &texs,
            &colors,
            Some(&mesh.indices),
        );
        // Texture coordinates are logical units; the shader's pixels are
        // `scale` per unit.
        let k = (1. / image.scale()) as f32;
        let local = Matrix::scale((k, k));
        // Mipmaps when the mesh shows the texture smaller than its pixels.
        let (Some(pb), Some(tb)) = (mesh.bounds(), texcoord_bounds(mesh)) else {
            return;
        };
        let src_px = skia_safe::Rect::from_xywh(
            0.,
            0.,
            (tb.2 * image.scale()).max(1e-6) as f32,
            (tb.3 * image.scale()).max(1e-6) as f32,
        );
        let sampling = self.sampling(&src_px, &rect(pb));
        let Some(shader) =
            sk.image()
                .to_shader((TileMode::Clamp, TileMode::Clamp), sampling, &local)
        else {
            self.errors.push(PaintError::ForeignImage);
            return;
        };
        let mut p = Paint::default();
        p.set_anti_alias(true);
        p.set_shader(shader);
        p.set_alpha_f(opacity.clamp(0., 1.) as f32);
        self.composited(Some(&rect(pb)), |w| w.images += 1);
        self.canvas
            .draw_vertices(&vertices, BlendMode::Modulate, &p);
    }

    fn transform(&mut self, t: Transform) {
        if !self.finite("transform", &[t.offset.0, t.offset.1, t.scale]) || t.scale <= 0. {
            if t.scale <= 0. {
                self.errors.push(PaintError::NonFinite("transform scale"));
            }
            return;
        }
        self.canvas
            .translate((t.offset.0 as f32, t.offset.1 as f32));
        self.canvas.scale((t.scale as f32, t.scale as f32));
    }

    fn clip(&mut self, r: Rect) {
        if self.finite("clip", &[r.0, r.1, r.2, r.3]) {
            self.canvas.clip_rect(rect(r), ClipOp::Intersect, true);
        }
    }

    fn fill(&mut self, r: Rect, color: Rgba) {
        if self.finite("fill", &[r.0, r.1, r.2, r.3]) && !self.culled(&rect(r), 0.) {
            self.count(|w| w.shapes += 1);
            self.draw_rect(rect(r), &paint(color));
        }
    }

    fn line(&mut self, Point(x0, y0): Point, Point(x1, y1): Point, width: f64, color: Rgba) {
        if self.finite("line", &[x0, y0, x1, y1, width]) {
            let (from, to) = ((x0 as f32, y0 as f32), (x1 as f32, y1 as f32));
            let bounds = skia_safe::Rect::from_ltrb(
                from.0.min(to.0),
                from.1.min(to.1),
                from.0.max(to.0),
                from.1.max(to.1),
            );
            if self.culled(&bounds, width.abs() as f32) {
                return;
            }
            let mut p = paint(color);
            p.set_style(paint::Style::Stroke);
            p.set_stroke_width(width as f32);
            p.set_stroke_cap(paint::Cap::Butt);
            self.count(|w| w.shapes += 1);
            if !self.draw_segment(from.into(), to.into(), &p) {
                self.canvas.draw_line(from, to, &p);
            }
        }
    }

    fn glyphs(&mut self, font: FontId, size: f64, glyphs: &[Glyph], color: Rgba) {
        self.glyphs_with_text(font, size, glyphs, &GlyphText::default(), color);
    }

    fn glyphs_with_text(
        &mut self,
        font: FontId,
        size: f64,
        glyphs: &[Glyph],
        text: &GlyphText,
        color: Rgba,
    ) {
        if glyphs.is_empty() || !self.finite("glyph size", &[size]) {
            return;
        }
        let Some(face) = self.fonts.face(font) else {
            self.errors.push(PaintError::UnknownFont(font));
            return;
        };
        let count = face.typeface.count_glyphs();
        if let Some(g) = glyphs
            .iter()
            .find(|g| g.id == 0 || usize::from(g.id) >= count)
        {
            self.errors
                .push(PaintError::InvalidGlyph { font, id: g.id });
            return;
        }
        if glyphs
            .iter()
            .any(|g| !(g.baseline.0.is_finite() && g.baseline.1.is_finite()))
        {
            self.errors.push(PaintError::NonFinite("glyph position"));
            return;
        }
        // Unhinted, subpixel-positioned outlines: the shaped positions are
        // reproduced exactly at any scale and in PDF.
        let mut f = Font::from_typeface(face.typeface.clone(), size as f32);
        f.set_edging(FontEdging::AntiAlias);
        f.set_subpixel(true);
        f.set_hinting(FontHinting::None);
        f.set_linear_metrics(true);
        let mut builder = TextBlobBuilder::new();
        let source = text.text().as_bytes();
        let (ids, positions) =
            if self.source_text && !source.is_empty() && text.starts().len() == glyphs.len() {
                let (ids, positions, utf8, clusters) =
                    builder.alloc_run_text_pos(&f, glyphs.len(), source.len(), None);
                utf8.copy_from_slice(source);
                clusters.copy_from_slice(text.starts());
                (ids, positions)
            } else {
                builder.alloc_run_pos(&f, glyphs.len(), None)
            };
        for (i, g) in glyphs.iter().enumerate() {
            ids[i] = g.id;
            positions[i] = skia_safe::Point::new(g.baseline.0 as f32, g.baseline.1 as f32);
        }
        if let Some(blob) = builder.make() {
            if !self.culled(blob.bounds(), 0.) {
                self.count(|w| {
                    w.glyph_runs += 1;
                    w.glyphs += glyphs.len() as u64;
                });
                self.canvas.draw_text_blob(&blob, (0., 0.), &paint(color));
            }
        }
    }

    fn glyph_run(&mut self, run: &PlacedRun, color: Rgba) {
        match self.fonts.check_fonts(run.fonts) {
            Ok(()) => self.glyphs_with_text(run.font, run.size, &run.glyphs, &run.source, color),
            Err(e) => self.errors.push(PaintError::StaleFonts(e)),
        }
    }

    fn polyline(&mut self, points: &[Point], width: f64, color: Rgba) {
        let Some(first) = points.first() else { return };
        let coords: Vec<f64> = points.iter().flat_map(|p| [p.0, p.1]).collect();
        if !self.finite("polyline", &coords) || !self.finite("polyline width", &[width]) {
            return;
        }
        let mut b = PathBuilder::new();
        b.move_to((first.0 as f32, first.1 as f32));
        if points.len() == 1 {
            // A zero-length segment with round caps is a dot.
            b.line_to((first.0 as f32, first.1 as f32));
        }
        for p in &points[1..] {
            b.line_to((p.0 as f32, p.1 as f32));
        }
        let mut p = paint(color);
        p.set_style(paint::Style::Stroke);
        p.set_stroke_width(width as f32);
        p.set_stroke_cap(paint::Cap::Round);
        p.set_stroke_join(paint::Join::Round);
        let path = b.detach();
        if !self.culled(path.bounds(), width.abs() as f32) {
            self.count(|w| w.shapes += 1);
            self.canvas.draw_path(&path, &p);
        }
    }

    fn concat(&mut self, m: Affine) {
        if !m.is_finite() {
            self.errors.push(PaintError::NonFinite("concat"));
            return;
        }
        if m.invert().is_none() {
            self.errors.push(PaintError::SingularTransform);
            return;
        }
        let f = |v: f64| v as f32;
        self.canvas.concat(&Matrix::new_all(
            f(m.a),
            f(m.c),
            f(m.e),
            f(m.b),
            f(m.d),
            f(m.f),
            0.,
            0.,
            1.,
        ));
    }

    fn clip_path(&mut self, path: &Path) {
        if !path_finite(path) {
            self.errors.push(PaintError::NonFinite("clip path"));
            return;
        }
        self.canvas
            .clip_path(&sk_path(path), ClipOp::Intersect, true);
    }

    fn fill_path(&mut self, path: &Path, p: &PathPaint) {
        if !path_finite(path) {
            self.errors.push(PaintError::NonFinite("fill path"));
            return;
        }
        match sk_paint(p) {
            Ok(paint) => {
                let path = sk_path(path);
                if !self.culled(path.bounds(), 0.) {
                    self.count(|w| w.shapes += 1);
                    match path.is_rect() {
                        Some(_) if self.gpu && self.skewed() => self.draw_alone(&path, &paint),
                        _ => _ = self.canvas.draw_path(&path, &paint),
                    }
                }
            }
            Err(e) => self.errors.push(PaintError::InvalidPaint(e)),
        }
    }

    fn stroke_path(&mut self, path: &Path, stroke: &Stroke, p: &PathPaint) {
        if !path_finite(path) {
            self.errors.push(PaintError::NonFinite("stroke path"));
            return;
        }
        let mut paint = match sk_paint(p) {
            Ok(paint) => paint,
            Err(e) => return self.errors.push(PaintError::InvalidPaint(e)),
        };
        if let Err(e) = apply_stroke(&mut paint, stroke) {
            return self.errors.push(PaintError::InvalidStroke(e));
        }
        let path = sk_path(path);
        // A miter reaches the limit times half the width; a square cap less
        // than the width.
        let reach = stroke.width * (stroke.miter_limit / 2.).max(1.);
        if !self.culled(path.bounds(), reach as f32) {
            self.count(|w| w.shapes += 1);
            let line = path.is_line();
            if !line.is_some_and(|(a, b)| self.draw_segment(a, b, &paint)) {
                self.canvas.draw_path(&path, &paint);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Skia finds a short path's mask again by its geometry, but a long
    /// one's only by an ID that every draw makes anew: such a mask must not
    /// be cached.
    #[test]
    fn only_paths_skia_can_find_again_are_cached() {
        let lines = |n: usize| {
            let mut p = Path::default();
            p.verbs.push(Verb::Move(Point(0., 0.)));
            for i in 1..n {
                p.verbs.push(Verb::Line(Point(i as f64, (i * i) as f64)));
            }
            sk_path(&p)
        };
        assert!(!lines(KEYED_BY_GEOMETRY).is_volatile());
        assert!(lines(KEYED_BY_GEOMETRY + 1).is_volatile());
        assert_ne!(lines(12).generation_id(), lines(12).generation_id());
    }
}
