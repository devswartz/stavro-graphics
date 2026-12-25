//! Selectable rich paragraphs: mixed fonts, sizes and colours, bidirectional
//! text, carets with a defined affinity, hit testing, caret movement and
//! selection geometry.
//!
//! A backend shapes and breaks the text (the Skia backend uses SkParagraph,
//! with HarfBuzz, ICU bidi and ICU line breaking) and reports what it drew:
//! glyph runs per line and one box per shaping cluster (a ligature is one
//! cluster, a base letter with its combining marks usually is too). This
//! module turns that into grapheme boxes and does all caret and selection
//! work itself, so every backend and host gets the same caret rules from the
//! same numbers. Rendering, selection and anchors (chords) use the same
//! boxes.
//!
//! # Caret model
//!
//! A caret sits at a grapheme boundary (UAX #29 extended grapheme clusters:
//! a letter with its combining marks, a Hangul syllable, an emoji ZWJ
//! sequence never split). The same boundary can have two screen positions:
//! at a soft line wrap (end of one line, start of the next) and where text
//! direction changes. [Affinity] picks one:
//!
//! - [Affinity::Downstream]: the leading edge of the grapheme that starts at
//!   the offset (the left edge of a left-to-right grapheme, the right edge of
//!   a right-to-left one).
//! - [Affinity::Upstream]: the trailing edge of the grapheme that ends at the
//!   offset.
//!
//! Where only one side exists the caret takes it: offset 0 is downstream,
//! the end of the text is upstream, and the position just after a hard line
//! break is downstream (on the new line). Where both affinities give the
//! same position (inside a run, away from wraps) the caret is downstream.
//! [Paragraph::caret] gives this canonical form; two different canonical
//! carets with the same offset are at different positions. Different
//! offsets can still share a position where runs meet (after a space and
//! after the right-to-left word that follows it): hit testing then returns
//! the caret attached to the grapheme the point is over.
//!
//! A ligature cluster that covers several graphemes ("ffi" in Noto Sans) is
//! split into equal parts, in the cluster's direction, so a caret can stand
//! inside it, as in most text editors. A grapheme that the shaper splits
//! over several clusters (a mark shaped in another span's font) takes the
//! union of their boxes.
//!
//! Within a line, graphemes are ordered visually and their edges are shared:
//! the caret position between two neighbouring graphemes is one number
//! whichever of them the caret belongs to. So a caret maps to screen and
//! back to the same screen position exactly.

use crate::{
    Glyph, GlyphText, Painter, PlacedRun, Point, Rect, Rgba, ShapedRun, TextError, TextStyle,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// Paragraph base direction (the UAX #9 paragraph level). It decides line
/// alignment (start edge), the order of mixed runs and which way "forward"
/// is at the ends of lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Direction {
    /// Left to right.
    #[default]
    Ltr,
    /// Right to left.
    Rtl,
}

/// One styled range of a paragraph's text. Spans cover the text in order,
/// without gaps or overlaps, on `char` boundaries.
#[derive(Debug, Clone, PartialEq)]
pub struct TextSpan<'a> {
    /// Byte range of the text this span styles.
    pub range: Range<usize>,
    /// Fonts and size for the range.
    pub style: TextStyle<'a>,
    /// Text colour, unpremultiplied sRGB.
    pub color: Rgba,
}

/// Check the spans a [crate::TextMeasure::paragraph] call receives. Every
/// backend calls this first so all report the same errors.
pub fn validate_spans(text: &str, spans: &[TextSpan<'_>], max_width: f64) -> Result<(), TextError> {
    if max_width.is_nan() || max_width <= 0. {
        return Err(TextError::InvalidStyle);
    }
    let mut at = 0;
    for s in spans {
        if s.range.start != at
            || s.range.end <= s.range.start
            || !text.is_char_boundary(s.range.end)
            || s.style.fonts.is_empty()
            || !(s.style.size.is_finite() && s.style.size > 0.)
        {
            return Err(TextError::InvalidStyle);
        }
        at = s.range.end;
    }
    if at != text.len() {
        return Err(TextError::InvalidStyle);
    }
    Ok(())
}

/// One shaping cluster as the backend placed it: the smallest unit the
/// shaper keeps together, with its advance box on its line.
#[derive(Debug, Clone, PartialEq)]
pub struct Cluster {
    /// Byte range in the text.
    pub range: Range<usize>,
    /// Index of the line it is on.
    pub line: usize,
    /// Left and right edge, relative to the paragraph's left.
    pub x0: f64,
    /// Right edge, relative to the paragraph's left.
    pub x1: f64,
    /// The cluster's resolved direction (its bidi level is odd).
    pub rtl: bool,
}

/// One visual line of a paragraph.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParagraphLine {
    /// Byte range, including trailing spaces and the line break.
    pub range: Range<usize>,
    /// Lines tile vertically: a line's top is the previous line's bottom.
    /// Carets and selections span top to bottom.
    pub top: f64,
    /// The line's bottom edge, relative to the paragraph's top.
    pub bottom: f64,
    /// Baseline y relative to the paragraph's top.
    pub baseline: f64,
    /// Left edge and width of the line's content (without trailing spaces),
    /// after alignment to the base direction's start edge.
    pub left: f64,
    /// Width of the line's content in logical units.
    pub width: f64,
    /// Runs in visual order, positioned like [crate::LaidOutLine]'s runs:
    /// x relative to the paragraph's left, y relative to `baseline`.
    pub runs: Vec<ShapedRun>,
}

