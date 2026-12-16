//! [Painter] over a Skia canvas, shared by every Skia Surface.

use crate::FontBook;
use skia_safe::{
    dash_path_effect, font::Edging as FontEdging, gradient, paint, Canvas, ClipOp, Color4f, Font,
    FontHinting, Matrix, Paint, PathBuilder, PathFillType, TextBlobBuilder, TileMode,
};
use stavro_graphics::path::{Cap, FillRule, Join, Verb};
use stavro_graphics::{
    Affine, FontId, Glyph, Paint as PathPaint, Painter, Path, Point, Rect, Rgba, Stroke, Transform,
};

/// A drawing problem detected during a pass. Surfaces collect these; the
/// host checks them before presenting a frame or saving a file.
#[derive(Debug, Clone, PartialEq)]
pub enum PaintError {
    /// A glyph run named a font the [FontBook] does not have.
    UnknownFont(FontId),
    /// Glyph 0 (.notdef) or an id beyond the face's glyph count.
    InvalidGlyph { font: FontId, id: u16 },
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
}

impl std::fmt::Display for PaintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for PaintError {}

/// The painter a Skia Surface lends for one draw pass. Dropping it restores
/// the canvas to the state the surface handed over.
pub struct SkiaPainter<'a> {
    canvas: &'a Canvas,
    fonts: &'a FontBook,
    errors: &'a mut Vec<PaintError>,
    base: usize,
    depth: usize,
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
            depth: 0,
        }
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
        if self.depth > 0 {
            self.errors.push(PaintError::UnbalancedSave(self.depth));
        }
        self.canvas.restore_to_count(self.base);
    }
}

fn paint(color: Rgba) -> Paint {
    let mut p = Paint::new(color4f(color), None);
    p.set_anti_alias(true);
    p
}

/// One Skia path per portable path: a single draw call per shape.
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
    b.detach()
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
    fn save(&mut self) {
        self.canvas.save();
        self.depth += 1;
    }

    fn restore(&mut self) {
        if self.depth == 0 {
            self.errors.push(PaintError::UnbalancedRestore);
            return;
        }
        self.canvas.restore();
        self.depth -= 1;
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
        if self.finite("fill", &[r.0, r.1, r.2, r.3]) {
            self.canvas.draw_rect(rect(r), &paint(color));
        }
    }

    fn line(&mut self, Point(x0, y0): Point, Point(x1, y1): Point, width: f64, color: Rgba) {
        if self.finite("line", &[x0, y0, x1, y1, width]) {
            let mut p = paint(color);
            p.set_style(paint::Style::Stroke);
            p.set_stroke_width(width as f32);
            p.set_stroke_cap(paint::Cap::Butt);
            self.canvas
                .draw_line((x0 as f32, y0 as f32), (x1 as f32, y1 as f32), &p);
        }
    }

    fn glyphs(&mut self, font: FontId, size: f64, glyphs: &[Glyph], color: Rgba) {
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
        let (ids, positions) = builder.alloc_run_pos(&f, glyphs.len(), None);
        for (i, g) in glyphs.iter().enumerate() {
            ids[i] = g.id;
            positions[i] = skia_safe::Point::new(g.baseline.0 as f32, g.baseline.1 as f32);
        }
        if let Some(blob) = builder.make() {
            self.canvas.draw_text_blob(&blob, (0., 0.), &paint(color));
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
        self.canvas.draw_path(&b.detach(), &p);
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
                self.canvas.draw_path(&sk_path(path), &paint);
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
        self.canvas.draw_path(&sk_path(path), &paint);
    }
}
