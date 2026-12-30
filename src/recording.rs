//! The test backend: a recording [Surface], a recording [Offscreen] whose
//! images are [Picture]s, and a fixed-advance [MonospaceMeasure].
//! Both use synthetic data and exist for headless tests of views. Real
//! glyph IDs and real rendering come from a renderer backend.

use crate::image::{pixel_size, Image, Layer, OffscreenError};
#[cfg(test)]
use crate::Caret;
use crate::{validate_spans, Cluster, Direction, Paragraph, ParagraphLine, TextSpan};
use crate::{
    Affine, Capability, FontId, Glyph, GlyphText, LaidOutLine, Mesh, Paint, Painter, Path, Point,
    Rect, Rgba, ShapedGlyph, ShapedRun, Stroke, TextError, TextLayout, TextMeasure, TextStyle,
    Transform,
};

/// One recorded painter call.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// [Painter::save].
    Save,
    /// [Painter::restore].
    Restore,
    /// [Painter::transform].
    Map(Transform),
    /// [Painter::clip].
    Clip(Rect),
    /// `fill(rect, color)`.
    Fill(Rect, Rgba),
    /// `line(from, to, width, color)`.
    Line(Point, Point, f64, Rgba),
    /// `glyphs(font, size, glyphs, color)`; the text of `glyphs_with_text` is
    /// not recorded.
    Text(FontId, f64, Vec<Glyph>, Rgba),
    /// `polyline(points, width, color)`.
    Polyline(Vec<Point>, f64, Rgba),
    /// [Painter::concat].
    Concat(Affine),
    /// [Painter::clip_path].
    ClipPath(Path),
    /// `fill_path(path, paint)`.
    FillPath(Path, Paint),
    /// `stroke_path(path, stroke, paint)`.
    StrokePath(Path, Stroke, Paint),
    /// `draw_image(image, src, dst, opacity)`.
    Image(Image, Rect, Rect, f64),
    /// `save_layer`; the matching `Restore` ends it.
    SaveLayer(Layer),
    /// `draw_mesh(image, mesh, opacity)`, recorded exactly.
    Mesh(Image, Mesh, f64),
}

/// One clip in effect: the region and the map from its coordinates to the
/// target at the time it was set.
#[derive(Debug, Clone, PartialEq)]
pub enum Clip {
    /// A rectangle clip with the map in effect when it was set.
    Rect(Affine, Rect),
    /// A path clip with the map in effect when it was set.
    Path(Affine, Path),
}

/// The painter state after an op: the map from the current coordinates to
/// the target, and every clip in effect, outermost first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    /// Map from the current coordinates to the target.
    pub matrix: Affine,
    /// Clips in effect, outermost first.
    pub clips: Vec<Clip>,
}

/// The index ranges of the top-level `save` ... `restore` blocks, in order
/// (ops outside any block are not covered). A view that draws its parts as
/// separate blocks can be checked part by part.
pub fn top_level_blocks(ops: &[Op]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0usize, 0);
    for (i, op) in ops.iter().enumerate() {
        match op {
            Op::Save | Op::SaveLayer(_) => {
                if depth == 0 {
                    start = i;
                }
                depth += 1;
            }
            Op::Restore if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    out.push(start..i + 1);
                }
            }
            _ => {}
        }
    }
    out
}

/// Replay `ops` and return the state after each one (same length). A
/// `restore` without a matching `save` leaves the state unchanged, as the
/// renderers do. Composition is exact `f64` arithmetic, so a test can
/// compare states bit for bit.
pub fn states(ops: &[Op]) -> Vec<State> {
    let mut stack: Vec<State> = Vec::new();
    let mut cur = State::default();
    ops.iter()
        .map(|op| {
            match op {
                Op::Save | Op::SaveLayer(_) => stack.push(cur.clone()),
                Op::Restore => {
                    if let Some(s) = stack.pop() {
                        cur = s;
                    }
                }
                Op::Map(t) => cur.matrix = Affine::from(*t).then(cur.matrix),
                Op::Concat(m) => cur.matrix = m.then(cur.matrix),
                Op::Clip(r) => cur.clips.push(Clip::Rect(cur.matrix, *r)),
                Op::ClipPath(p) => cur.clips.push(Clip::Path(cur.matrix, p.clone())),
                _ => {}
            }
            cur.clone()
        })
        .collect()
}

/// A drawing destination that records operations.
#[derive(Default, Debug)]
pub struct Surface {
    /// The calls of the latest painter borrow, in order.
    pub ops: Vec<Op>,
}

impl Surface {
    /// Each borrow starts a new recording on this surface.
    pub fn painter(&mut self) -> impl Painter + '_ {
        self.ops.clear();
        RecordingPainter(&mut self.ops)
    }
}

