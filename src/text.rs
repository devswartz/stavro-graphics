//! Portable text measurement. A backend implements [TextMeasure] over its
//! own shaper and line breaker (the Skia backend uses SkParagraph, with
//! HarfBuzz and ICU underneath); this module only carries the results.
//!
//! The result is plain data: glyph IDs, positions, cluster byte offsets and
//! line metrics. A view can cache it, anchor chords to byte offsets, and draw
//! it through any [Painter](crate::Painter) without knowing the renderer.

use crate::font_data::{join, union};
use crate::{
    Direction, FontId, FontSetId, Glyph, GlyphId, GlyphMetrics, MetricsError, Painter, Paragraph,
    Point, Rect, Rgba, StaleFonts, Substitution, TextSpan,
};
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

/// Where a line may break inside a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WordBreak {
    /// Unicode line breaking (UAX #14): between any two Hangul syllables or
    /// ideographs, otherwise between words.
    #[default]
    Normal,
    /// Keep words whole, like CSS `word-break: keep-all`: text moves to the
    /// next line at the space before the word. This is how Korean is usually
    /// set. A word wider than the line still breaks inside.
    KeepAll,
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
    /// breaks) and align to the start edge of `base`; at `f64::INFINITY` the
    /// right edge is the paragraph's own width. The result carries the
    /// glyph runs and the cluster boxes that caret positions, hit testing
    /// and selection use, so drawing and selecting share one measurement.
    fn paragraph(
        &self,
        text: &str,
        spans: &[TextSpan<'_>],
        base: Direction,
        max_width: f64,
    ) -> Result<Paragraph, TextError>;

    /// [TextMeasure::layout] with a word-breaking policy. The default ignores
    /// the policy, which is right for a backend that never breaks a word.
    fn layout_with(
        &self,
        text: &str,
        style: TextStyle<'_>,
        max_width: f64,
        _words: WordBreak,
    ) -> Result<TextLayout, TextError> {
        self.layout(text, style, max_width)
    }

    /// [TextMeasure::paragraph] with a word-breaking policy; see
    /// [TextMeasure::layout_with].
    fn paragraph_with(
        &self,
        text: &str,
        spans: &[TextSpan<'_>],
        base: Direction,
        max_width: f64,
        _words: WordBreak,
    ) -> Result<Paragraph, TextError> {
        self.paragraph(text, spans, base, max_width)
    }

    /// The identity of the fonts this measures with. Layouts carry it, so a
    /// result can be refused where the fonts are others. The default is
    /// `None`: this backend does not say, and nothing is refused.
    fn font_set(&self) -> Option<FontSetId> {
        None
    }

    /// The advance and ink box of one glyph at `size`, unhinted. `None` for
    /// an unknown font or glyph, and by default.
    fn glyph_metrics(&self, _font: FontId, _size: f64, _id: GlyphId) -> Option<GlyphMetrics> {
        None
    }

    /// Whether a text measured with the fonts `measured` still fits the
    /// current ones. A text or a backend without an identity passes.
    fn check_fonts(&self, measured: Option<FontSetId>) -> Result<(), StaleFonts> {
        match (measured, self.font_set()) {
            (Some(measured), Some(current)) if measured != current => {
                Err(StaleFonts { measured, current })
            }
            _ => Ok(()),
        }
    }

    /// The box around the outlines of a placed run, in the coordinates it was
    /// placed in; `None` when it draws nothing. Edges are not smoothed:
    /// pixels at an edge can be partly covered. Refuses a run measured with
    /// other fonts.
    fn ink_bounds(&self, run: &PlacedRun) -> Result<Option<Rect>, MetricsError> {
        self.check_fonts(run.fonts)
            .map_err(MetricsError::StaleFonts)?;
        let mut all = None;
        for g in &run.glyphs {
            let m =
                self.glyph_metrics(run.font, run.size, g.id)
                    .ok_or(MetricsError::UnknownGlyph {
                        font: run.font,
                        id: g.id,
                    })?;
            if let Some(Rect(x, y, w, h)) = m.ink {
                let Point(gx, gy) = g.baseline;
                all = Some(union(all, Rect(gx + x, gy + y, w, h)));
            }
        }
        Ok(all)
    }
}

/// Why text could not be shaped or laid out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextError {
    /// No face in the style's list has a glyph for `ch`, at byte `byte` of the text.
    MissingGlyph {
        /// The character no face has a glyph for.
        ch: char,
        /// Its byte offset in the text.
        byte: usize,
    },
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
    /// Visual lines, top to bottom.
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
    /// Distance from the baseline up to the top of the line's glyphs, positive.
    pub ascent: f64,
    /// Distance from the baseline down to the bottom of the line's glyphs,
    /// positive.
    pub descent: f64,
    /// Advance width, excluding trailing whitespace.
    pub width: f64,
    /// Runs in visual order. Each run uses one face.
    pub runs: Vec<ShapedRun>,
    /// The fonts it was measured with; `None` when made by hand.
    pub fonts: Option<FontSetId>,
}

