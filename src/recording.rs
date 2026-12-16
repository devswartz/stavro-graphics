//! The test backend: a recording [Surface] and a fixed-advance [MonospaceMeasure].
//! Both use synthetic data and exist for headless tests of views. Real
//! glyph IDs and real rendering come from a renderer backend.

use crate::{
    FontId, Glyph, LaidOutLine, Painter, Point, Rect, Rgba, ShapedGlyph, ShapedRun, TextError,
    TextLayout, TextMeasure, TextStyle, Transform,
};

/// One recorded painter call.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Save,
    Restore,
    Map(Transform),
    Clip(Rect),
    Fill(Rect, Rgba),
    Line(Point, Point, f64, Rgba),
    Text(FontId, f64, Vec<Glyph>, Rgba),
    Polyline(Vec<Point>, f64, Rgba),
}

/// A drawing destination that records operations.
#[derive(Default, Debug)]
pub struct Surface {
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
}

/// A synthetic measure for recorder tests: every character advances by
/// `advance` units and maps to glyph `1000 + code point` in the first font.
/// It never wraps; the real line breaker lives in the backend.
pub struct MonospaceMeasure {
    pub advance: f64,
    /// Characters reported as missing.
    pub missing: Vec<char>,
}

impl MonospaceMeasure {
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
                }],
            }],
        })
    }
}
