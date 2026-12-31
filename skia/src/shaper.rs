//! [TextMeasure] over SkParagraph. This module only converts SkParagraph's
//! results into the portable types; shaping, kerning and line breaking are
//! SkParagraph's (HarfBuzz and ICU).

use crate::FontBook;
use skia_safe::textlayout::{
    Paragraph as SkParagraph, ParagraphBuilder, ParagraphStyle, TextDirection,
    TextStyle as SkTextStyle,
};
use stavro_graphics::{
    validate_spans, Cluster, Direction, FontId, FontSetId, GlyphId, GlyphMetrics, GlyphText,
    LaidOutLine, Paragraph, ParagraphLine, ShapedGlyph, ShapedRun, TextError, TextLayout,
    TextMeasure, TextSpan, TextStyle, WordBreak,
};

impl FontBook {
    /// SkParagraph text style for a portable style: the faces' private
    /// family names in fallback order and the size.
    fn sk_style(&self, style: TextStyle<'_>) -> Result<SkTextStyle, TextError> {
        let mut families = Vec::new();
        for id in style.fonts {
            families.push(
                self.face(*id)
                    .ok_or(TextError::UnknownFont(*id))?
                    .alias
                    .as_str(),
            );
        }
        let mut ts = SkTextStyle::new();
        ts.set_font_families(&families);
        ts.set_font_size(style.size as f32);
        Ok(ts)
    }
}

/// Convert one visited run; `None` (with `error` set) on a missing glyph.
fn shaped_glyphs(
    text: &str,
    info: &skia_safe::textlayout::paragraph::VisitorInfo,
    baseline: f64,
    error: &mut Option<TextError>,
) -> Option<Vec<ShapedGlyph>> {
    let origin = info.origin();
    let starts = info.utf8_starts();
    let mut glyphs = Vec::with_capacity(info.count());
    for (i, (&id, pos)) in info.glyphs().iter().zip(info.positions()).enumerate() {
        let cluster = starts[i] as usize;
        if id == 0 {
            let ch = text[cluster..].chars().next().unwrap_or('\u{FFFD}');
            if !ch.is_control() {
                *error = Some(TextError::MissingGlyph { ch, byte: cluster });
                return None;
            }
            continue;
        }
        glyphs.push(ShapedGlyph {
            id,
            x: f64::from(origin.x + pos.x),
            y: f64::from(origin.y + pos.y) - baseline,
            cluster,
        });
    }
    Some(glyphs)
}

/// A space that [keep_words] turned into a line break: its byte offset and
/// its own width.
type Broken = (usize, f64);

/// Lay `text` out at `width` so no line ends inside a word that would fit on
/// the next one. SkParagraph has no such policy (ICU breaks between any two
/// Hangul syllables), so where a line ends inside a word, the space before
/// that word becomes a line break and the text is laid out again. Offsets do
/// not move: both are one byte. Returns the paragraph, the text it was built
/// from and the spaces replaced.
fn keep_words(
    text: &str,
    width: f32,
    words: WordBreak,
    build: impl Fn(&str) -> Result<SkParagraph, TextError>,
) -> Result<(SkParagraph, String, Vec<Broken>), TextError> {
    let mut shown = text.to_owned();
    let mut broken = Vec::new();
    let mut from = 0;
    loop {
        let mut p = build(&shown)?;
        p.layout(width);
        let next = if words == WordBreak::KeepAll {
            word_splits(&shown, &p, from)
        } else {
            None
        };
        let Some(space) = next else {
            return Ok((p, shown, broken));
        };
        let w = p
            .get_glyph_cluster_at(space)
            .map_or(0., |c| f64::from(c.bounds.right - c.bounds.left));
        broken.push((space, w));
        shown.replace_range(space..space + 1, "\n");
        from = space + 1;
    }
}