/// Glyphs from one face, positioned relative to the line's baseline origin.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapedRun {
    /// The face of every glyph in the run.
    pub font: FontId,
    /// Size in logical units per em.
    pub size: f64,
    /// The glyphs in visual order.
    pub glyphs: Vec<ShapedGlyph>,
    /// What the glyphs spell; empty when the backend does not say.
    pub source: GlyphText,
    /// Which way the run reads. The glyphs are in visual order either way.
    pub direction: Direction,
}

/// One glyph of a [ShapedRun], placed relative to its line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapedGlyph {
    /// Glyph index in the run's face.
    pub id: GlyphId,
    /// Position relative to the line origin (x right, y down from baseline).
    pub x: f64,
    /// Vertical offset from the baseline, y down.
    pub y: f64,
    /// Byte offset in the source text of the cluster this glyph belongs to.
    pub cluster: usize,
}

/// The source text of a glyph run, cluster by cluster in glyph (visual)
/// order. A ligature is one glyph for several characters and a mark may be
/// several glyphs for one, so glyph IDs alone do not say what a run spells;
/// a PDF needs this for search, copy and screen readers. Because the order is
/// the glyphs', the text of a right-to-left run is not in reading order:
/// only each cluster's own text is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GlyphText {
    text: String,
    /// Per glyph: where its cluster's text starts in `text`.
    starts: Vec<u32>,
}

impl GlyphText {
    /// The text of `glyphs`, a run shaped from `source`. `clusters` are the
    /// byte offsets of every cluster of the whole layout, sorted: a cluster
    /// ends where the next one starts, less any line break or trailing space
    /// that made no glyph.
    pub fn of(source: &str, glyphs: &[ShapedGlyph], clusters: &[usize]) -> Self {
        let mut out = Self::default();
        let mut last = None;
        for g in glyphs {
            let next = clusters.partition_point(|c| *c <= g.cluster);
            let end = clusters.get(next).copied().unwrap_or(source.len());
            let text = source.get(g.cluster..end).unwrap_or_default();
            let first = text.chars().next().map_or(0, char::len_utf8);
            let kept = first + text[first..].trim_end().len();
            // Later glyphs of one cluster add no text.
            out.push(if last == Some(g.cluster) {
                ""
            } else {
                &text[..kept]
            });
            last = Some(g.cluster);
        }
        out
    }

    /// Add one glyph: its cluster's text, or "" when it belongs to the
    /// cluster of the glyph before it.
    pub fn push(&mut self, cluster: &str) {
        let start = match self.starts.last() {
            Some(s) if cluster.is_empty() => *s,
            _ => self.text.len() as u32,
        };
        self.starts.push(start);
        self.text.push_str(cluster);
    }

    /// The text glyph `i` adds, as given to [GlyphText::push].
    pub fn cluster(&self, i: usize) -> &str {
        let Some(start) = self.starts.get(i) else {
            return "";
        };
        if i > 0 && self.starts[i - 1] == *start {
            return "";
        }
        let end = self.starts[i..].iter().find(|s| *s > start);
        &self.text[*start as usize..end.map_or(self.text.len(), |e| *e as usize)]
    }

    /// Every cluster's text in glyph order.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Per glyph, the byte offset in [GlyphText::text] of its cluster.
    pub fn starts(&self) -> &[u32] {
        &self.starts
    }

