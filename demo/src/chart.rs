//! The fixture chart: a ChordPro song parsed by `chordsketch-chordpro`,
//! shaped and wrapped through the portable [TextMeasure], with chords
//! anchored to exact bytes of the lyric and one hand-placed two-note staff.
//! All geometry is in page units (logical points at 100%).

use crate::interact::Interaction;
use chordsketch_chordpro::ast::{CommentStyle, DirectiveKind, Line};
use stavro_graphics::{
    FontId, LaidOutLine, Painter, PlacedRun, Point, Rect, Reply, Rgba, StylusPhase, StylusSample,
    TextError, TextMeasure, TextStyle, View,
};
use std::time::Duration;

/// The bundled fixture, an original chart written for this project.
pub const FIXTURE: &str = include_str!("../../assets/fixture/chart.cho");

/// Named page widths in logical points.
pub const IPAD_PORTRAIT: (&str, f64) = ("ipad-portrait", 768.);
pub const MAC_WINDOW: (&str, f64) = ("mac-window", 1000.);
/// The width used on the Letter print sheet (so 125% still fits the sheet).
pub const PRINT: (&str, f64) = ("print", 440.);

const MARGIN: f64 = 20.;
const REFERENCE_SIZE: f64 = 16.;
const TITLE_SIZE: f64 = 24.;
const LABEL_SIZE: f64 = 12.;
const CHORD_SIZE: f64 = 12.;
const SUBTITLE_SIZE: f64 = 13.;
const PARAGRAPH_SIZE: f64 = 14.;
/// Room above each visual lyric line for its chords.
const CHORD_ROW: f64 = 12.;
/// SMuFL: the em is four staff spaces.
const STAFF_SPACE: f64 = 7.;
const STEM_LENGTH: f64 = 3.5;

const PAPER: [u8; 4] = [255, 253, 248, 255];
const INK: [u8; 4] = [32, 39, 47, 255];
const MUTED: [u8; 4] = [120, 104, 80, 255];
const CHORD: [u8; 4] = [24, 84, 160, 255];
const RULE: [u8; 4] = [147, 124, 92, 255];
const HIGHLIGHT: [u8; 3] = [228, 161, 47];
const PEN: [u8; 4] = [178, 34, 52, 255];
/// Stroke width in page units at zero and at full pressure.
const PEN_WIDTH: (f64, f64) = (0.5, 3.5);

#[derive(Debug)]
pub enum ChartError {
    Text(TextError),
    /// The ChordPro source did not parse.
    Parse(String),
    /// The SMuFL metadata lacked a value the staff needs.
    Metadata(String),
}

impl std::fmt::Display for ChartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChartError::Text(e) => write!(f, "text layout failed: {e}"),
            ChartError::Parse(e) => write!(f, "chart source does not parse: {e}"),
            ChartError::Metadata(e) => write!(f, "SMuFL metadata: {e}"),
        }
    }
}

impl std::error::Error for ChartError {}

impl From<TextError> for ChartError {
    fn from(e: TextError) -> Self {
        ChartError::Text(e)
    }
}

/// Everything the chart needs from the host, besides a [TextMeasure].
#[derive(Clone, Copy)]
pub struct ChartConfig<'a> {
    /// Text faces in fallback order (Latin first, then Hangul).
    pub text_fonts: &'a [FontId],
    /// Bold faces (Latin, then Hangul) for `{highlight}` paragraphs.
    pub bold_fonts: &'a [FontId],
    /// Italic faces for `{comment_italic}` paragraphs.
    pub italic_fonts: &'a [FontId],
    /// The SMuFL face used for noteheads.
    pub music_font: FontId,
    /// The face's SMuFL metadata JSON (anchors and engraving defaults).
    pub smufl_metadata: &'a str,
    /// Page width in logical points; content wraps to this minus margins.
    pub width: f64,
    /// Lyric size in logical points per em; chords, title, label, staff and
    /// spacing scale with it (16 is the reference size).
    pub lyric_size: f64,
}