/// The space to break at instead of the first line end, at or after `from`,
/// that falls between two letters. A word that starts its line has none: it
/// is wider than the line and stays broken.
fn word_splits(text: &str, p: &SkParagraph, from: usize) -> Option<usize> {
    let mut start = from;
    let mut line = p.get_line_number_at(from)?;
    // The first byte of each following line.
    let ends = (from..text.len()).filter(|i| text.is_char_boundary(*i));
    for at in ends {
        let Some(n) = p.get_line_number_at(at) else {
            continue;
        };
        if n <= line {
            continue;
        }
        let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        if letter(text[..at].chars().next_back()) && letter(text[at..].chars().next()) {
            if let Some(s) = text[start..at].rfind([' ', '\n']) {
                if text.as_bytes()[start + s] == b' ' && !text[start..start + s].trim().is_empty() {
                    return Some(start + s);
                }
            }
        }
        (line, start) = (n, at);
    }
    None
}

/// Give every run of a layout the text its glyphs spell.
fn say_source(text: &str, mut runs: Vec<&mut ShapedRun>) {
    let mut clusters: Vec<usize> = runs
        .iter()
        .flat_map(|r| r.glyphs.iter().map(|g| g.cluster))
        .collect();
    clusters.sort_unstable();
    clusters.dedup();
    for run in &mut runs {
        run.source = GlyphText::of(text, &run.glyphs, &clusters);
    }
}

/// The direction the shaper gave a run; it never mixes two.
fn direction_of(run: &ShapedRun, paragraph: &SkParagraph) -> Direction {
    let first = run.glyphs.first();
    match first.and_then(|g| paragraph.get_glyph_cluster_at(g.cluster)) {
        Some(c) if c.position == TextDirection::RTL => Direction::Rtl,
        _ => Direction::Ltr,
    }
}

/// The same, from the clusters of the text, in text order.
fn direction_in(run: &ShapedRun, clusters: &[Cluster]) -> Direction {
    let holding = |at: usize| clusters.get(clusters.partition_point(|c| c.range.end <= at));
    match run.glyphs.first().and_then(|g| holding(g.cluster)) {
        Some(c) if c.rtl => Direction::Rtl,
        _ => Direction::Ltr,
    }
}

/// Move everything in a paragraph sideways.
fn shift(lines: &mut [ParagraphLine], clusters: &mut [Cluster], by: f64) {
    for line in lines {
        line.left += by;
        for g in line.runs.iter_mut().flat_map(|r| &mut r.glyphs) {
            g.x += by;
        }
    }
    for c in clusters {
        c.x0 += by;
        c.x1 += by;
    }
}

/// Positions closer than this (logical units) are one breakpoint.
const SAME_X: f64 = 0.004;