    /// Append the text of `more` glyphs to that of `have` glyphs. If either
    /// side does not cover its glyphs, the result says nothing.
    fn append(&mut self, have: usize, other: &GlyphText, more: usize) {
        if self.starts.len() != have || other.starts.len() != more {
            *self = Self::default();
            return;
        }
        let base = self.text.len() as u32;
        self.starts.extend(other.starts.iter().map(|s| s + base));
        self.text.push_str(&other.text);
    }
}

/// A run placed at absolute logical coordinates, ready for [Painter::glyphs].
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedRun {
    /// The face of every glyph in the run.
    pub font: FontId,
    /// Size in logical units per em.
    pub size: f64,
    /// The glyphs at absolute positions.
    pub glyphs: Vec<Glyph>,
    /// What the glyphs spell; empty when unknown.
    pub source: GlyphText,
    /// The fonts it was measured with. `None` makes no claim: the glyphs are
    /// drawn with whatever fonts the surface has.
    pub fonts: Option<FontSetId>,
}

impl PlacedRun {
    /// Draw the run with [Painter::glyph_run].
    pub fn draw(&self, painter: &mut dyn Painter, color: Rgba) {
        painter.glyph_run(self, color);
    }
}

impl TextLayout {
    /// The fonts it was measured with; `None` when made by hand.
    pub fn fonts(&self) -> Option<FontSetId> {
        self.lines.first().and_then(|l| l.fonts)
    }

    /// Where the text needed another face than the first of `style`, the
    /// style it was measured with. In text order. Runs without source text
    /// are not covered.
    pub fn substitutions(&self, style: TextStyle<'_>) -> Vec<Substitution> {
        let runs = self.lines.iter().flat_map(|l| &l.runs);
        join(
            runs.flat_map(|r| r.substitutions(|_| style.fonts.first().copied()))
                .collect(),
        )
    }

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

impl ShapedRun {
    /// Every cluster not in the face its style asked for first.
    pub(crate) fn substitutions(
        &self,
        requested: impl Fn(usize) -> Option<FontId>,
    ) -> Vec<Substitution> {
        let mut out = Vec::new();
        for (i, g) in self.glyphs.iter().enumerate() {
            let len = self.source.cluster(i).len();
            match requested(g.cluster) {
                Some(requested) if requested != self.font && len > 0 => out.push(Substitution {
                    range: g.cluster..g.cluster + len,
                    requested,
                    used: self.font,
                }),
                _ => {}
            }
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
                Some(last)
                    if last.font == run.font
                        && last.size == run.size
                        && last.fonts == self.fonts =>
                {
                    last.source
                        .append(last.glyphs.len(), &run.source, run.glyphs.len());
                    last.glyphs.extend(glyphs)
                }
                _ => out.push(PlacedRun {
                    font: run.font,
                    size: run.size,
                    glyphs: glyphs.collect(),
                    source: run.source.clone(),
                    fonts: self.fonts,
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
                    source: GlyphText::default(),
                    direction: Direction::Ltr,
                },
                ShapedRun {
                    font: FontId(2),
                    size: 10.,
                    glyphs: vec![g(9, 15., 3)],
                    source: GlyphText::default(),
                    direction: Direction::Ltr,
                },
            ],
            fonts: None,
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
            source: GlyphText::default(),
            fonts: None,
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
    fn a_glyph_text_follows_ligatures_marks_and_dropped_breaks() {
        // "office \nñ": a ligature at 1, a space and break without glyphs,
        // and a letter whose mark is a second glyph.
        let text = "office \nn\u{303}";
        let glyphs = [g(1, 0., 0), g(2, 1., 1), g(3, 2., 4), g(4, 3., 5)];
        let n = [g(5, 0., 8), g(6, 0., 8)];
        let all = [0, 1, 4, 5, 8];
        let mut t = GlyphText::of(text, &glyphs, &all);
        assert_eq!(t.text(), "office");
        assert_eq!(t.cluster(1), "ffi");
        t.append(4, &GlyphText::of(text, &n, &all), 2);
        assert_eq!(t.starts(), [0, 1, 4, 5, 6, 6]);
        assert_eq!((t.cluster(4), t.cluster(5)), ("n\u{303}", ""));
        t.append(5, &GlyphText::default(), 0);
        assert_eq!(t, GlyphText::default(), "a length mismatch says nothing");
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
