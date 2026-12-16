//! [Painter] over a Skia canvas, shared by every Skia Surface.

use crate::FontBook;
use skia_safe::{
    font::Edging as FontEdging, paint, Canvas, ClipOp, Color4f, Font, FontHinting, Paint,
    PathBuilder, TextBlobBuilder,
};
use stavro_graphics::{FontId, Glyph, Painter, Point, Rect, Rgba, Transform};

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
    let [r, g, b, a] = color;
    let mut p = Paint::new(
        Color4f::new(
            f32::from(r) / 255.,
            f32::from(g) / 255.,
            f32::from(b) / 255.,
            f32::from(a) / 255.,
        ),
        None,
    );
    p.set_anti_alias(true);
    p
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
}