/// One grapheme cluster with its box on its line.
#[derive(Debug, Clone, PartialEq)]
pub struct Grapheme {
    /// Byte range of the grapheme in the text.
    pub range: Range<usize>,
    /// Index of the line it is on.
    pub line: usize,
    /// Left edge of its box, relative to the paragraph's left.
    pub x0: f64,
    /// Right edge of its box, relative to the paragraph's left.
    pub x1: f64,
    /// Whether it reads right to left.
    pub rtl: bool,
    /// A hard line break (`\n`, `\r\n`, `\r`, U+2028, U+2029). It has no
    /// width and stands at the end of its line in the base direction.
    pub newline: bool,
}

/// Which neighbour of its offset a [Caret] attaches to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Affinity {
    /// Attach to the grapheme that ends at the offset (its trailing edge).
    Upstream,
    /// Attach to the grapheme that starts at the offset (its leading edge).
    #[default]
    Downstream,
}

/// A caret: a byte offset at a grapheme boundary and an affinity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Caret {
    /// Byte offset in the text.
    pub offset: usize,
    /// Which side of the offset the caret is shown on.
    pub affinity: Affinity,
}

impl Caret {
    /// A caret at `offset` with [Affinity::Downstream].
    pub fn downstream(offset: usize) -> Self {
        Caret {
            offset,
            affinity: Affinity::Downstream,
        }
    }
    /// A caret at `offset` with [Affinity::Upstream].
    pub fn upstream(offset: usize) -> Self {
        Caret {
            offset,
            affinity: Affinity::Upstream,
        }
    }
}

/// Where a caret is drawn: a vertical bar at `x` from `top` to `bottom` on
/// line `line`, in paragraph coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaretRect {
    /// Index of the line it is on.
    pub line: usize,
    /// Horizontal position of the bar.
    pub x: f64,
    /// Top of the bar.
    pub top: f64,
    /// Bottom of the bar.
    pub bottom: f64,
}

/// Arrow-key movement. Left and right are visual (they follow the screen,
/// also across bidi runs); up and down keep a goal x.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Motion {
    /// One grapheme to the left on screen.
    Left,
    /// One grapheme to the right on screen.
    Right,
    /// To the line above, near the goal x.
    Up,
    /// To the line below, near the goal x.
    Down,
    /// Logical start of the caret's line.
    LineStart,
    /// Logical end of the caret's line, before a hard line break.
    LineEnd,
    /// Start or end of the paragraph.
    Start,
    /// Logical end of the paragraph.
    End,
}

/// A laid-out rich paragraph. Plain data: compare it, cache it, draw it
/// with [Paragraph::draw].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Paragraph {
    /// The base direction it was laid out with.
    pub base: Direction,
    /// Length of the text in bytes.
    pub text_len: usize,
    /// Visual lines, top to bottom; [Paragraph::new] ensures at least one.
    pub lines: Vec<ParagraphLine>,
    /// In logical (text) order.
    pub graphemes: Vec<Grapheme>,
    /// Colour per span, in text order.
    pub colors: Vec<(Range<usize>, Rgba)>,
    /// Widest line and total height.
    pub width: f64,
    /// Total height: the bottom of the last line.
    pub height: f64,
    /// Per line: grapheme indices in visual order (left to right), without
    /// line breaks.
    visual: Vec<Vec<usize>>,
    /// Per line: the shared edge positions, `visual.len() + 1` of them.
    slots: Vec<Vec<f64>>,
    /// Per grapheme: its index in its line's `visual` (line breaks: none).
    vis_index: Vec<Option<usize>>,
}

/// A caret resolved to its line and visual slot.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Resolved {
    caret: Caret,
    line: usize,
    slot: usize,
}

fn is_newline(s: &str) -> bool {
    matches!(s, "\n" | "\r\n" | "\r" | "\u{2028}" | "\u{2029}")
}