impl ChartConfig<'static> {
    /// The bundled faces at `width` and `lyric_size`.
    pub fn bundled(width: f64, lyric_size: f64) -> Self {
        use stavro_graphics_skia::fonts::bundled;
        Self {
            text_fonts: &bundled::TEXT_FALLBACK,
            bold_fonts: &bundled::BOLD_FALLBACK,
            italic_fonts: &bundled::ITALIC_FALLBACK,
            music_font: bundled::MUSIC,
            smufl_metadata: bundled::BRAVURA_METADATA,
            width,
            lyric_size,
        }
    }
}

/// A selectable word. A word that wraps has one rect per visual line.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    /// Page-unit hit and highlight rectangles.
    pub rects: Vec<Rect>,
}

/// One chord and where it was placed, for tests and accessibility.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedChord {
    pub name: String,
    /// Index into [FixtureChart::lyric_lines].
    pub line: usize,
    /// Byte of the lyric text the chord precedes.
    pub byte: usize,
    /// Page position of the chord's origin.
    pub at: Point,
}

/// A lyric line as laid out: its text, its visual lines and their baselines.
#[derive(Debug, Clone, PartialEq)]
pub struct LyricLine {
    pub text: String,
    /// Baseline y in page units of each visual line.
    pub baselines: Vec<f64>,
}

/// What a piece of chart text is, for accessibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRole {
    Title,
    Subtitle,
    /// An italic or bold paragraph.
    Paragraph,
    Section,
    Chord,
    Lyric,
    /// The staff and its notes, described in words.
    Staff,
}

/// One piece of chart text and its page-unit bounds, in reading order. A
/// native host maps the bounds through [FixtureChart::transform] to build
/// VoiceOver (or UI Automation) elements. Each visual lyric line is one
/// element, preceded by the chords that sit over it.
#[derive(Debug, Clone, PartialEq)]
pub struct TextElement {
    pub role: TextRole,
    pub text: String,
    pub bounds: Rect,
}

/// One committed stylus sample in page units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InkPoint {
    pub at: Point,
    /// 0 through 1, as delivered by the host.
    pub pressure: f64,
}

/// Height of the swatch strip under the staff, in reference units.
const SWATCH_HEIGHT: f64 = 28.;

/// Plain geometry the roadmap's M0 asks the page to include: lines of
/// different widths, overlapping translucent rectangles and a clip whose
/// boundary cuts a thick line. All in page units.
#[derive(Debug, Clone, PartialEq)]
pub struct Swatches {
    /// Horizontal lines `(from, to, width)`, thinnest first.
    pub lines: Vec<(Point, Point, f64)>,
    /// Two overlapping rectangles, drawn in order, with their RGBA.
    pub rects: [(Rect, Rgba); 2],
    /// The clip rectangle and the thick line drawn through it.
    pub clip: Rect,
    pub clipped_line: (Point, Point, f64),
}

/// Widths of the line swatches in page units at the reference size.
pub const SWATCH_WIDTHS: [f64; 4] = [0.5, 1., 2., 4.];
const SWATCH_BLUE: Rgba = [24, 84, 160, 128];
const SWATCH_GREEN: Rgba = [40, 150, 90, 128];
const SWATCH_CLIPPED: Rgba = [32, 39, 47, 255];