struct RecordingPainter<'a>(&'a mut Vec<Op>);

impl Painter for RecordingPainter<'_> {
    fn supports(&self, _: Capability) -> bool {
        true
    }
    fn unsupported(&mut self, capability: Capability) {
        panic!("the recorder must record {capability:?}");
    }
    fn save(&mut self) {
        self.0.push(Op::Save)
    }
    fn restore(&mut self) {
        self.0.push(Op::Restore)
    }
    fn transform(&mut self, t: Transform) {
        self.0.push(Op::Map(t))
    }
    fn clip(&mut self, r: Rect) {
        self.0.push(Op::Clip(r))
    }
    fn fill(&mut self, r: Rect, color: Rgba) {
        self.0.push(Op::Fill(r, color))
    }
    fn line(&mut self, a: Point, b: Point, w: f64, color: Rgba) {
        self.0.push(Op::Line(a, b, w, color))
    }
    fn glyphs(&mut self, f: FontId, size: f64, g: &[Glyph], color: Rgba) {
        self.0.push(Op::Text(f, size, g.to_vec(), color))
    }
    fn polyline(&mut self, points: &[Point], width: f64, color: Rgba) {
        self.0.push(Op::Polyline(points.to_vec(), width, color))
    }
    fn concat(&mut self, m: Affine) {
        self.0.push(Op::Concat(m))
    }
    fn clip_path(&mut self, path: &Path) {
        self.0.push(Op::ClipPath(path.clone()))
    }
    fn fill_path(&mut self, path: &Path, paint: &Paint) {
        self.0.push(Op::FillPath(path.clone(), paint.clone()))
    }
    fn stroke_path(&mut self, path: &Path, stroke: &Stroke, paint: &Paint) {
        self.0
            .push(Op::StrokePath(path.clone(), stroke.clone(), paint.clone()))
    }
    fn draw_image(&mut self, image: &Image, src: Rect, dst: Rect, opacity: f64) {
        self.0.push(Op::Image(image.clone(), src, dst, opacity))
    }
    fn save_layer(&mut self, layer: &Layer) {
        self.0.push(Op::SaveLayer(layer.clone()))
    }
    fn draw_mesh(&mut self, image: &Image, mesh: &Mesh, opacity: f64) {
        self.0.push(Op::Mesh(image.clone(), mesh.clone(), opacity))
    }
}

/// The content of a recorded offscreen image: the ops drawn into it, in the
/// image's logical units.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// The painter calls, in order.
    pub ops: Vec<Op>,
}

/// The ops behind an image made by [Offscreen], if it is one.
pub fn picture(image: &Image) -> Option<&Picture> {
    image.backend::<Picture>()
}

/// The recording backend's [crate::Offscreen]: each render records
/// the ops into a [Picture] image. Counters show how often something was
/// rendered and whether surfaces were recycled.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Offscreen {
    /// Successful renders.
    pub renders: u64,
    /// Renders that needed a new surface.
    pub surfaces_created: u64,
    /// Renders that reused the recycled image's surface.
    pub surfaces_reused: u64,
}

impl crate::Offscreen for Offscreen {
    fn render(
        &mut self,
        view: &dyn crate::View,
        width: f64,
        height: f64,
        scale: f64,
        recycle: Option<Image>,
    ) -> Result<Image, OffscreenError> {
        self.paint(width, height, scale, recycle, &mut |p| view.render(p))
    }

    fn paint(
        &mut self,
        width: f64,
        height: f64,
        scale: f64,
        recycle: Option<Image>,
        draw: &mut dyn FnMut(&mut dyn Painter),
    ) -> Result<Image, OffscreenError> {
        let (w, h) = pixel_size(width, height, scale)?;
        let reused = recycle
            .filter(|i| i.pixel_size() == (w, h))
            .map(|i| i.into_backend::<Picture>());
        let mut ops = match reused {
            Some(Ok(p)) => {
                self.surfaces_reused += 1;
                p.ops
            }
            _ => {
                self.surfaces_created += 1;
                Vec::new()
            }
        };
        ops.clear();
        draw(&mut RecordingPainter(&mut ops));
        self.renders += 1;
        Ok(Image::new(w, h, scale, Picture { ops }))
    }
}