/// Rebuild every x of a paragraph from whole font units, so every target
/// reports the same numbers.
///
/// SkParagraph positions glyphs in `f32`, and the prebuilt Skia libraries
/// for each OS do not agree in the last bits: on Windows each advance came
/// out 3e-5 to 6e-5 units away from Linux and the error grew along the line
/// (1.7e-3 units at its end). The true advance (and kerning or mark offset)
/// of a glyph in an unhinted face is a whole number of font units scaled by
/// `size / units_per_em`, and both OSes land within 0.007 units of it. So
/// per line the distinct glyph and cluster edges are sorted, each gap
/// between neighbours is rounded to whole units of the font of the glyph
/// that starts it, and the edges are summed again in `f64` from an anchor
/// (the start edge of the base direction: 0, or the right edge for a
/// right-to-left base, snapped to 1/1024). Same integers, same order, same
/// sums: the result is bit-identical on every IEEE target. Edges move by
/// well under 0.01 units; line breaks and glyphs are SkParagraph's.
fn snap_to_font_units(
    lines: &mut [ParagraphLine],
    clusters: &mut [Cluster],
    base: Direction,
    upem: impl Fn(FontId) -> Option<f64>,
) {
    for (index, line) in lines.iter_mut().enumerate() {
        // (x, units per logical unit of the glyph starting there)
        let mut starts: Vec<(f64, Option<f64>)> = Vec::new();
        for run in &line.runs {
            let scale = upem(run.font).map(|u| u / run.size);
            for g in &run.glyphs {
                starts.push((g.x, scale));
            }
        }
        let mut edges: Vec<f64> = starts.iter().map(|(x, _)| *x).collect();
        edges.push(line.left);
        edges.push(line.left + line.width);
        for c in clusters.iter().filter(|c| c.line == index) {
            edges.push(c.x0);
            edges.push(c.x1);
        }
        edges.retain(|x| x.is_finite());
        edges.sort_by(f64::total_cmp);
        edges.dedup_by(|b, a| (*b - *a).abs() < SAME_X);
        if edges.len() < 2 || starts.is_empty() {
            continue;
        }
        // Units per logical unit for the gap after each edge: the glyph
        // starting there, else the glyph whose advance spans it.
        starts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let fallback = starts.iter().find_map(|s| s.1);
        let Some(fallback) = fallback else { continue };
        let scale_at = |x: f64| -> f64 {
            starts
                .iter()
                .rev()
                .find(|(sx, s)| *sx < x + SAME_X && s.is_some())
                .and_then(|(_, s)| *s)
                .unwrap_or(fallback)
        };
        let units: Vec<f64> = edges
            .windows(2)
            .map(|w| {
                let k = scale_at(w[0]);
                ((w[1] - w[0]) * k).round() / k
            })
            .collect();
        let anchor_old = match base {
            Direction::Ltr => line.left,
            Direction::Rtl => line.left + line.width,
        };
        let a = nearest(&edges, anchor_old);
        let mut new = vec![0.; edges.len()];
        new[a] = (anchor_old * 1024.).round() / 1024.;
        for j in a + 1..edges.len() {
            new[j] = new[j - 1] + units[j - 1];
        }
        for j in (0..a).rev() {
            new[j] = new[j + 1] - units[j];
        }
        let map = |x: f64| new[nearest(&edges, x)];
        let right = map(line.left + line.width);
        line.left = map(line.left);
        line.width = right - line.left;
        for run in &mut line.runs {
            for g in &mut run.glyphs {
                g.x = map(g.x);
            }
        }
        for c in clusters.iter_mut().filter(|c| c.line == index) {
            c.x0 = map(c.x0);
            c.x1 = map(c.x1);
        }
    }
}

/// Index of the sorted edge nearest to `x`.
fn nearest(edges: &[f64], x: f64) -> usize {
    let i = edges.partition_point(|e| *e < x);
    match (i.checked_sub(1), edges.get(i)) {
        (Some(l), Some(r)) if (x - edges[l]).abs() <= (r - x).abs() => l,
        (Some(l), None) => l,
        _ => i.min(edges.len() - 1),
    }
}

impl TextMeasure for FontBook {
    fn font_set(&self) -> Option<FontSetId> {
        Some(self.id())
    }

    fn glyph_metrics(&self, font: FontId, size: f64, id: GlyphId) -> Option<GlyphMetrics> {
        self.metrics_of(font, size, id)
    }

    fn layout(
        &self,
        text: &str,
        style: TextStyle<'_>,
        max_width: f64,
    ) -> Result<TextLayout, TextError> {
        self.layout_with(text, style, max_width, WordBreak::Normal)
    }