impl Paragraph {
    /// Build a paragraph from a backend's lines and clusters. `lines` carry
    /// top, bottom, baseline, left, width and runs; their ranges are
    /// recomputed here from the clusters. `clusters` may come in any order;
    /// text not covered by a cluster gets a zero-width box after the
    /// preceding grapheme.
    pub fn new(
        text: &str,
        base: Direction,
        mut lines: Vec<ParagraphLine>,
        mut clusters: Vec<Cluster>,
        colors: Vec<(Range<usize>, Rgba)>,
    ) -> Paragraph {
        if lines.is_empty() {
            lines.push(ParagraphLine::default());
        }
        let nlines = lines.len();
        clusters.sort_by_key(|c| (c.range.start, c.range.end));
        let ranges: Vec<Range<usize>> = text
            .grapheme_indices(true)
            .map(|(i, g)| i..i + g.len())
            .collect();
        // Grapheme index of each byte boundary start.
        let index_of = |byte: usize| ranges.partition_point(|r| r.end <= byte);

        let mut boxes: Vec<Option<(usize, f64, f64, bool)>> = vec![None; ranges.len()];
        for c in &clusters {
            if c.range.start >= c.range.end || c.line >= nlines {
                continue;
            }
            let first = index_of(c.range.start);
            let mut last = first;
            while last < ranges.len() && ranges[last].start < c.range.end {
                last += 1;
            }
            let k = (last - first).max(1);
            let w = (c.x1 - c.x0) / k as f64;
            for (j, gi) in (first..last).enumerate() {
                let (a, b) = if c.rtl {
                    (c.x1 - (j + 1) as f64 * w, c.x1 - j as f64 * w)
                } else {
                    (c.x0 + j as f64 * w, c.x0 + (j + 1) as f64 * w)
                };
                // Exact edges at the cluster's ends.
                let a = if (c.rtl && j + 1 == k) || (!c.rtl && j == 0) {
                    c.x0
                } else {
                    a
                };
                let b = if (c.rtl && j == 0) || (!c.rtl && j + 1 == k) {
                    c.x1
                } else {
                    b
                };
                boxes[gi] = Some(match boxes[gi] {
                    None => (c.line, a, b, c.rtl),
                    Some((line, x0, x1, rtl)) if line == c.line => {
                        (line, x0.min(a), x1.max(b), rtl)
                    }
                    Some(other) => other,
                });
            }
        }

        let mut graphemes: Vec<Grapheme> = Vec::with_capacity(ranges.len());
        for (gi, r) in ranges.iter().enumerate() {
            let newline = is_newline(&text[r.clone()]);
            let g = match boxes[gi] {
                Some((line, x0, x1, rtl)) => Grapheme {
                    range: r.clone(),
                    line,
                    x0,
                    x1,
                    rtl,
                    newline,
                },
                None => {
                    let (line, x, rtl) = match graphemes.last() {
                        Some(p) if !p.newline => (p.line, if p.rtl { p.x0 } else { p.x1 }, p.rtl),
                        Some(p) => (
                            (p.line + 1).min(nlines - 1),
                            f64::NAN,
                            base == Direction::Rtl,
                        ),
                        None => (0, f64::NAN, base == Direction::Rtl),
                    };
                    Grapheme {
                        range: r.clone(),
                        line,
                        x0: x,
                        x1: x,
                        rtl,
                        newline,
                    }
                }
            };
            graphemes.push(g);
        }
        // Lines never go backwards in text order.
        for i in 1..graphemes.len() {
            if graphemes[i].line < graphemes[i - 1].line {
                graphemes[i].line = graphemes[i - 1].line;
            }
        }

        // Line ranges from the graphemes.
        let mut at = 0;
        for (li, line) in lines.iter_mut().enumerate() {
            let start = graphemes
                .iter()
                .find(|g| g.line == li)
                .map_or(at, |g| g.range.start)
                .max(at);
            let end = graphemes
                .iter()
                .rev()
                .find(|g| g.line == li)
                .map_or(start, |g| g.range.end);
            line.range = start..end;
            at = end;
        }

        // Visual order and shared edges per line.
        let mut visual = vec![Vec::new(); nlines];
        let mut slots = vec![Vec::new(); nlines];
        let mut vis_index = vec![None; graphemes.len()];
        for li in 0..nlines {
            let mut v: Vec<usize> = (0..graphemes.len())
                .filter(|&i| graphemes[i].line == li && !graphemes[i].newline)
                .collect();
            for &i in &v {
                let g = &mut graphemes[i];
                if g.x0.is_nan() {
                    let l = &lines[li];
                    let x = if base == Direction::Rtl {
                        l.left + l.width
                    } else {
                        l.left
                    };
                    g.x0 = x;
                    g.x1 = x;
                }
            }
            v.sort_by(|&a, &b| {
                let (ga, gb) = (&graphemes[a], &graphemes[b]);
                (ga.x0 + ga.x1).total_cmp(&(gb.x0 + gb.x1)).then_with(|| {
                    // Zero-width neighbours keep their logical order in
                    // their direction.
                    if ga.rtl {
                        b.cmp(&a)
                    } else {
                        a.cmp(&b)
                    }
                })
            });
            let l = &lines[li];
            let mut s = Vec::with_capacity(v.len() + 1);
            match v.first() {
                Some(&i) => s.push(graphemes[i].x0),
                None => s.push(if base == Direction::Rtl {
                    l.left + l.width
                } else {
                    l.left
                }),
            }
            for &i in &v {
                let prev = *s.last().unwrap_or(&0.);
                s.push(graphemes[i].x1.max(prev));
            }
            for (k, &i) in v.iter().enumerate() {
                vis_index[i] = Some(k);
                graphemes[i].x0 = s[k];
                graphemes[i].x1 = s[k + 1];
            }
            // Line breaks stand at the base-direction end of the line.
            let end = if base == Direction::Rtl {
                s[0]
            } else {
                s[s.len() - 1]
            };
            for g in graphemes.iter_mut().filter(|g| g.line == li && g.newline) {
                g.x0 = end;
                g.x1 = end;
                g.rtl = base == Direction::Rtl;
            }
            visual[li] = v;
            slots[li] = s;
        }

        let width = lines.iter().map(|l| l.width).fold(0., f64::max);
        let height = lines.last().map_or(0., |l| l.bottom);
        Paragraph {
            base,
            text_len: text.len(),
            lines,
            graphemes,
            colors,
            width,
            height,
            visual,
            slots,
            vis_index,
        }
    }