/// `ops` with every recorded offscreen image replaced by the ops it holds,
/// placed as the image draw places them: `src` mapped onto `dst`, clipped to
/// `dst` and to the picture's extent, in a layer when `opacity` < 1.
/// Images from other backends, and every mesh draw (a deformation has no
/// exact op equivalent), stay as they are. A test compares a cached
/// pass with a direct one through [states] of the flattened ops.
pub fn flatten(ops: &[Op]) -> Vec<Op> {
    let mut out = Vec::with_capacity(ops.len());
    for op in ops {
        match op {
            Op::Image(image, src, dst, opacity) if picture(image).is_some() => {
                let pic = picture(image).expect("checked");
                if *opacity < 1. {
                    out.push(Op::SaveLayer(Layer::opacity(*opacity)));
                } else {
                    out.push(Op::Save);
                }
                out.push(Op::Clip(*dst));
                let (sx, sy) = (dst.2 / src.2, dst.3 / src.3);
                out.push(Op::Concat(
                    Affine::translate(-src.0, -src.1)
                        .then(Affine::scale(sx, sy))
                        .then(Affine::translate(dst.0, dst.1)),
                ));
                out.push(Op::Clip(image.bounds()));
                out.extend(flatten(&pic.ops));
                out.push(Op::Restore);
            }
            other => out.push(other.clone()),
        }
    }
    out
}

/// A synthetic measure for recorder tests: every character advances by
/// `advance` units and maps to glyph `1000 + code point` in the first font.
/// It never wraps; the real line breaker lives in the backend.
pub struct MonospaceMeasure {
    /// Width of every character in logical units, at any font size.
    pub advance: f64,
    /// Characters reported as missing.
    pub missing: Vec<char>,
}

impl MonospaceMeasure {
    /// A measure with this advance and no missing characters.
    pub fn new(advance: f64) -> Self {
        Self {
            advance,
            missing: Vec::new(),
        }
    }

    /// The synthetic glyph ID for a character.
    pub fn glyph_id(c: char) -> u16 {
        (1000 + c as u32) as u16
    }
}

impl TextMeasure for MonospaceMeasure {
    fn layout(
        &self,
        text: &str,
        style: TextStyle<'_>,
        _max_width: f64,
    ) -> Result<TextLayout, TextError> {
        let font = *style.fonts.first().ok_or(TextError::InvalidStyle)?;
        let mut glyphs = Vec::new();
        for (i, (byte, ch)) in text.char_indices().enumerate() {
            if self.missing.contains(&ch) {
                return Err(TextError::MissingGlyph { ch, byte });
            }
            glyphs.push(ShapedGlyph {
                id: Self::glyph_id(ch),
                x: self.advance * i as f64,
                y: 0.,
                cluster: byte,
            });
        }
        let width = self.advance * glyphs.len() as f64;
        let clusters: Vec<usize> = glyphs.iter().map(|g| g.cluster).collect();
        let source = GlyphText::of(text, &glyphs, &clusters);
        let (ascent, descent) = (style.size * 0.8, style.size * 0.2);
        Ok(TextLayout {
            width,
            height: ascent + descent,
            lines: vec![LaidOutLine {
                range: 0..text.len(),
                baseline: ascent,
                ascent,
                descent,
                width,
                runs: vec![ShapedRun {
                    font,
                    size: style.size,
                    glyphs,
                    source,
                }],
            }],
        })
    }