    fn layout_with(
        &self,
        text: &str,
        style: TextStyle<'_>,
        max_width: f64,
        words: WordBreak,
    ) -> Result<TextLayout, TextError> {
        if style.fonts.is_empty()
            || !(style.size.is_finite() && style.size > 0.)
            || max_width.is_nan()
            || max_width <= 0.
        {
            return Err(TextError::InvalidStyle);
        }
        let ts = self.sk_style(style)?;
        let mut ps = ParagraphStyle::new();
        ps.set_text_style(&ts);
        ps.set_replace_tab_characters(true);
        // Keep fractional baselines and widths; positions must not depend on
        // pixel rounding so every host and the PDF get the same layout.
        ps.set_apply_rounding_hack(false);
        let width = if max_width.is_finite() {
            max_width as f32
        } else {
            f32::MAX
        };
        let (mut paragraph, shown, _) = keep_words(text, width, words, |text| {
            let mut builder = ParagraphBuilder::new(&ps, self.collection.clone());
            builder.push_style(&ts);
            builder.add_text(text);
            Ok(builder.build())
        })?;

        let metrics = paragraph.get_line_metrics();
        let mut lines: Vec<LaidOutLine> = metrics
            .iter()
            .map(|m| LaidOutLine {
                range: 0..0,
                baseline: m.baseline,
                ascent: m.ascent,
                descent: m.descent,
                width: m.width,
                runs: Vec::new(),
                fonts: Some(self.id()),
            })
            .collect();

        let mut error = None;
        paragraph.visit(|line, info| {
            let Some(info) = info else { return };
            if error.is_some() {
                return;
            }
            let Some(out) = lines.get_mut(line) else {
                return;
            };
            let Some(font) = self.id_of(&info.font().typeface()) else {
                error = Some(TextError::InvalidStyle);
                return;
            };
            if out.runs.is_empty() {
                // SkParagraph's painting baseline (what Paragraph::paint uses)
                // can differ slightly from LineMetrics::baseline; glyphs are
                // positioned relative to the painting one.
                out.baseline = f64::from(info.origin().y);
            }
            let Some(glyphs) = shaped_glyphs(&shown, info, out.baseline, &mut error) else {
                return;
            };
            let size = f64::from(info.font().size());
            out.runs.push(ShapedRun {
                font,
                size,
                glyphs,
                source: GlyphText::default(),
                direction: Direction::Ltr,
            });
        });
        if let Some(e) = error {
            return Err(e);
        }

        say_source(text, lines.iter_mut().flat_map(|l| &mut l.runs).collect());
        for run in lines.iter_mut().flat_map(|l| &mut l.runs) {
            run.direction = direction_of(run, &paragraph);
        }

        // Line byte ranges: each line runs from its first cluster to the next
        // line's first cluster (so trailing spaces and newlines stay with it).
        let firsts: Vec<Option<usize>> = lines
            .iter()
            .map(|l| {
                l.runs
                    .iter()
                    .flat_map(|r| &r.glyphs)
                    .map(|g| g.cluster)
                    .min()
            })
            .collect();
        let mut end = text.len();
        for (i, line) in lines.iter_mut().enumerate().rev() {
            let start = firsts[i].unwrap_or(end).min(end);
            line.range = if i == 0 { 0..end } else { start..end };
            end = start;
        }

        let width = lines.iter().map(|l| l.width).fold(0., f64::max);
        Ok(TextLayout {
            lines,
            width,
            height: f64::from(paragraph.height()),
        })
    }