    /// Whether `offset` is a grapheme boundary (a valid caret offset).
    pub fn is_boundary(&self, offset: usize) -> bool {
        offset == 0
            || offset == self.text_len
            || self
                .graphemes
                .binary_search_by_key(&offset, |g| g.range.start)
                .is_ok()
    }

    /// The nearest boundary at or before `offset`.
    pub fn snap(&self, offset: usize) -> usize {
        if offset >= self.text_len {
            return self.text_len;
        }
        let i = self.graphemes.partition_point(|g| g.range.end <= offset);
        self.graphemes
            .get(i)
            .map_or(self.text_len, |g| g.range.start)
    }

    /// The grapheme starting at `offset` and the one ending there.
    fn around(&self, offset: usize) -> (Option<usize>, Option<usize>) {
        let i = self.graphemes.partition_point(|g| g.range.start < offset);
        let after =
            (i < self.graphemes.len() && self.graphemes[i].range.start == offset).then_some(i);
        let before = (i > 0 && self.graphemes[i - 1].range.end == offset).then(|| i - 1);
        (after, before)
    }

    fn base_end_slot(&self, line: usize) -> usize {
        match self.base {
            Direction::Ltr => self.visual[line].len(),
            Direction::Rtl => 0,
        }
    }

    fn base_start_slot(&self, line: usize) -> usize {
        match self.base {
            Direction::Ltr => 0,
            Direction::Rtl => self.visual[line].len(),
        }
    }

    /// Resolve a caret. When both affinities stand at the same place (any
    /// boundary that is not at a wrap or a direction change) the canonical
    /// caret is downstream, so each screen position of an offset has one
    /// caret.
    fn resolve(&self, c: Caret) -> Option<Resolved> {
        let r = self.resolve_raw(c)?;
        if r.caret.affinity == Affinity::Upstream {
            if let Some(d) = self.resolve_raw(Caret::downstream(c.offset)) {
                if d.caret.affinity == Affinity::Downstream && (d.line, d.slot) == (r.line, r.slot)
                {
                    return Some(d);
                }
            }
        }
        Some(r)
    }

    fn resolve_raw(&self, c: Caret) -> Option<Resolved> {
        if c.offset > self.text_len || !self.is_boundary(c.offset) {
            return None;
        }
        let (after, before) = self.around(c.offset);
        let g = |i: usize| &self.graphemes[i];
        let mut affinity = c.affinity;
        if affinity == Affinity::Upstream && before.is_none_or(|b| g(b).newline) {
            affinity = Affinity::Downstream;
        }
        if affinity == Affinity::Downstream
            && after.is_none()
            && before.is_some_and(|b| !g(b).newline)
        {
            affinity = Affinity::Upstream;
        }
        let caret = Caret {
            offset: c.offset,
            affinity,
        };
        let (line, slot) = match affinity {
            Affinity::Downstream => match after {
                Some(a) if g(a).newline => (g(a).line, self.base_end_slot(g(a).line)),
                Some(a) => {
                    let k = self.vis_index[a]?;
                    (g(a).line, if g(a).rtl { k + 1 } else { k })
                }
                None => {
                    // The end of the text after a final line break (or of
                    // an empty text): the last line's start.
                    let last = self.lines.len() - 1;
                    match before {
                        Some(b) if g(b).line == last => (last, self.base_end_slot(last)),
                        _ => (last, self.base_start_slot(last)),
                    }
                }
            },
            Affinity::Upstream => {
                let b = before?;
                let k = self.vis_index[b]?;
                (g(b).line, if g(b).rtl { k } else { k + 1 })
            }
        };
        Some(Resolved { caret, line, slot })
    }

    /// The canonical form of a caret (see the module docs), or `None` when
    /// the offset is not a grapheme boundary of the text.
    pub fn caret(&self, c: Caret) -> Option<Caret> {
        self.resolve(c).map(|r| r.caret)
    }

    /// Screen position of a caret, in paragraph coordinates.
    pub fn caret_rect(&self, c: Caret) -> Option<CaretRect> {
        let r = self.resolve(c)?;
        Some(self.slot_rect(r.line, r.slot))
    }

    fn slot_rect(&self, line: usize, slot: usize) -> CaretRect {
        let l = &self.lines[line];
        CaretRect {
            line,
            x: self.slots[line][slot],
            top: l.top,
            bottom: l.bottom,
        }
    }