impl Swatches {
    fn new(left: f64, top: f64, k: f64) -> Self {
        let lines = SWATCH_WIDTHS
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let y = top + (4. + 7. * i as f64) * k;
                (Point(left, y), Point(left + 100. * k, y), w * k)
            })
            .collect();
        let rx = left + 130. * k;
        let rects = [
            (Rect(rx, top, 44. * k, 24. * k), SWATCH_BLUE),
            (
                Rect(rx + 22. * k, top + 6. * k, 44. * k, 24. * k),
                SWATCH_GREEN,
            ),
        ];
        let cx = left + 230. * k;
        let clip = Rect(cx, top, 44. * k, 24. * k);
        let y = top + 12. * k;
        Self {
            lines,
            rects,
            clip,
            clipped_line: (Point(cx - 14. * k, y), Point(cx + 58. * k, y), 8. * k),
        }
    }

    fn draw(&self, p: &mut dyn Painter, ink: Rgba) {
        for (a, b, w) in &self.lines {
            p.line(*a, *b, *w, ink);
        }
        for (r, c) in &self.rects {
            p.fill(*r, *c);
        }
        p.save();
        p.clip(self.clip);
        let (a, b, w) = self.clipped_line;
        p.line(a, b, w, SWATCH_CLIPPED);
        p.restore();
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Staff {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub space: f64,
    pub line_thickness: f64,
    pub quarter: Note,
    pub half: Note,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub codepoint: char,
    /// Glyph origin on the page.
    pub origin: Point,
    pub stem: Rect,
}

pub struct FixtureChart {
    width: f64,
    height: f64,
    /// Scale relative to the 16-unit reference size.
    k: f64,
    title: Vec<PlacedRun>,
    subtitle: Vec<PlacedRun>,
    italic: Vec<PlacedRun>,
    bold: Vec<PlacedRun>,
    swatches: Swatches,
    labels: Vec<PlacedRun>,
    rule: (Point, Point),
    chords: Vec<PlacedRun>,
    lyrics: Vec<PlacedRun>,
    music: Vec<PlacedRun>,
    placed_chords: Vec<PlacedChord>,
    lyric_lines: Vec<LyricLine>,
    words: Vec<Word>,
    staff: Staff,
    text_elements: Vec<TextElement>,
    selected_word: Option<usize>,
    /// Finished strokes, then the open one while `inking`.
    ink: Vec<Vec<InkPoint>>,
    inking: bool,
    state: Interaction,
}

fn line_bounds(origin: Point, line: &LaidOutLine) -> Rect {
    Rect(
        origin.0,
        origin.1 - line.ascent,
        line.width,
        line.ascent + line.descent,
    )
}

struct Smufl {
    stem_thickness: f64,
    staff_line_thickness: f64,
    black_up_se: (f64, f64),
    half_down_nw: (f64, f64),
}

fn smufl(json: &str) -> Result<Smufl, ChartError> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| ChartError::Metadata(e.to_string()))?;
    let num = |p: &serde_json::Value, what: &str| {
        p.as_f64()
            .ok_or_else(|| ChartError::Metadata(format!("missing {what}")))
    };
    let anchor = |glyph: &str, name: &str| -> Result<(f64, f64), ChartError> {
        let a = &v["glyphsWithAnchors"][glyph][name];
        Ok((
            num(&a[0], &format!("{glyph}.{name}"))?,
            num(&a[1], &format!("{glyph}.{name}"))?,
        ))
    };
    Ok(Smufl {
        stem_thickness: num(&v["engravingDefaults"]["stemThickness"], "stemThickness")?,
        staff_line_thickness: num(
            &v["engravingDefaults"]["staffLineThickness"],
            "staffLineThickness",
        )?,
        black_up_se: anchor("noteheadBlack", "stemUpSE")?,
        half_down_nw: anchor("noteheadHalf", "stemDownNW")?,
    })
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '\'' || c == '’'
}

impl FixtureChart {
    /// Lay out the bundled fixture.
    pub fn new(config: &ChartConfig<'_>, measure: &dyn TextMeasure) -> Result<Self, ChartError> {
        Self::from_source(FIXTURE, config, measure)
    }