    fn paragraph(
        &self,
        text: &str,
        spans: &[TextSpan<'_>],
        base: Direction,
        max_width: f64,
    ) -> Result<Paragraph, TextError> {
        self.paragraph_with(text, spans, base, max_width, WordBreak::Normal)
    }

    fn paragraph_with(
        &self,
        text: &str,
        spans: &[TextSpan<'_>],
        base: Direction,
        max_width: f64,
        words: WordBreak,
    ) -> Result<Paragraph, TextError> {
        validate_spans(text, spans, max_width)?;
        let first = match spans.first() {
            Some(s) => self.sk_style(s.style)?,
            None => SkTextStyle::new(),
        };
        let mut ps = ParagraphStyle::new();
        ps.set_text_style(&first);
        ps.set_replace_tab_characters(true);
        ps.set_apply_rounding_hack(false);
        ps.set_text_direction(match base {
            Direction::Ltr => TextDirection::LTR,
            Direction::Rtl => TextDirection::RTL,
        });
        // Infinite, or finite and beyond `f32`.
        let width = (max_width as f32).min(f32::MAX);
        let (mut paragraph, shown, broken) = keep_words(text, width, words, |text| {
            let mut builder = ParagraphBuilder::new(&ps, self.collection.clone());
            for span in spans {
                builder.push_style(&self.sk_style(span.style)?);
                builder.add_text(&text[span.range.clone()]);
                builder.pop();
            }
            Ok(builder.build())
        })?;
        // Right-to-left lines start at the right edge, so an unbounded one needs
        // an edge to start from: lay out again, just wide enough for every line.
        // `edge` is taken off all positions below, and lines start at 0.
        let edge = (width == f32::MAX && base == Direction::Rtl).then(|| {
            let edge = paragraph.max_intrinsic_width().ceil() + 1.;
            let lines = paragraph.line_number();
            paragraph.layout(edge);
            debug_assert_eq!(paragraph.line_number(), lines);
            f64::from(edge)
        });

        // Lines tile: each starts where the previous one ends.
        let mut top = 0.;
        let mut lines: Vec<ParagraphLine> = paragraph
            .get_line_metrics()
            .iter()
            .map(|m| {
                let line = ParagraphLine {
                    range: 0..0,
                    top,
                    bottom: top + m.height,
                    baseline: m.baseline,
                    ascent: m.ascent,
                    descent: m.descent,
                    left: m.left,
                    width: m.width,
                    runs: Vec::new(),
                    fonts: Some(self.id()),
                };
                top += m.height;
                line
            })
            .collect();
        let mut error = None;
        paragraph.visit(|line, info| {
            let Some(info) = info else { return };
            if error.is_some() {
                return;
            }
            let Some(out) = lines.get_mut(line) else {
                return;
            };
            let Some(font) = self.id_of(&info.font().typeface()) else {
                error = Some(TextError::InvalidStyle);
                return;
            };
            if out.runs.is_empty() {
                out.baseline = f64::from(info.origin().y);
            }
            let Some(glyphs) = shaped_glyphs(&shown, info, out.baseline, &mut error) else {
                return;
            };
            let size = f64::from(info.font().size());
            out.runs.push(ShapedRun {
                font,
                size,
                glyphs,
                source: GlyphText::default(),
                direction: Direction::Ltr,
            });
        });
        if let Some(e) = error {
            return Err(e);
        }

        say_source(text, lines.iter_mut().flat_map(|l| &mut l.runs).collect());

        let mut clusters = Vec::new();
        let mut i = 0;
        while i < text.len() {
            match paragraph.get_glyph_cluster_at(i) {
                Some(c) if c.text_range.end > i => {
                    let line = paragraph.get_line_number_at(i).unwrap_or(0);
                    clusters.push(Cluster {
                        range: c.text_range.start..c.text_range.end,
                        line,
                        x0: f64::from(c.bounds.left),
                        x1: f64::from(c.bounds.right),
                        rtl: c.position == TextDirection::RTL,
                    });
                    i = c.text_range.end;
                }
                _ => i += 1,
            }
        }
        // From the clusters just read: asking the paragraph once more for every
        // run ([direction_of]) made the layout of a full page measurably slower.
        for run in lines.iter_mut().flat_map(|l| &mut l.runs) {
            run.direction = direction_in(run, &clusters);
            debug_assert_eq!(run.direction, direction_of(run, &paragraph));
        }
        // A space that became a break hangs past the line's end edge, as a
        // trailing space does.
        for (at, w) in broken {
            clusters.retain(|c: &Cluster| c.range.start != at);
            let n = paragraph.get_line_number_at(at).unwrap_or(0);
            let Some(l) = lines.get(n) else { continue };
            let x0 = match base {
                Direction::Ltr => l.left + l.width,
                Direction::Rtl => l.left - w,
            };
            clusters.push(Cluster {
                range: at..at + 1,
                line: n,
                x0,
                x1: x0 + w,
                rtl: base == Direction::Rtl,
            });
        }
        if let Some(edge) = edge {
            shift(&mut lines, &mut clusters, -edge);
        }
        snap_to_font_units(&mut lines, &mut clusters, base, |id| {
            self.face(id)
                .and_then(|f| f.typeface.units_per_em())
                .filter(|u| *u > 0)
                .map(f64::from)
        });
        if edge.is_some() {
            // The paragraph is as wide as its widest line.
            let widest = lines.iter().map(|l| l.width).fold(0., f64::max);
            shift(&mut lines, &mut clusters, widest);
        }
        let colors = spans.iter().map(|s| (s.range.clone(), s.color)).collect();
        Ok(Paragraph::new(text, base, lines, clusters, colors))
    }
}