    /// The caret at a visual slot of a line.
    fn at_slot(&self, line: usize, slot: usize) -> Caret {
        let v = &self.visual[line];
        let c = if v.is_empty() {
            Caret::downstream(self.lines[line].range.start)
        } else if slot < v.len() {
            self.left_edge(v[slot])
        } else {
            self.right_edge(v[v.len() - 1])
        };
        self.caret(c).unwrap_or(c)
    }

    /// The caret at a grapheme's left edge.
    fn left_edge(&self, i: usize) -> Caret {
        let g = &self.graphemes[i];
        if g.rtl {
            Caret::upstream(g.range.end)
        } else {
            Caret::downstream(g.range.start)
        }
    }

    /// The caret at a grapheme's right edge.
    fn right_edge(&self, i: usize) -> Caret {
        let g = &self.graphemes[i];
        if g.rtl {
            Caret::downstream(g.range.start)
        } else {
            Caret::upstream(g.range.end)
        }
    }

    /// The line whose band contains `y` (clamped to the first and last).
    pub fn line_at_y(&self, y: f64) -> usize {
        self.lines
            .iter()
            .position(|l| y < l.bottom)
            .unwrap_or(self.lines.len() - 1)
    }

    /// Hit test: the caret for a point in paragraph coordinates. The point
    /// picks the line by y and the nearest edge of the grapheme under x; a
    /// point beyond a line's ends takes its first or last edge. Edges of a
    /// grapheme give the caret attached to that grapheme, so a click on the
    /// right half of the last grapheme of a wrapped line stays on that line
    /// (upstream).
    pub fn hit(&self, at: Point) -> Caret {
        self.hit_line(self.line_at_y(at.1), at.0)
    }

    /// Hit test within one line.
    pub fn hit_line(&self, line: usize, x: f64) -> Caret {
        let line = line.min(self.lines.len() - 1);
        let s = &self.slots[line];
        let n = s.len() - 1;
        let slot = if n == 0 || x < s[0] {
            0
        } else if x >= s[n] {
            n
        } else {
            let k = (0..n).find(|&k| s[k] <= x && x < s[k + 1]).unwrap_or(n);
            if k < n && x >= (s[k] + s[k + 1]) / 2. {
                k + 1
            } else {
                k
            }
        };
        self.at_slot(line, slot)
    }

    /// Move a caret. `goal_x` is the sticky x for up and down (pass the
    /// previous result's goal while the user keeps pressing up or down;
    /// `None` starts from the caret). Returns the new caret and the goal to
    /// keep. Left and right move one grapheme visually; at a line's end
    /// they continue on the next or previous line in the base direction
    /// (in a left-to-right paragraph, right from the end of a line goes to
    /// the start of the next). Up from the first line goes to the start of
    /// the paragraph, down from the last to its end. Home and end
    /// ([Motion::LineStart], [Motion::LineEnd]) are logical. An invalid
    /// caret is snapped first.
    pub fn move_caret(
        &self,
        c: Caret,
        motion: Motion,
        goal_x: Option<f64>,
    ) -> (Caret, Option<f64>) {
        let c = Caret {
            offset: self.snap(c.offset),
            ..c
        };
        let Some(r) = self.resolve(c) else {
            return (c, None);
        };
        let n = self.visual[r.line].len();
        let last = self.lines.len() - 1;
        let rtl = self.base == Direction::Rtl;
        let next = match motion {
            Motion::Right if r.slot < n => self.right_edge(self.visual[r.line][r.slot]),
            Motion::Left if r.slot > 0 => self.left_edge(self.visual[r.line][r.slot - 1]),
            // Off the end of a line: continue in the base direction.
            Motion::Right | Motion::Left => {
                let forward = (motion == Motion::Right) != rtl;
                let line = if forward {
                    (r.line < last).then(|| r.line + 1)
                } else {
                    r.line.checked_sub(1)
                };
                match line {
                    None => r.caret,
                    Some(l) => {
                        let slot = if motion == Motion::Right {
                            0
                        } else {
                            self.visual[l].len()
                        };
                        self.at_slot(l, slot)
                    }
                }
            }
            Motion::Up | Motion::Down => {
                let x = goal_x.unwrap_or_else(|| self.slot_rect(r.line, r.slot).x);
                let caret = if motion == Motion::Up {
                    match r.line.checked_sub(1) {
                        Some(l) => self.hit_line(l, x),
                        None => Caret::downstream(0),
                    }
                } else if r.line < last {
                    self.hit_line(r.line + 1, x)
                } else {
                    Caret::upstream(self.text_len)
                };
                return (self.caret(caret).unwrap_or(caret), Some(x));
            }
            Motion::LineStart => Caret::downstream(self.lines[r.line].range.start),
            Motion::LineEnd => {
                let l = &self.lines[r.line];
                let end = match self.graphemes.iter().rfind(|g| g.line == r.line) {
                    Some(g) if g.newline => g.range.start,
                    _ => l.range.end,
                };
                Caret::upstream(end)
            }
            Motion::Start => Caret::downstream(0),
            Motion::End => Caret::upstream(self.text_len),
        };
        (self.caret(next).unwrap_or(next), None)
    }

