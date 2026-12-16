//! Portable text measurement. A backend implements [TextMeasure] over its
//! own shaper and line breaker (the Skia backend uses SkParagraph, with
//! HarfBuzz and ICU underneath); this module only carries the results.
//!
//! The result is plain data: glyph IDs, positions, cluster byte offsets and
//! line metrics. A view can cache it, anchor chords to byte offsets, and draw
//! it through any [Painter](crate::Painter) without knowing the renderer.

use crate::{Direction, FontId, Glyph, GlyphId, Painter, Paragraph, Point, Rgba, TextSpan};
use std::ops::Range;

/// Font selection for one layout request.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle<'a> {
    /// Bundled faces in fallback order. A character uses the first face that
    /// has it. There is no system fallback: a character none of them covers
    /// is a [TextError::MissingGlyph].
    pub fonts: &'a [FontId],
    /// Size in logical units per em.
    pub size: f64,
}

/// Shape and break text. Implemented by a backend.
pub trait TextMeasure {
    /// Shape `text` and break it into lines no wider than `max_width`
    /// logical units. Pass `f64::INFINITY` for a single unbroken line
    /// (explicit `\n` still breaks). Left-to-right, single-style text; use
    /// [TextMeasure::paragraph] for rich or bidirectional text.
    fn layout(
        &self,
        text: &str,
        style: TextStyle<'_>,
        max_width: f64,
    ) -> Result<TextLayout, TextError>;

    /// Shape, bidi-reorder and break a rich paragraph: `spans` style
    /// consecutive ranges of `text` (see [validate_spans](crate::validate_spans)), lines are no
    /// wider than `max_width` (`f64::INFINITY`: break only at hard line
    /// breaks) and align to the start edge of `base`. The result carries the
    /// glyph runs and the cluster boxes that caret positions, hit testing
    /// and selection use, so drawing and selecting share one measurement.
    fn paragraph(
        &self,
        text: &str,
        spans: &[TextSpan<'_>],
        base: Direction,
        max_width: f64,
    ) -> Result<Paragraph, TextError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextError {
    /// No face in the style's list has a glyph for `ch`, at byte `byte` of the text.
    MissingGlyph { ch: char, byte: usize },
    /// The backend has no face registered under this id.
    UnknownFont(FontId),
    /// The size or width is not a positive finite number, or the font list is empty.
    InvalidStyle,
}

impl std::fmt::Display for TextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TextError::MissingGlyph { ch, byte } => {
                write!(
                    f,
                    "no bundled font has a glyph for {ch:?} (U+{:04X}) at byte {byte}",
                    *ch as u32
                )
            }
            TextError::UnknownFont(id) => write!(f, "font {id:?} is not registered"),
            TextError::InvalidStyle => write!(f, "invalid text style or width"),
        }
    }
}

impl std::error::Error for TextError {}

/// A laid-out block of text. Coordinates are relative to the block's top-left.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextLayout {
    pub lines: Vec<LaidOutLine>,
    /// Width of the widest line.
    pub width: f64,
    /// Total height including line spacing.
    pub height: f64,
}

/// One visual line.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LaidOutLine {
    /// Byte range of the source text on this line, including trailing spaces.
    pub range: Range<usize>,
    /// Baseline y relative to the top of the block.
    pub baseline: f64,
    pub ascent: f64,
    pub descent: f64,
    /// Advance width, excluding trailing whitespace.
    pub width: f64,
    /// Runs in visual order. Each run uses one face.
    pub runs: Vec<ShapedRun>,
}

/// Glyphs from one face, positioned relative to the line's baseline origin.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapedRun {
    pub font: FontId,
    pub size: f64,
    pub glyphs: Vec<ShapedGlyph>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapedGlyph {
    pub id: GlyphId,
    /// Position relative to the line origin (x right, y down from baseline).
    pub x: f64,
    pub y: f64,
    /// Byte offset in the source text of the cluster this glyph belongs to.
    pub cluster: usize,
}

/// A run placed at absolute logical coordinates, ready for [Painter::glyphs].
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedRun {
    pub font: FontId,
    pub size: f64,
    pub glyphs: Vec<Glyph>,
}

impl PlacedRun {
    pub fn draw(&self, painter: &mut dyn Painter, color: Rgba) {
        painter.glyphs(self.font, self.size, &self.glyphs, color);
    }
}

impl TextLayout {
    /// The line containing byte `byte` (the last line for `byte == len`).
    pub fn line_at(&self, byte: usize) -> Option<&LaidOutLine> {
        self.lines
            .iter()
            .find(|l| l.range.contains(&byte))
            .or_else(|| self.lines.last().filter(|l| l.range.end == byte))
    }

    /// Caret position at the start of the cluster containing `byte`:
    /// x relative to the block's left and the line's baseline y. Use it to
    /// anchor a chord to a syllable or character.
    pub fn caret(&self, byte: usize) -> Option<Point> {
        let line = self.line_at(byte)?;
        Some(Point(line.x_at(byte), line.baseline))
    }

    /// Place every run at `origin` (the block's top-left), merging adjacent
    /// runs that share a face and size so a painter sees few calls.
    pub fn place(&self, origin: Point) -> Vec<PlacedRun> {
        let mut out = Vec::new();
        for line in &self.lines {
            line.place_into(Point(origin.0, origin.1 + line.baseline), &mut out);
        }
        out
    }
}