    pub fn from_source(
        source: &str,
        config: &ChartConfig<'_>,
        measure: &dyn TextMeasure,
    ) -> Result<Self, ChartError> {
        let song =
            chordsketch_chordpro::parse(source).map_err(|e| ChartError::Parse(e.to_string()))?;
        let metrics = smufl(config.smufl_metadata)?;
        if !(config.lyric_size.is_finite() && config.lyric_size > 0.) {
            return Err(TextError::InvalidStyle.into());
        }
        let k = config.lyric_size / REFERENCE_SIZE;
        let margin = MARGIN * k;
        let content = config.width - 2. * margin;
        let style = |size| TextStyle {
            fonts: config.text_fonts,
            size: size * k,
        };

        let mut chart = Self {
            width: config.width,
            height: 0.,
            k,
            title: Vec::new(),
            subtitle: Vec::new(),
            italic: Vec::new(),
            bold: Vec::new(),
            swatches: Swatches::new(0., 0., 1.),
            labels: Vec::new(),
            rule: (Point(0., 0.), Point(0., 0.)),
            chords: Vec::new(),
            lyrics: Vec::new(),
            music: Vec::new(),
            placed_chords: Vec::new(),
            lyric_lines: Vec::new(),
            words: Vec::new(),
            staff: Staff {
                left: 0.,
                right: 0.,
                top: 0.,
                space: STAFF_SPACE * k,
                line_thickness: 0.,
                quarter: Note {
                    codepoint: '\u{E0A4}',
                    origin: Point(0., 0.),
                    stem: Rect(0., 0., 0., 0.),
                },
                half: Note {
                    codepoint: '\u{E0A3}',
                    origin: Point(0., 0.),
                    stem: Rect(0., 0., 0., 0.),
                },
            },
            text_elements: Vec::new(),
            selected_word: None,
            ink: Vec::new(),
            inking: false,
            state: Interaction::new(),
        };

        let mut y = margin;
        if let Some(title) = &song.metadata.title {
            let l = measure.layout(title, style(TITLE_SIZE), content)?;
            for line in &l.lines {
                let at = Point(margin, y + line.baseline);
                line.place_into(at, &mut chart.title);
                chart.text_elements.push(TextElement {
                    role: TextRole::Title,
                    text: title[line.range.clone()].trim_end().to_owned(),
                    bounds: line_bounds(at, line),
                });
            }
            y += l.height + 2. * k;
            for sub in &song.metadata.subtitles {
                let l = measure.layout(sub, style(SUBTITLE_SIZE), content)?;
                for line in &l.lines {
                    let at = Point(margin, y + line.baseline);
                    line.place_into(at, &mut chart.subtitle);
                    chart.text_elements.push(TextElement {
                        role: TextRole::Subtitle,
                        text: sub[line.range.clone()].trim_end().to_owned(),
                        bounds: line_bounds(at, line),
                    });
                }
                y += l.height + 2. * k;
            }
            y += 4. * k;
            chart.rule = (Point(margin, y), Point(margin + content, y));
            y += 8. * k;
        }

        for line in &song.lines {
            match line {
                Line::Directive(d) if d.kind.section_label().is_some() => {
                    if let Some(h) = d.section_heading() {
                        let text = h.value.unwrap_or_else(|| h.label.to_string());
                        let l = measure.layout(&text, style(LABEL_SIZE), content)?;
                        y += 6. * k;
                        for line in &l.lines {
                            let at = Point(margin, y + line.baseline);
                            line.place_into(at, &mut chart.labels);
                            chart.text_elements.push(TextElement {
                                role: TextRole::Section,
                                text: text[line.range.clone()].trim_end().to_owned(),
                                bounds: line_bounds(at, line),
                            });
                        }
                        y += l.height + 2. * k;
                    }
                }
                Line::Comment(kind @ (CommentStyle::Italic | CommentStyle::Highlight), text) => {
                    let bold = *kind == CommentStyle::Highlight;
                    let fonts = if bold {
                        config.bold_fonts
                    } else {
                        config.italic_fonts
                    };
                    y = chart.lay_paragraph(text, fonts, bold, measure, content, y)?;
                }
                Line::Lyrics(ll) => {
                    y = chart.lay_lyrics(
                        ll,
                        measure,
                        &style(REFERENCE_SIZE),
                        &style(CHORD_SIZE),
                        content,
                        y,
                    )?;
                }
                Line::Directive(d)
                    if d.kind == DirectiveKind::EndOfVerse
                        || d.kind == DirectiveKind::EndOfChorus =>
                {
                    y += 6. * k;
                }
                _ => {}
            }
        }

        y += 16. * k;
        chart.lay_staff(&metrics, config, measure, margin, content, y + 2. * k)?;
        let below = chart.staff.top + 4. * chart.staff.space + 10. * k;
        chart.swatches = Swatches::new(margin, below, k);
        chart.height = below + SWATCH_HEIGHT * k + margin;
        Ok(chart)
    }

