//! [TextMeasure] over SkParagraph. This module only converts SkParagraph's
//! results into the portable types; shaping, kerning and line breaking are
//! SkParagraph's (HarfBuzz and ICU).

use crate::FontBook;
use skia_safe::textlayout::{
    ParagraphBuilder, ParagraphStyle, TextDirection, TextStyle as SkTextStyle,
};
use stavro_graphics::{
    validate_spans, Cluster, Direction, LaidOutLine, Paragraph, ParagraphLine, ShapedGlyph,
    ShapedRun, TextError, TextLayout, TextMeasure, TextSpan, TextStyle,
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

impl TextMeasure for FontBook {
    fn layout(
        &self,
        text: &str,
        style: TextStyle<'_>,
        max_width: f64,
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
        let mut builder = ParagraphBuilder::new(&ps, self.collection.clone());
        builder.push_style(&ts);
        builder.add_text(text);
        let mut paragraph = builder.build();
        let width = if max_width.is_finite() {
            max_width as f32
        } else {
            f32::MAX
        };
        paragraph.layout(width);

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
            let Some(glyphs) = shaped_glyphs(text, info, out.baseline, &mut error) else {
                return;
            };
            let size = f64::from(info.font().size());
            out.runs.push(ShapedRun { font, size, glyphs });
        });
        if let Some(e) = error {
            return Err(e);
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
        let mut builder = ParagraphBuilder::new(&ps, self.collection.clone());
        for span in spans {
            builder.push_style(&self.sk_style(span.style)?);
            builder.add_text(&text[span.range.clone()]);
            builder.pop();
        }
        let mut paragraph = builder.build();
        paragraph.layout(if max_width.is_finite() {
            max_width as f32
        } else {
            f32::MAX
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
                    left: m.left,
                    width: m.width,
                    runs: Vec::new(),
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
            let Some(glyphs) = shaped_glyphs(text, info, out.baseline, &mut error) else {
                return;
            };
            let size = f64::from(info.font().size());
            out.runs.push(ShapedRun { font, size, glyphs });
        });
        if let Some(e) = error {
            return Err(e);
        }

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
        let colors = spans.iter().map(|s| (s.range.clone(), s.color)).collect();
        Ok(Paragraph::new(text, base, lines, clusters, colors))
    }
}