    /// Highlight rectangles for the text range `range` (snapped to grapheme
    /// boundaries), one per run of visually adjacent selected graphemes on
    /// each line, from line top to bottom. A selected hard line break shows
    /// as a quarter-line-height box at the end of its line.
    pub fn selection_rects(&self, range: Range<usize>) -> Vec<Rect> {
        let (a, b) = (self.snap(range.start), self.snap(range.end));
        let mut out = Vec::new();
        if a >= b {
            return out;
        }
        let selected = |g: &Grapheme| g.range.start >= a && g.range.end <= b;
        for (li, l) in self.lines.iter().enumerate() {
            if l.range.end <= a || l.range.start >= b {
                continue;
            }
            let s = &self.slots[li];
            let mut open: Option<usize> = None;
            for (k, &i) in self.visual[li].iter().enumerate() {
                match (selected(&self.graphemes[i]), open) {
                    (true, None) => open = Some(k),
                    (false, Some(k0)) => {
                        out.push(Rect(s[k0], l.top, s[k] - s[k0], l.bottom - l.top));
                        open = None;
                    }
                    _ => {}
                }
            }
            if let Some(k0) = open {
                let k = self.visual[li].len();
                out.push(Rect(s[k0], l.top, s[k] - s[k0], l.bottom - l.top));
            }
            if let Some(g) = self
                .graphemes
                .iter()
                .find(|g| g.line == li && g.newline && selected(g))
            {
                let w = (l.bottom - l.top) * 0.25;
                let x = if self.base == Direction::Rtl {
                    g.x0 - w
                } else {
                    g.x0
                };
                out.push(Rect(x, l.top, w, l.bottom - l.top));
            }
        }
        out
    }

    /// The span colour of the text at `byte`.
    pub fn color_at(&self, byte: usize) -> Rgba {
        let i = self.colors.partition_point(|(r, _)| r.end <= byte);
        self.colors
            .get(i)
            .or(self.colors.last())
            .map_or([0, 0, 0, 255], |c| c.1)
    }

    /// Glyph runs placed at `origin` (the paragraph's top-left), merged
    /// while face, size and colour stay the same, so a painter sees one
    /// call per change of style.
    pub fn placed(&self, origin: Point) -> Vec<(PlacedRun, Rgba)> {
        let mut out: Vec<(PlacedRun, Rgba)> = Vec::new();
        for l in &self.lines {
            for run in &l.runs {
                for (i, g) in run.glyphs.iter().enumerate() {
                    let color = self.color_at(g.cluster);
                    let glyph = Glyph {
                        id: g.id,
                        baseline: Point(origin.0 + g.x, origin.1 + l.baseline + g.y),
                    };
                    let same = |(r, c): &(PlacedRun, Rgba)| {
                        r.font == run.font && r.size == run.size && *c == color
                    };
                    if !out.last().is_some_and(same) {
                        let (font, size) = (run.font, run.size);
                        out.push((
                            PlacedRun {
                                font,
                                size,
                                glyphs: Vec::new(),
                                source: GlyphText::default(),
                            },
                            color,
                        ));
                    }
                    if let Some((last, _)) = out.last_mut() {
                        last.glyphs.push(glyph);
                        last.source.push(run.source.cluster(i));
                    }
                }
            }
        }
        out
    }

    /// Draw the glyphs with their span colours, top-left at `origin`.
    pub fn draw(&self, painter: &mut dyn Painter, origin: Point) {
        for (run, color) in self.placed(origin) {
            run.draw(painter, color);
        }
    }