    /// A styled paragraph (bold or italic) wrapped to the content width.
    fn lay_paragraph(
        &mut self,
        text: &str,
        fonts: &[FontId],
        bold: bool,
        measure: &dyn TextMeasure,
        content: f64,
        y: f64,
    ) -> Result<f64, ChartError> {
        let y = y + 3. * self.k;
        let style = TextStyle {
            fonts,
            size: PARAGRAPH_SIZE * self.k,
        };
        let l = measure.layout(text, style, content)?;
        let mut runs = Vec::new();
        for line in &l.lines {
            let at = Point(self.margin(), y + line.baseline);
            line.place_into(at, &mut runs);
            self.text_elements.push(TextElement {
                role: TextRole::Paragraph,
                text: text[line.range.clone()].trim_end().to_owned(),
                bounds: line_bounds(at, line),
            });
        }
        if bold {
            self.bold.extend(runs);
        } else {
            self.italic.extend(runs);
        }
        Ok(y + l.height + 3. * self.k)
    }

    fn lay_lyrics(
        &mut self,
        line: &chordsketch_chordpro::ast::LyricsLine,
        measure: &dyn TextMeasure,
        lyric: &TextStyle<'_>,
        chord: &TextStyle<'_>,
        content: f64,
        y: f64,
    ) -> Result<f64, ChartError> {
        let text = line.text();
        // Byte offset of each chord within the joined lyric text.
        let mut anchors = Vec::new();
        let mut at = 0;
        for seg in &line.segments {
            if let Some(c) = &seg.chord {
                anchors.push((c.display.clone().unwrap_or_else(|| c.name.clone()), at));
            }
            at += seg.text.len();
        }
        let layout = measure.layout(&text, *lyric, content)?;
        if layout.lines.is_empty() {
            return Err(TextError::InvalidStyle.into());
        }
        let top = y;
        // Visual line j sits j chord rows lower; its chord row is above it.
        let baseline =
            |j: usize| top + CHORD_ROW * self.k * (j as f64 + 1.) + layout.lines[j].baseline;
        let mut baselines = Vec::new();
        for (j, vl) in layout.lines.iter().enumerate() {
            let b = baseline(j);
            baselines.push(b);
            vl.place_into(Point(self.margin(), b), &mut self.lyrics);
        }
        let li = self.lyric_lines.len();
        let mut chord_elements: Vec<Vec<TextElement>> = vec![Vec::new(); layout.lines.len()];
        for (name, byte) in anchors {
            let vl = layout.line_at(byte).ok_or(TextError::InvalidStyle)?;
            let j = layout
                .lines
                .iter()
                .position(|l| std::ptr::eq(l, vl))
                .ok_or(TextError::InvalidStyle)?;
            let origin = Point(
                self.margin() + vl.x_at(byte),
                baselines[j] - vl.ascent + self.k,
            );
            let shaped = measure.layout(&name, *chord, f64::INFINITY)?;
            for l in &shaped.lines {
                l.place_into(origin, &mut self.chords);
                chord_elements[j].push(TextElement {
                    role: TextRole::Chord,
                    text: name.clone(),
                    bounds: line_bounds(origin, l),
                });
            }
            self.placed_chords.push(PlacedChord {
                name,
                line: li,
                byte,
                at: origin,
            });
        }

        for (j, (vl, chords)) in layout.lines.iter().zip(chord_elements).enumerate() {
            self.text_elements.extend(chords);
            self.text_elements.push(TextElement {
                role: TextRole::Lyric,
                text: text[vl.range.clone()].trim_end().to_owned(),
                bounds: line_bounds(Point(self.margin(), baselines[j]), vl),
            });
        }

        // Words: runs of letters and digits, one rect per visual line.
        let mut start = None;
        for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
            match (is_word_char(c), start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    start = None;
                    let mut rects = Vec::new();
                    for (j, vl) in layout.lines.iter().enumerate() {
                        let (a, b) = (s.max(vl.range.start), i.min(vl.range.end));
                        if a < b {
                            let x0 = vl.x_at(a);
                            let x1 = vl.x_at(b).max(x0);
                            rects.push(Rect(
                                self.margin() + x0,
                                baselines[j] - vl.ascent,
                                x1 - x0,
                                vl.ascent + vl.descent,
                            ));
                        }
                    }
                    self.words.push(Word {
                        text: text[s..i].to_owned(),
                        rects,
                    });
                }
                _ => {}
            }
        }
        let end = *baselines.last().unwrap() + layout.lines.last().unwrap().descent;
        self.lyric_lines.push(LyricLine { text, baselines });
        Ok(end + 3. * self.k)
    }

    fn lay_staff(
        &mut self,
        m: &Smufl,
        config: &ChartConfig<'_>,
        measure: &dyn TextMeasure,
        left: f64,
        content: f64,
        top: f64,
    ) -> Result<(), ChartError> {
        let s = STAFF_SPACE * self.k;
        let music = TextStyle {
            fonts: &[config.music_font],
            size: 4. * s,
        };
        let thickness = m.stem_thickness * s;
        // Heads sit on the bottom space and the top space (M0.md step 2).
        let q = Point(left + 96., top + 3.5 * s);
        let h = Point(left + 216., top + 0.5 * s);
        let up = Rect(
            q.0 + m.black_up_se.0 * s - thickness,
            q.1 - m.black_up_se.1 * s - STEM_LENGTH * s,
            thickness,
            STEM_LENGTH * s,
        );
        let down = Rect(
            h.0 + m.half_down_nw.0 * s,
            h.1 - m.half_down_nw.1 * s,
            thickness,
            STEM_LENGTH * s,
        );
        for (ch, at) in [('\u{E0A4}', q), ('\u{E0A3}', h)] {
            let l = measure.layout(&ch.to_string(), music, f64::INFINITY)?;
            for line in &l.lines {
                line.place_into(at, &mut self.music);
            }
        }
        self.staff = Staff {
            left,
            right: left + content,
            top,
            space: s,
            line_thickness: m.staff_line_thickness * s,
            quarter: Note {
                codepoint: '\u{E0A4}',
                origin: q,
                stem: up,
            },
            half: Note {
                codepoint: '\u{E0A3}',
                origin: h,
                stem: down,
            },
        };
        self.text_elements.push(TextElement {
            role: TextRole::Staff,
            text: "Staff: a quarter note, then a half note".to_owned(),
            bounds: Rect(left, top - 2. * s, content, 8. * s),
        });
        Ok(())
    }

    /// The printed bounds `(x, y, w, h)` in sheet points of the upper (100%)
    /// and lower (125%) samples.
    pub fn print_regions(&self) -> Result<[(f64, f64, f64, f64); 2], String> {
        let [(u, us), (l, ls)] = print_placements(self.width, self.height)?;
        Ok([
            (u.0, u.1, self.width * us, self.height * us),
            (l.0, l.1, self.width * ls, self.height * ls),
        ])
    }

    /// Lay the chart out again for a new page width (or lyric size),
    /// keeping zoom, pan, selection and ink. Word indices do not depend on
    /// wrapping, so the selected word stays selected.
    pub fn rewrap(
        &mut self,
        config: &ChartConfig<'_>,
        measure: &dyn TextMeasure,
    ) -> Result<(), ChartError> {
        self.rewrap_source(FIXTURE, config, measure)
    }

    pub fn rewrap_source(
        &mut self,
        source: &str,
        config: &ChartConfig<'_>,
        measure: &dyn TextMeasure,
    ) -> Result<(), ChartError> {
        let mut next = Self::from_source(source, config, measure)?;
        if next.words.len() != self.words.len() {
            self.selected_word = None;
        }
        next.selected_word = self.selected_word;
        next.ink = std::mem::take(&mut self.ink);
        next.inking = self.inking;
        next.state = std::mem::replace(&mut self.state, Interaction::new());
        *self = next;
        Ok(())
    }

    /// Chart text in reading order with page-unit bounds (see [TextElement]).
    pub fn text_elements(&self) -> &[TextElement] {
        &self.text_elements
    }

    /// Stylus strokes received so far, in page units.
    pub fn ink(&self) -> &[Vec<InkPoint>] {
        &self.ink
    }

    /// Left page margin; text and staff start here.
    pub fn margin(&self) -> f64 {
        MARGIN * self.k
    }

    pub fn page_size(&self) -> (f64, f64) {
        (self.width, self.height)
    }
    pub fn words(&self) -> &[Word] {
        &self.words
    }
    pub fn chords(&self) -> &[PlacedChord] {
        &self.placed_chords
    }
    pub fn lyric_lines(&self) -> &[LyricLine] {
        &self.lyric_lines
    }
    pub fn swatches(&self) -> &Swatches {
        &self.swatches
    }
    pub fn staff(&self) -> &Staff {
        &self.staff
    }
    pub fn transform(&self) -> stavro_graphics::Transform {
        self.state.transform
    }
    pub fn selected_word(&self) -> Option<&Word> {
        self.selected_word
            .filter(|_| self.state.selected)
            .map(|i| &self.words[i])
    }
    /// True while the fade runs and the host should keep asking for frames.
    pub fn animating(&self) -> bool {
        self.state.animating()
    }

    fn word_at(&self, page: Point) -> Option<usize> {
        self.words
            .iter()
            .position(|w| w.rects.iter().any(|r| r.contains(page)))
    }

    /// Draw the two Letter-sheet samples through the normal View path:
    /// 100% with nothing selected, then 125% with `word` selected through a
    /// real click and a frame after the fade has finished.
    pub fn render_print_sheet(
        mut self,
        word: &str,
        painter: &mut dyn Painter,
    ) -> Result<(), String> {
        let target = self
            .words
            .iter()
            .find(|w| w.text == word)
            .and_then(|w| w.rects.first().copied())
            .ok_or_else(|| format!("print word {word:?} is not in the chart"))?;
        let [(upper, _), (lower, scale)] = print_placements(self.width, self.height)?;
        self.state.transform = stavro_graphics::Transform {
            offset: Point(upper.0, upper.1),
            scale: 1.,
        };
        View::render(&self, painter);
        self.state.transform = stavro_graphics::Transform {
            offset: Point(lower.0, lower.1),
            scale,
        };
        let click = self
            .state
            .transform
            .to_view(Point(target.0 + target.2 / 2., target.1 + target.3 / 2.));
        let t0 = Duration::from_secs(1);
        let reply = self.on_click(click, t0);
        if !reply.handled {
            return Err("click on the print word was not handled".into());
        }
        self.on_frame(t0 + Duration::from_millis(200));
        if self.animating() {
            return Err("fade did not finish".into());
        }
        View::render(&self, painter);
        Ok(())
    }
}