impl LaidOutLine {
    /// x of the cluster containing `byte`, relative to the line start.
    /// Returns the line width at or after the end of the line's glyphs.
    pub fn x_at(&self, byte: usize) -> f64 {
        let mut best: Option<(usize, f64)> = None;
        let mut after: Option<(usize, f64)> = None;
        for g in self.runs.iter().flat_map(|r| &r.glyphs) {
            if g.cluster <= byte {
                if best.is_none_or(|(c, _)| g.cluster > c) {
                    best = Some((g.cluster, g.x));
                }
            } else if after.is_none_or(|(c, _)| g.cluster < c) {
                after = Some((g.cluster, g.x));
            }
        }
        match (best, after) {
            (Some((_, x)), _) if byte < self.range.end => x,
            (_, Some((_, x))) => x,
            _ => self.width,
        }
    }

    /// Append this line's runs placed with the baseline origin at `origin`.
    pub fn place_into(&self, origin: Point, out: &mut Vec<PlacedRun>) {
        for run in &self.runs {
            let glyphs = run.glyphs.iter().map(|g| Glyph {
                id: g.id,
                baseline: Point(origin.0 + g.x, origin.1 + g.y),
            });
            match out.last_mut() {
                Some(last) if last.font == run.font && last.size == run.size => {
                    last.glyphs.extend(glyphs)
                }
                _ => out.push(PlacedRun {
                    font: run.font,
                    size: run.size,
                    glyphs: glyphs.collect(),
                }),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::{MonospaceMeasure, Op, Surface};

    fn g(id: GlyphId, x: f64, cluster: usize) -> ShapedGlyph {
        ShapedGlyph {
            id,
            x,
            y: 0.,
            cluster,
        }
    }

    /// "añob" shaped with a ligature-like cluster: 'a' at 0, "ñ" (2 bytes) at 1, "ob" one cluster at 3.
    fn line() -> LaidOutLine {
        LaidOutLine {
            range: 0..5,
            baseline: 10.,
            ascent: 8.,
            descent: 2.,
            width: 30.,
            runs: vec![
                ShapedRun {
                    font: FontId(1),
                    size: 10.,
                    glyphs: vec![g(5, 0., 0), g(6, 7.5, 1)],
                },
                ShapedRun {
                    font: FontId(2),
                    size: 10.,
                    glyphs: vec![g(9, 15., 3)],
                },
            ],
        }
    }

    #[test]
    fn caret_uses_the_start_of_the_containing_cluster() {
        let l = line();
        assert_eq!(l.x_at(0), 0.);
        assert_eq!(l.x_at(1), 7.5);
        assert_eq!(l.x_at(2), 7.5, "inside the two-byte ñ");
        assert_eq!(l.x_at(4), 15., "inside the merged cluster");
        assert_eq!(l.x_at(5), 30., "end of text is the line width");
        let layout = TextLayout {
            width: 30.,
            height: 10.,
            lines: vec![l],
        };
        assert_eq!(layout.caret(1), Some(Point(7.5, 10.)));
        assert_eq!(layout.caret(5), Some(Point(30., 10.)));
        assert_eq!(layout.caret(6), None);
    }

    #[test]
    fn placing_merges_runs_only_when_face_and_size_match() {
        let layout = TextLayout {
            width: 30.,
            height: 10.,
            lines: vec![line(), line()],
        };
        let placed = layout.place(Point(100., 50.));
        // Lines 1 and 2 alternate faces 1,2,1,2: no adjacent pair matches.
        assert_eq!(placed.len(), 4);
        assert_eq!(placed[0].glyphs[1].baseline, Point(107.5, 60.));
        let mut same = vec![PlacedRun {
            font: FontId(2),
            size: 10.,
            glyphs: vec![],
        }];
        LaidOutLine {
            runs: vec![line().runs[1].clone()],
            ..line()
        }
        .place_into(Point(0., 0.), &mut same);
        assert_eq!(same.len(), 1, "same face and size extends the previous run");
        assert_eq!(same[0].glyphs.len(), 1);
    }

    #[test]
    fn a_placed_run_draws_as_one_painter_call() {
        let layout = MonospaceMeasure::new(12.)
            .layout(
                "Sí",
                TextStyle {
                    fonts: &[FontId(3)],
                    size: 19.,
                },
                f64::INFINITY,
            )
            .unwrap();
        let mut surface = Surface::default();
        {
            let mut p = surface.painter();
            for run in layout.place(Point(48., 0.)) {
                run.draw(&mut p, [0, 0, 0, 255]);
            }
        }
        let [Op::Text(FontId(3), size, glyphs, _)] = surface.ops.as_slice() else {
            panic!("{:?}", surface.ops)
        };
        assert_eq!(*size, 19.);
        assert_eq!(glyphs.len(), 2);
        assert_eq!(glyphs[1].baseline.0, 60.);
    }

    #[test]
    fn empty_font_list_is_an_error() {
        let r = MonospaceMeasure::new(12.).layout(
            "x",
            TextStyle {
                fonts: &[],
                size: 19.,
            },
            100.,
        );
        assert_eq!(r, Err(TextError::InvalidStyle));
    }
}