    /// Every distinct canonical caret, in text order (downstream before
    /// upstream at the same offset). For tests and acceptance checks.
    pub fn carets(&self) -> Vec<Caret> {
        let mut out: Vec<Caret> = Vec::new();
        let mut offsets: Vec<usize> = self.graphemes.iter().map(|g| g.range.start).collect();
        offsets.push(self.text_len);
        for o in offsets {
            for c in [Caret::downstream(o), Caret::upstream(o)] {
                if let Some(c) = self.caret(c) {
                    if !out.contains(&c) {
                        out.push(c);
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FontId;

    const W: f64 = 10.;

    /// A paragraph from a script: each `char` one 10-unit cluster.
    /// Uppercase letters and `#` are right-to-left. Lines are given as
    /// (byte range, visual order of byte offsets), so the test spells out
    /// the bidi reordering instead of computing it. `lig` lists byte ranges
    /// shaped as one cluster.
    fn para(text: &str, base: Direction, lines: &[&[usize]], lig: &[Range<usize>]) -> Paragraph {
        let mut out_lines = Vec::new();
        let mut clusters = Vec::new();
        for (li, order) in lines.iter().enumerate() {
            let top = li as f64 * 20.;
            let mut x = 0.;
            let mut i = 0;
            while i < order.len() {
                let b = order[i];
                let ch = text[b..].chars().next().unwrap();
                let rtl = ch.is_ascii_uppercase() || ch == '#';
                if let Some(r) = lig.iter().find(|r| r.contains(&b)) {
                    let n = r.len();
                    clusters.push(Cluster {
                        range: r.clone(),
                        line: li,
                        x0: x,
                        x1: x + W * n as f64,
                        rtl,
                    });
                    x += W * n as f64;
                    i += n;
                    continue;
                }
                let w = if ch == '\n' { 0. } else { W };
                clusters.push(Cluster {
                    range: b..b + ch.len_utf8(),
                    line: li,
                    x0: x,
                    x1: x + w,
                    rtl,
                });
                x += w;
                i += 1;
            }
            out_lines.push(ParagraphLine {
                top,
                bottom: top + 20.,
                baseline: top + 15.,
                left: 0.,
                width: x,
                ..ParagraphLine::default()
            });
        }
        Paragraph::new(
            text,
            base,
            out_lines,
            clusters,
            vec![(0..text.len(), [0, 0, 0, 255])],
        )
    }

    fn x(p: &Paragraph, c: Caret) -> f64 {
        p.caret_rect(c).unwrap().x
    }

    #[test]
    fn ltr_carets_round_trip_and_wrap_affinity() {
        // "ab cd" wrapped after the space: "ab " / "cd".
        let p = para("ab cd", Direction::Ltr, &[&[0, 1, 2], &[3, 4]], &[]);
        assert_eq!(p.lines[0].range, 0..3);
        assert_eq!(p.lines[1].range, 3..5);
        let up = p.caret_rect(Caret::upstream(3)).unwrap();
        let down = p.caret_rect(Caret::downstream(3)).unwrap();
        assert_eq!((up.line, up.x), (0, 30.), "upstream: end of the first line");
        assert_eq!(
            (down.line, down.x),
            (1, 0.),
            "downstream: start of the next"
        );
        assert_eq!(p.caret(Caret::upstream(0)), Some(Caret::downstream(0)));
        assert_eq!(p.caret(Caret::downstream(5)), Some(Caret::upstream(5)));
        assert_eq!(p.carets().len(), 7, "6 offsets, two positions at the wrap");
        for c in p.carets() {
            let r = p.caret_rect(c).unwrap();
            let back = p.hit(Point(r.x, (r.top + r.bottom) / 2.));
            assert_eq!(back, c, "round trip of {c:?}");
        }
        assert_eq!(p.caret(Caret::upstream(1)), Some(Caret::downstream(1)));
        // Past the right end of a wrapped line stays on it, upstream.
        assert_eq!(p.hit(Point(99., 5.)), Caret::upstream(3));
        assert_eq!(p.hit(Point(-5., 25.)), Caret::downstream(3));
        assert_eq!(
            p.hit(Point(14., 5.)),
            Caret::downstream(1),
            "left half of b"
        );
        assert_eq!(
            p.hit(Point(16., 5.)),
            Caret::downstream(2),
            "right half of b"
        );
        assert!(!p.is_boundary(9) && p.caret(Caret::downstream(9)).is_none());
    }

    #[test]
    fn bidi_boundaries_have_two_positions_and_movement_is_visual() {
        // Logical "ab CD ef" in a left-to-right paragraph: visual "ab DC ef".
        let p = para(
            "ab CD ef",
            Direction::Ltr,
            &[&[0, 1, 2, 4, 3, 5, 6, 7]],
            &[],
        );
        // Offset 3 (between the space and C): upstream is after the space
        // (x 30), downstream is C's leading (right) edge (x 50).
        assert_eq!(x(&p, Caret::upstream(3)), 30.);
        assert_eq!(x(&p, Caret::downstream(3)), 50.);
        // Offset 5 (between D and the space): upstream is D's trailing
        // (left) edge at 30, downstream the space's left edge at 50.
        assert_eq!(x(&p, Caret::upstream(5)), 30.);
        assert_eq!(x(&p, Caret::downstream(5)), 50.);
        for c in p.carets() {
            let r = p.caret_rect(c).unwrap();
            let back = p.hit(Point(r.x, 10.));
            assert_eq!(p.caret_rect(back), Some(r), "{c:?} -> {back:?}");
        }
        // Right from the start visits every visual slot once.
        let mut c = Caret::downstream(0);
        let mut xs = vec![x(&p, c)];
        loop {
            let (n, _) = p.move_caret(c, Motion::Right, None);
            if n == c {
                break;
            }
            c = n;
            xs.push(x(&p, c));
        }
        assert_eq!(xs, [0., 10., 20., 30., 40., 50., 60., 70., 80.]);
        assert_eq!(c, Caret::upstream(8));
        // And left goes back the same way.
        let mut back = vec![x(&p, c)];
        loop {
            let (n, _) = p.move_caret(c, Motion::Left, None);
            if n == c {
                break;
            }
            c = n;
            back.push(x(&p, c));
        }
        back.reverse();
        assert_eq!(back, xs);
        // Selecting logical 1..4 ("b C") covers b, the space and C, which
        // are not visually contiguous.
        assert_eq!(
            p.selection_rects(1..4),
            [Rect(10., 0., 20., 20.), Rect(40., 0., 10., 20.)]
        );
    }

    #[test]
    fn rtl_paragraph_ends_and_line_movement() {
        // RTL base "AB cd" / "EF": line 0 visual "cd BA" (cd LTR at left),
        // line 1 "FE".
        let p = para("AB cdEF", Direction::Rtl, &[&[3, 4, 2, 1, 0], &[6, 5]], &[]);
        assert_eq!(x(&p, Caret::downstream(0)), 50., "start is at the right");
        assert_eq!(x(&p, Caret::upstream(7)), 0.);
        // Left from the start moves logically forward.
        let (c, _) = p.move_caret(Caret::downstream(0), Motion::Left, None);
        assert_eq!(c, Caret::downstream(1), "after A, before B: one place");
        // Left at the left end of line 0 continues at the right end of line 1.
        let (end0, _) = p.move_caret(Caret::downstream(0), Motion::LineEnd, None);
        assert_eq!(end0, Caret::upstream(5));
        let left_end = p.hit(Point(-1., 5.));
        assert_eq!(x(&p, left_end), 0.);
        let (c, _) = p.move_caret(left_end, Motion::Left, None);
        assert_eq!(p.caret_rect(c).unwrap().line, 1);
        assert_eq!(x(&p, c), 20.);
        let (home, _) = p.move_caret(c, Motion::LineStart, None);
        assert_eq!(home, Caret::downstream(5));
        assert_eq!(x(&p, home), 20.);
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn ligatures_split_and_combining_marks_stay_whole() {
        // "office": 'ffi' is one 30-unit cluster; e + U+0301 is one grapheme.
        let text = "office\u{301}";
        let p = para(text, Direction::Ltr, &[&[0, 1, 2, 3, 4, 5, 6]], &[1..4]);
        assert!(
            p.is_boundary(2) && p.is_boundary(3),
            "carets inside the ligature"
        );
        assert_eq!(x(&p, Caret::downstream(2)), 20.);
        assert_eq!(x(&p, Caret::downstream(3)), 30.);
        assert!(!p.is_boundary(6), "not between e and its mark");
        assert_eq!(p.snap(7), 5);
        let (c, _) = p.move_caret(Caret::downstream(5), Motion::Right, None);
        assert_eq!(c, Caret::upstream(text.len()));
        assert_eq!(p.selection_rects(2..3), [Rect(20., 0., 10., 20.)]);
    }

    #[test]
    fn hard_breaks_empty_lines_and_vertical_goal() {
        let p = para(
            "abcd\n\nab",
            Direction::Ltr,
            &[&[0, 1, 2, 3, 4], &[5], &[6, 7]],
            &[],
        );
        assert_eq!(p.lines[1].range, 5..6);
        // After a hard break the caret is downstream on the new line.
        assert_eq!(p.caret(Caret::upstream(5)), Some(Caret::downstream(5)));
        assert_eq!(p.caret_rect(Caret::downstream(5)).unwrap().line, 1);
        assert_eq!(p.caret_rect(Caret::downstream(4)).unwrap().x, 40.);
        let (end, _) = p.move_caret(Caret::downstream(1), Motion::LineEnd, None);
        assert_eq!(end, Caret::downstream(4), "before the break: one place");
        let (r, _) = p.move_caret(end, Motion::Right, None);
        assert_eq!(r, Caret::downstream(5), "right from a line end: next line");
        // Down keeps the goal x across the short empty line.
        let start = Caret::upstream(3);
        let (c1, goal) = p.move_caret(start, Motion::Down, None);
        assert_eq!((c1, goal), (Caret::downstream(5), Some(30.)));
        let (c2, _) = p.move_caret(c1, Motion::Down, goal);
        assert_eq!(c2, Caret::upstream(8));
        let (c3, _) = p.move_caret(c2, Motion::Down, None);
        assert_eq!(c3, Caret::upstream(8));
        let (c4, _) = p.move_caret(Caret::downstream(2), Motion::Up, None);
        assert_eq!(c4, Caret::downstream(0));
        // A selected break shows on its line.
        assert_eq!(
            p.selection_rects(4..6),
            [Rect(40., 0., 5., 20.), Rect(0., 20., 5., 20.)]
        );
        for c in p.carets() {
            let r = p.caret_rect(c).unwrap();
            assert_eq!(
                p.caret_rect(p.hit(Point(r.x, r.top + 1.))),
                Some(r),
                "{c:?}"
            );
        }
    }

    #[test]
    fn spans_must_tile_the_text() {
        let st = TextStyle {
            fonts: &[FontId(0)],
            size: 10.,
        };
        let span = |r: Range<usize>| TextSpan {
            range: r,
            style: st,
            color: [0; 4],
        };
        assert!(validate_spans("abc", &[span(0..1), span(1..3)], 10.).is_ok());
        assert!(validate_spans("abc", &[span(0..1)], 10.).is_err());
        assert!(validate_spans("abc", &[span(0..2), span(1..3)], 10.).is_err());
        assert!(validate_spans("é", &[span(0..1), span(1..2)], 10.).is_err());
        assert!(validate_spans("", &[], 10.).is_ok());
    }
}