/// Lyric size used on the Letter print sheet.
pub const PRINT_LYRIC_SIZE: f64 = 10.;
/// Letter portrait in points.
pub const SHEET: (f64, f64) = (612., 792.);
const SHEET_MARGIN: f64 = 12.;
const SHEET_TOP: f64 = 18.;
const SAMPLE_GAP: f64 = 12.;

/// Page origin on the sheet, and scale.
pub type Placement = ((f64, f64), f64);

/// Where the two print samples go on the Letter sheet: `(origin, scale)` of
/// the upper (100%) and lower (125%) sample for a page `width` x `height`.
/// Each is centred horizontally; the upper sits 18 pt from the top and the
/// lower follows it after a 12 pt gap. Fails if the lower would cross the
/// bottom margin.
pub fn print_placements(width: f64, height: f64) -> Result<[Placement; 2], String> {
    let upper = ((((SHEET.0 - width) / 2.).max(0.), SHEET_TOP), 1.);
    let lower_y = SHEET_TOP + height + SAMPLE_GAP;
    let lower = ((((SHEET.0 - 1.25 * width) / 2.), lower_y), 1.25);
    if lower.0 .0 < SHEET_MARGIN * 0.5 || lower_y + 1.25 * height > SHEET.1 - SHEET_MARGIN {
        return Err(format!(
            "a {width} x {height} chart does not fit twice on a Letter sheet"
        ));
    }
    Ok([upper, lower])
}