    /// Every `char` is one cluster of `advance` units in its span's first
    /// face; lines break only at `\n` (no wrapping, no bidi). A
    /// right-to-left base is not supported: [TextError::InvalidStyle].
    fn paragraph(
        &self,
        text: &str,
        spans: &[TextSpan<'_>],
        base: Direction,
        max_width: f64,
    ) -> Result<Paragraph, TextError> {
        validate_spans(text, spans, max_width)?;
        if base != Direction::Ltr {
            return Err(TextError::InvalidStyle);
        }
        let size = spans
            .iter()
            .map(|s| s.style.size)
            .fold(0., f64::max)
            .max(1.);
        let (ascent, descent) = (size * 0.8, size * 0.2);
        let mut lines = vec![ParagraphLine::default()];
        let mut clusters = Vec::new();
        let mut x = 0.;
        for (byte, ch) in text.char_indices() {
            if self.missing.contains(&ch) {
                return Err(TextError::MissingGlyph { ch, byte });
            }
            let li = lines.len() - 1;
            let span = spans
                .iter()
                .find(|s| s.range.contains(&byte))
                .ok_or(TextError::InvalidStyle)?;
            let w = if ch == '\n' { 0. } else { self.advance };
            clusters.push(Cluster {
                range: byte..byte + ch.len_utf8(),
                line: li,
                x0: x,
                x1: x + w,
                rtl: false,
            });
            if ch == '\n' {
                lines[li].width = x;
                lines.push(ParagraphLine::default());
                x = 0.;
                continue;
            }
            let font = span.style.fonts[0];
            let glyph = ShapedGlyph {
                id: Self::glyph_id(ch),
                x,
                y: 0.,
                cluster: byte,
            };
            let runs = &mut lines[li].runs;
            match runs.last_mut() {
                Some(r) if r.font == font && r.size == span.style.size => {
                    r.glyphs.push(glyph);
                    r.source.push(ch.encode_utf8(&mut [0; 4]));
                }
                _ => runs.push(ShapedRun {
                    font,
                    size: span.style.size,
                    glyphs: vec![glyph],
                    source: {
                        let mut t = GlyphText::default();
                        t.push(ch.encode_utf8(&mut [0; 4]));
                        t
                    },
                }),
            }
            x += w;
        }
        let last = lines.len() - 1;
        lines[last].width = x;
        for (i, l) in lines.iter_mut().enumerate() {
            l.top = i as f64 * (ascent + descent);
            l.bottom = l.top + ascent + descent;
            l.baseline = l.top + ascent;
        }
        let colors = spans.iter().map(|s| (s.range.clone(), s.color)).collect();
        Ok(Paragraph::new(text, base, lines, clusters, colors))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monospace_paragraphs_break_at_newlines_and_refuse_rtl() {
        let m = MonospaceMeasure::new(10.);
        let span = |r: std::ops::Range<usize>, size| TextSpan {
            range: r,
            style: TextStyle {
                fonts: &[FontId(1)],
                size,
            },
            color: [1, 2, 3, 255],
        };
        let p = m
            .paragraph(
                "ab\ncd",
                &[span(0..2, 10.), span(2..5, 20.)],
                Direction::Ltr,
                100.,
            )
            .unwrap();
        assert_eq!(p.lines.len(), 2);
        assert_eq!(p.lines[1].range, 3..5);
        assert_eq!(p.caret_rect(Caret::upstream(5)).unwrap().x, 20.);
        assert_eq!(p.color_at(4), [1, 2, 3, 255]);
        let mut s = Surface::default();
        p.draw(&mut s.painter(), Point(0., 0.));
        assert_eq!(s.ops.len(), 2, "one call per face and size");
        assert_eq!(
            m.paragraph("a", &[span(0..1, 10.)], Direction::Rtl, 100.),
            Err(TextError::InvalidStyle)
        );
    }

    #[test]
    fn top_level_blocks_splits_a_pass_into_its_parts() {
        let mut s = Surface::default();
        {
            let mut p = s.painter();
            p.fill(Rect(0., 0., 1., 1.), [0; 4]);
            p.save();
            p.save();
            p.restore();
            p.restore();
            p.save();
            p.fill(Rect(0., 0., 1., 1.), [0; 4]);
            p.restore();
        }
        assert_eq!(top_level_blocks(&s.ops), vec![1..5, 5..8]);
        // An unbalanced restore at the top level is ignored.
        assert_eq!(
            top_level_blocks(&[Op::Restore, Op::Save, Op::Restore]),
            vec![1..3]
        );
    }

    /// Nested save / translate / rotate / scale / clip blocks restore the
    /// matrix and clip list bit for bit, at every depth.
    #[test]
    fn nested_transforms_and_clips_restore_exactly() {
        let mut s = Surface::default();
        {
            let mut p = s.painter();
            p.transform(Transform {
                offset: Point(24., 24.),
                scale: 1.25,
            });
            p.fill(Rect(0., 0., 1., 1.), [0; 4]);
            p.save();
            p.concat(Affine::translate(30.5, 12.25));
            p.concat(Affine::rotate(0.7));
            p.clip(Rect(-10., -10., 50., 40.));
            p.fill(Rect(0., 0., 1., 1.), [0; 4]);
            p.save();
            p.concat(Affine::scale(1.7, 0.6));
            p.concat(Affine::rotate(-1.9));
            p.clip_path(&Path::circle(Point(0., 0.), 12.));
            p.fill(Rect(0., 0., 1., 1.), [0; 4]);
            p.restore();
            p.fill(Rect(0., 0., 1., 1.), [0; 4]);
            p.restore();
            p.fill(Rect(0., 0., 1., 1.), [0; 4]);
        }
        let st = states(&s.ops);
        let fills: Vec<&State> = s
            .ops
            .iter()
            .zip(&st)
            .filter(|(o, _)| matches!(o, Op::Fill(..)))
            .map(|(_, s)| s)
            .collect();
        assert_eq!(fills.len(), 5);
        assert_eq!(fills[0], fills[4]);
        assert_eq!(fills[1], fills[3]);
        assert_eq!(fills[0].clips.len(), 0);
        assert_eq!(fills[1].clips.len(), 1);
        assert_eq!(fills[2].clips.len(), 2);
        assert_ne!(fills[1].matrix, fills[2].matrix);
    }
}