impl View for FixtureChart {
    fn render(&self, p: &mut dyn Painter) {
        p.save();
        p.transform(self.state.transform);
        p.fill(Rect(0., 0., self.width, self.height), PAPER);
        p.save();
        p.clip(Rect(
            self.margin(),
            self.rule.0 .1 - 4.,
            self.width - 2. * self.margin(),
            8.,
        ));
        p.line(self.rule.0, self.rule.1, 1., RULE);
        p.restore();
        if let (Some(i), true) = (self.selected_word, self.state.opacity > 0.) {
            let [r, g, b] = HIGHLIGHT;
            let a = (96. * self.state.opacity).round() as u8;
            for rect in &self.words[i].rects {
                p.fill(*rect, [r, g, b, a]);
            }
        }
        for run in &self.title {
            run.draw(p, INK);
        }
        for run in &self.subtitle {
            run.draw(p, MUTED);
        }
        for run in &self.italic {
            run.draw(p, INK);
        }
        for run in &self.bold {
            run.draw(p, INK);
        }
        for run in &self.labels {
            run.draw(p, MUTED);
        }
        for run in &self.chords {
            run.draw(p, CHORD);
        }
        for run in &self.lyrics {
            run.draw(p, INK);
        }
        let s = &self.staff;
        for i in 0..5u8 {
            let y = s.top + s.space * f64::from(i);
            p.line(Point(s.left, y), Point(s.right, y), s.line_thickness, INK);
        }
        for run in &self.music {
            run.draw(p, INK);
        }
        p.fill(s.quarter.stem, INK);
        p.fill(s.half.stem, INK);
        self.swatches.draw(p, INK);
        for stroke in &self.ink {
            for pair in stroke.windows(2) {
                let pressure = (pair[0].pressure + pair[1].pressure) / 2.;
                let width = PEN_WIDTH.0 + (PEN_WIDTH.1 - PEN_WIDTH.0) * pressure;
                p.line(pair[0].at, pair[1].at, width, PEN);
            }
        }
        p.restore();
    }

    fn on_click(&mut self, at: Point, now: Duration) -> Reply {
        let Some(hit) = self.word_at(self.state.transform.to_page(at)) else {
            return Reply::default();
        };
        if self.selected_word == Some(hit) {
            self.state.toggle(now)
        } else {
            self.selected_word = Some(hit);
            self.state.reselect(now)
        }
    }

    fn on_key(&mut self, key: &str, now: Duration) -> Reply {
        self.state.key(key, now)
    }

    fn on_zoom(&mut self, anchor: Point, factor: f64, now: Duration) -> Reply {
        self.state.zoom(anchor, factor, now)
    }

    fn on_pan(&mut self, delta: Point, now: Duration) -> Reply {
        self.state.pan(delta, now)
    }

    /// Ink in page units with the stroke width following pressure, so a
    /// tester sees that pressure reached the view.
    fn on_stylus(&mut self, sample: StylusSample, _now: Duration) -> Reply {
        let at = self.state.transform.to_page(sample.at);
        if !(at.0.is_finite() && at.1.is_finite() && sample.pressure.is_finite()) {
            return Reply::default();
        }
        let point = InkPoint {
            at,
            pressure: sample.pressure.clamp(0., 1.),
        };
        match sample.phase {
            StylusPhase::Began => {
                self.ink.push(vec![point]);
                self.inking = true;
            }
            StylusPhase::Moved | StylusPhase::Ended if self.inking => {
                self.ink.last_mut().expect("open stroke").push(point);
                self.inking = sample.phase == StylusPhase::Moved;
            }
            StylusPhase::Cancelled if self.inking => {
                self.ink.pop();
                self.inking = false;
            }
            _ => return Reply::default(),
        }
        Reply {
            handled: true,
            redraw: true,
            next_frame: false,
        }
    }

    fn on_frame(&mut self, now: Duration) -> Reply {
        self.state.frame(now)
    }
}
