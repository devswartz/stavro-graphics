//! The fixture chart: a ChordPro song parsed by `chordsketch-chordpro`,
//! shaped and wrapped through the portable [TextMeasure], with chords
//! anchored to exact bytes of the lyric and one hand-placed two-note staff.
//! All geometry is in page units (logical points at 100%).

use crate::board::{Board, BOARD};
use crate::book::{BookCard, BOOK};
use crate::desk::{Desk, DESK};
use crate::gallery::{Gallery, GALLERY};
use crate::ink::{Control, Ink};
use crate::interact::Interaction;
use crate::motion::Motion;
use crate::page::{AnnotatedPage, Paper, PrintPreview};
use crate::text::{TextCard, TEXT_CARD};
use chordsketch_chordpro::ast::{CommentStyle, DirectiveKind, Line};
use stavro_application::{PointerId, PointerSample, Reply, View};
use stavro_graphics::{
    Affine, Damage, FontId, LaidOutLine, Painter, PlacedRun, Point, Rect, Rgba, TextError,
    TextMeasure, TextStyle, WordBreak,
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

#[derive(Debug)]
pub enum ChartError {
    Text(TextError),
    /// The ChordPro source did not parse.
    Parse(String),
    /// The SMuFL metadata lacked a value the staff needs.
    Metadata(String),
    /// A bundled image did not decode.
    Image(&'static str),
    /// The M9 page did not lay out.
    Page(String),
}

impl std::fmt::Display for ChartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChartError::Text(e) => write!(f, "text layout failed: {e}"),
            ChartError::Parse(e) => write!(f, "chart source does not parse: {e}"),
            ChartError::Metadata(e) => write!(f, "SMuFL metadata: {e}"),
            ChartError::Image(e) => write!(f, "bundled image: {e}"),
            ChartError::Page(e) => write!(f, "M9 page: {e}"),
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
    ink: Ink,
    state: Interaction,
    motion: Motion,
    /// The M4 path gallery, a card below the page (see [FixtureChart::gallery_placement]).
    gallery: Option<Gallery>,
    /// False on the print sheet, whose page 1 shows only the chart.
    show_gallery: bool,
    /// The M5 images board, a card below the gallery (see
    /// [FixtureChart::board_placement]). Shown and hidden with the gallery.
    board: Option<Board>,
    /// The M6 desk of nested views, a card below the board (see
    /// [FixtureChart::desk_placement]). Shown and hidden with the gallery.
    desk: Option<Desk>,
    /// The M7 book, a card below the desk (see
    /// [FixtureChart::book_placement]). Shown and hidden with the gallery.
    book: Option<BookCard>,
    /// The M8 text card, below the book (see
    /// [FixtureChart::text_placement]). Shown and hidden with the gallery.
    text: Option<TextCard>,
    /// The M9 annotated page, a card below the text card (see
    /// [FixtureChart::page_placement]). Shown and hidden with the gallery.
    page: Option<AnnotatedPage>,
    /// The M9 print preview of the page (Ctrl/Cmd+P), drawn over the whole
    /// view while open.
    preview: Option<PrintPreview>,
    preview_open: bool,
    /// The M10 100-page document (7), built on first open and drawn over
    /// the whole view while open; Escape closes it and keeps its state.
    document: Option<crate::doc::DocView>,
    document_open: bool,
    /// What the document is built with: the hosts' font book and the photo.
    doc_measure: Option<std::rc::Rc<dyn TextMeasure>>,
    doc_photo: Option<stavro_graphics::Image>,
}

/// Gap between the page and the gallery card, in reference units.
const GALLERY_GAP: f64 = 24.;

fn line_bounds(origin: Point, line: &LaidOutLine) -> Rect {
    Rect(
        origin.0,
        origin.1 - line.ascent,
        line.width,
        line.ascent + line.descent,
    )
}

/// The bundled photo (decoded) and the spotlight mask (computed), made once
/// per thread and shared by every chart on it. Images are immutable handles,
/// and decoding and computing them again cost every new window's chart a
/// few milliseconds.
fn bundled_images() -> Result<(stavro_graphics::Image, stavro_graphics::Image), ChartError> {
    use stavro_graphics_skia::{image_from_rgba, load_image};
    thread_local! {
        static IMAGES: std::cell::OnceCell<(stavro_graphics::Image, stavro_graphics::Image)> =
            const { std::cell::OnceCell::new() };
    }
    if let Some(both) = IMAGES.with(|c| c.get().cloned()) {
        return Ok(both);
    }
    let photo = load_image(crate::board::PHOTO_PNG, 1.).ok_or(ChartError::Image("lake.png"))?;
    let (mw, mh) = crate::board::MASK_SIZE;
    let mask = image_from_rgba(mw, mh, &crate::board::mask_pixels(), 1.)
        .ok_or(ChartError::Image("spotlight mask"))?;
    Ok(IMAGES.with(|c| c.get_or_init(|| (photo, mask)).clone()))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Smufl {
    pub(crate) stem_thickness: f64,
    pub(crate) staff_line_thickness: f64,
    pub(crate) black_up_se: (f64, f64),
    pub(crate) half_down_nw: (f64, f64),
}

/// Bravura's metrics, as in the bundled metadata.
const BRAVURA: Smufl = Smufl {
    stem_thickness: 0.12,
    staff_line_thickness: 0.13,
    black_up_se: (1.18, 0.168),
    half_down_nw: (0., -0.168),
};

/// The SMuFL metrics in `json`. The bundled Bravura metadata is known and not
/// read: parsing its 1.2 MB of JSON for six numbers costs several ms and
/// brings all of it into memory. A test compares the numbers.
pub(crate) fn smufl(json: &str) -> Result<Smufl, ChartError> {
    match std::ptr::eq(json, stavro_graphics_skia::fonts::bundled::BRAVURA_METADATA) {
        true => Ok(BRAVURA),
        false => parse_smufl(json),
    }
}

fn parse_smufl(json: &str) -> Result<Smufl, ChartError> {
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
            ink: Ink::new(),
            state: Interaction::new(),
            motion: Motion::new(Point(0., 0.)),
            gallery: None,
            show_gallery: true,
            board: None,
            desk: None,
            book: None,
            text: None,
            page: None,
            preview: None,
            preview_open: false,
            document: None,
            document_open: false,
            doc_measure: None,
            doc_photo: None,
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
        // The M2 tile rests just under the title rule, hidden until used.
        chart.motion = Motion::new(Point(margin, chart.rule.0 .1 + 12. * k));
        chart.gallery = Some(Gallery::new(
            config.text_fonts,
            measure,
            &chart.staff,
            &chart.music,
        )?);
        let (photo, mask) = bundled_images()?;
        chart.page = Some(
            AnnotatedPage::new(Paper::Letter, measure, photo.clone()).map_err(ChartError::Page)?,
        );
        chart.doc_photo = Some(photo.clone());
        chart.preview = Some(PrintPreview::new(Rect(0., 0., 1024., 768.), measure)?);
        chart.board = Some(Board::new(
            config.text_fonts,
            measure,
            &chart.staff,
            &chart.music,
            photo,
            mask,
        )?);
        chart.desk = Some(Desk::new(
            config.text_fonts,
            measure,
            &chart.staff,
            &chart.music,
        )?);
        chart.book = Some(BookCard::new(
            config.text_fonts,
            measure,
            &chart.staff,
            &chart.music,
        )?);
        chart.text = Some(TextCard::new(config.text_fonts, measure)?);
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
        let layout = measure.layout_with(&text, *lyric, content, WordBreak::KeepAll)?;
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
        next.state = std::mem::replace(&mut self.state, Interaction::new());
        next.motion = std::mem::replace(&mut self.motion, Motion::new(Point(0., 0.)));
        // The board keeps its slide, edits and caches (it has no page-width
        // dependent layout; a new scale re-renders the caches at rest).
        if self.board.is_some() {
            next.board = self.board.take();
        }
        if self.desk.is_some() {
            next.desk = self.desk.take();
        }
        if self.book.is_some() {
            next.book = self.book.take();
        }
        // The text card keeps its edits, selection and undo history (its
        // width does not depend on the page's).
        if self.text.is_some() {
            next.text = self.text.take();
        }
        // The M9 page and preview and the M10 document are laid out on
        // their own paper and views, not the page width: they keep their
        // annotations, pages and open state, and the document keeps the
        // host's measure (losing it made a resized chart unable to open
        // the document).
        next.show_gallery = self.show_gallery;
        if self.page.is_some() {
            next.page = self.page.take();
        }
        if self.preview.is_some() {
            next.preview = self.preview.take();
        }
        next.preview_open = self.preview_open;
        next.document = self.document.take();
        next.document_open = self.document_open;
        if self.doc_measure.is_some() {
            next.doc_measure = self.doc_measure.take();
        }
        *self = next;
        Ok(())
    }

    /// Chart text in reading order with page-unit bounds (see [TextElement]).
    pub fn text_elements(&self) -> &[TextElement] {
        &self.text_elements
    }

    /// Strokes, tools and undo, in page units.
    pub fn ink(&self) -> &Ink {
        &self.ink
    }

    /// Apply an ink control (tool, colour, width, smoothing, undo, redo, clear).
    pub fn control(&mut self, c: Control) -> Reply {
        let r = self.ink.control(c);
        self.page_reply(r)
    }

    /// A reply whose damage is in units that `to_view` maps to the view.
    /// If something else changed on screen unreported, all of it repaints.
    fn placed(&mut self, r: Reply, to_view: Affine) -> Reply {
        let stale = r.redraw && std::mem::take(&mut self.state.stale);
        r.map_damage(|d| {
            if stale {
                Damage::All
            } else {
                d.mapped(to_view)
            }
        })
    }

    /// A reply whose damage is in page units.
    fn page_reply(&mut self, r: Reply) -> Reply {
        self.placed(r, Affine::from(self.state.transform()))
    }

    /// The selected word's highlight, in page units.
    fn highlight(&self) -> Damage {
        let rects = self.selected_word.map(|i| self.words[i].rects.iter());
        rects
            .into_iter()
            .flatten()
            .fold(Damage::NONE, |d, r| d.union(Damage::rect(*r, 0.)))
    }

    /// Left page margin; text and staff start here.
    pub fn margin(&self) -> f64 {
        MARGIN * self.k
    }

    pub fn page_size(&self) -> (f64, f64) {
        (self.width, self.height)
    }

    /// The M4 gallery card.
    pub fn gallery(&self) -> Option<&Gallery> {
        self.gallery.as_ref()
    }

    /// Show or hide the gallery card below the page.
    pub fn set_gallery_shown(&mut self, shown: bool) {
        self.show_gallery = shown;
    }

    /// Where the gallery card sits in page units: gallery units map to page
    /// units by `scale` then a move to `origin` (left edge, under the page).
    pub fn gallery_placement(&self) -> (Point, f64) {
        (
            Point(0., self.height + GALLERY_GAP * self.k),
            self.width / GALLERY.0,
        )
    }

    /// The gallery card's bounds in page units.
    pub fn gallery_bounds(&self) -> Rect {
        let (o, s) = self.gallery_placement();
        Rect(o.0, o.1, GALLERY.0 * s, GALLERY.1 * s)
    }

    /// The gallery placement as a matrix from gallery to page units.
    pub fn gallery_matrix(&self) -> Affine {
        let (o, s) = self.gallery_placement();
        Affine::scale(s, s).then(Affine::translate(o.0, o.1))
    }
    /// The M5 images board.
    pub fn board(&self) -> Option<&Board> {
        self.board.as_ref()
    }
    /// Take the board out of the chart (the print sheet draws it on its
    /// own page).
    pub fn take_board(&mut self) -> Option<Board> {
        self.board.take()
    }
    pub fn board_mut(&mut self) -> Option<&mut Board> {
        self.board.as_mut()
    }

    /// Where the board card sits in page units, below the gallery at the
    /// same scale: `(origin, page units per board unit)`.
    pub fn board_placement(&self) -> (Point, f64) {
        let g = self.gallery_bounds();
        (
            Point(0., g.1 + g.3 + GALLERY_GAP * self.k),
            self.width / BOARD.0,
        )
    }

    /// The board card's bounds in page units.
    pub fn board_bounds(&self) -> Rect {
        let (o, s) = self.board_placement();
        Rect(o.0, o.1, BOARD.0 * s, BOARD.1 * s)
    }

    /// True when the board meets the visible page region (or the view
    /// size is unknown): it is drawn, and its caches are kept.
    pub fn board_shown(&self) -> bool {
        self.visible_page().is_none_or(|r| {
            let b = self.board_bounds();
            b.0 <= r.0 + r.2 && r.0 <= b.0 + b.2 && b.1 <= r.1 + r.3 && r.1 <= b.1 + b.3
        })
    }

    /// The board placement as a matrix from board to page units.
    pub fn board_matrix(&self) -> Affine {
        let (o, s) = self.board_placement();
        Affine::scale(s, s).then(Affine::translate(o.0, o.1))
    }

    /// Pixels per board unit for a host drawing at `device_scale` pixels
    /// per view unit, at the current zoom (the target zoom while a step
    /// runs).
    pub fn board_pixel_scale(&self, device_scale: f64) -> f64 {
        device_scale * self.state.viewport.target().scale * self.board_placement().1
    }

    /// Bring the board's caches up to date before drawing a frame at
    /// `device_scale` pixels per view unit. Content edits re-render at
    /// once; a zoom change re-renders when the viewport comes to rest, so a
    /// zoom step reuses the old pixels and the rest frame is exact. A board
    /// scrolled out of view is not refreshed (its old caches stay until it
    /// is shown again).
    pub fn refresh_caches(
        &mut self,
        offscreen: &mut dyn stavro_graphics::Offscreen,
        device_scale: f64,
    ) -> Result<crate::board::Refreshed, stavro_graphics::OffscreenError> {
        if let Some(d) = self.document.as_mut().filter(|_| self.document_open) {
            d.refresh(offscreen, device_scale)?;
            return Ok(Default::default());
        }
        let scale = self.board_pixel_scale(device_scale);
        let settled = self.state.viewport.is_settled();
        let shown = self.board_shown();
        let desk_scale = self.desk_pixel_scale(device_scale);
        let desk_shown = self.show_gallery && self.desk_shown();
        if let Some(d) = self.desk.as_mut().filter(|_| desk_shown) {
            d.refresh(offscreen, desk_scale, settled)?;
        }
        let book_scale = self.book_pixel_scale(device_scale);
        let book_shown = self.show_gallery && self.book_shown();
        if let Some(b) = self.book.as_mut().filter(|_| book_shown) {
            b.refresh(offscreen, book_scale, settled)?;
        }
        match &mut self.board {
            Some(b) if self.show_gallery && shown => b.refresh(offscreen, scale, settled),
            _ => Ok(Default::default()),
        }
    }

    /// Forget every cached image: board, desk, book and document. A host
    /// whose GPU context was lost calls this before drawing with a new one,
    /// because an image of the old context draws nothing. The document, the
    /// ink, the zoom and every other state stay.
    pub fn drop_caches(&mut self) {
        if let Some(b) = &mut self.board {
            b.drop_caches();
        }
        if let Some(d) = &mut self.desk {
            d.drop_caches();
        }
        if let Some(b) = &mut self.book {
            b.drop_caches();
        }
        if let Some(d) = &mut self.document {
            d.purge();
        }
    }

    /// The M6 desk of nested views.
    pub fn desk(&self) -> Option<&Desk> {
        self.desk.as_ref()
    }
    pub fn desk_mut(&mut self) -> Option<&mut Desk> {
        self.desk.as_mut()
    }

    /// Where the desk card sits in page units, below the board at the same
    /// scale: `(origin, page units per card unit)`.
    pub fn desk_placement(&self) -> (Point, f64) {
        let b = self.board_bounds();
        (
            Point(0., b.1 + b.3 + GALLERY_GAP * self.k),
            self.width / DESK.0,
        )
    }

    /// The desk card's bounds in page units.
    pub fn desk_bounds(&self) -> Rect {
        let (o, s) = self.desk_placement();
        Rect(o.0, o.1, DESK.0 * s, DESK.1 * s)
    }

    /// True when the desk meets the visible page region (or the view size
    /// is unknown).
    pub fn desk_shown(&self) -> bool {
        self.visible_page().is_none_or(|r| {
            let b = self.desk_bounds();
            b.0 <= r.0 + r.2 && r.0 <= b.0 + b.2 && b.1 <= r.1 + r.3 && r.1 <= b.1 + b.3
        })
    }

    /// The desk placement as a matrix from card to page units.
    pub fn desk_matrix(&self) -> Affine {
        let (o, s) = self.desk_placement();
        Affine::scale(s, s).then(Affine::translate(o.0, o.1))
    }

    /// Card units to view units under the displayed transform.
    pub fn desk_to_view(&self) -> Affine {
        self.desk_matrix()
            .then(Affine::from(self.state.transform()))
    }

    /// Pixels per card unit for a host drawing at `device_scale` (target
    /// zoom while a step runs).
    pub fn desk_pixel_scale(&self, device_scale: f64) -> f64 {
        device_scale * self.state.viewport.target().scale * self.desk_placement().1
    }

    /// The M7 book card.
    pub fn book(&self) -> Option<&BookCard> {
        self.book.as_ref()
    }
    pub fn book_mut(&mut self) -> Option<&mut BookCard> {
        self.book.as_mut()
    }

    /// Where the book card sits in page units, below the desk at the same
    /// scale: `(origin, page units per card unit)`.
    pub fn book_placement(&self) -> (Point, f64) {
        let b = self.desk_bounds();
        (
            Point(0., b.1 + b.3 + GALLERY_GAP * self.k),
            self.width / BOOK.0,
        )
    }

    /// The book card's bounds in page units.
    pub fn book_bounds(&self) -> Rect {
        let (o, s) = self.book_placement();
        Rect(o.0, o.1, BOOK.0 * s, BOOK.1 * s)
    }

    /// True when the book meets the visible page region (or the view size
    /// is unknown).
    pub fn book_shown(&self) -> bool {
        self.visible_page().is_none_or(|r| {
            let b = self.book_bounds();
            b.0 <= r.0 + r.2 && r.0 <= b.0 + b.2 && b.1 <= r.1 + r.3 && r.1 <= b.1 + b.3
        })
    }

    /// The book placement as a matrix from card to page units.
    pub fn book_matrix(&self) -> Affine {
        let (o, s) = self.book_placement();
        Affine::scale(s, s).then(Affine::translate(o.0, o.1))
    }

    /// Card units to view units under the displayed transform.
    pub fn book_to_view(&self) -> Affine {
        self.book_matrix()
            .then(Affine::from(self.state.transform()))
    }

    /// Pixels per card unit for a host drawing at `device_scale` (target
    /// zoom while a step runs).
    pub fn book_pixel_scale(&self, device_scale: f64) -> f64 {
        device_scale * self.state.viewport.target().scale * self.book_placement().1
    }

    /// The M8 text card.
    pub fn text(&self) -> Option<&TextCard> {
        self.text.as_ref()
    }
    pub fn text_mut(&mut self) -> Option<&mut TextCard> {
        self.text.as_mut()
    }

    /// Give the text card the measure it re-lays out edits with (hosts
    /// pass their font book). Without one the text is read-only.
    pub fn set_text_measure(&mut self, measure: std::rc::Rc<dyn TextMeasure>) {
        self.doc_measure = Some(measure.clone());
        if let Some(t) = &mut self.text {
            t.set_measure(measure);
        }
    }

    /// The M10 document, when open.
    pub fn document(&self) -> Option<&crate::doc::DocView> {
        self.document.as_ref().filter(|_| self.document_open)
    }
    pub fn document_mut(&mut self) -> Option<&mut crate::doc::DocView> {
        self.document.as_mut().filter(|_| self.document_open)
    }

    /// Open or close the M10 document (7 opens, Escape closes). It is
    /// generated on first open from the committed seed; that needs the
    /// hosts' font book ([FixtureChart::set_text_measure]) and the photo,
    /// and without them the key is visibly not handled.
    pub fn toggle_document(&mut self) -> Reply {
        if self.document_open {
            self.document_open = false;
        } else {
            if self.document.is_none() {
                let (Some(m), Some(photo)) = (&self.doc_measure, &self.doc_photo) else {
                    return Reply::default();
                };
                let view = self.state.view.unwrap_or(Rect(0., 0., 1024., 768.));
                self.document = Some(crate::doc::DocView::new(m.clone(), photo.clone(), view));
            }
            self.text_finish();
            self.document_open = true;
        }
        Reply {
            handled: true,
            redraw: true,
            ..Reply::default()
        }
    }

    /// One event while the document is open: it is modal.
    fn document_input(&mut self, event: stavro_application::Event<'_>, now: Duration) -> Reply {
        if matches!(event, stavro_application::Event::Key("Escape")) {
            return self.toggle_document();
        }
        match &mut self.document {
            Some(d) => stavro_application::dispatch(d, event, now),
            None => Reply::default(),
        }
    }

    /// True while the text card has keyboard focus: hosts then send typed
    /// characters and Ctrl/Cmd shortcuts to the view instead of their own
    /// ink shortcuts.
    pub fn text_focused(&self) -> bool {
        self.show_gallery && self.text.as_ref().is_some_and(TextCard::focused)
    }

    /// Where the text card sits in page units, below the book at the same
    /// scale: `(origin, page units per card unit)`.
    pub fn text_placement(&self) -> (Point, f64) {
        let b = self.book_bounds();
        (
            Point(0., b.1 + b.3 + GALLERY_GAP * self.k),
            self.width / TEXT_CARD.0,
        )
    }

    /// The text card's bounds in page units.
    pub fn text_bounds(&self) -> Rect {
        let (o, s) = self.text_placement();
        Rect(o.0, o.1, TEXT_CARD.0 * s, TEXT_CARD.1 * s)
    }

    /// True when the text card meets the visible page region (or the view
    /// size is unknown).
    pub fn text_shown(&self) -> bool {
        self.visible_page().is_none_or(|r| {
            let b = self.text_bounds();
            b.0 <= r.0 + r.2 && r.0 <= b.0 + b.2 && b.1 <= r.1 + r.3 && r.1 <= b.1 + b.3
        })
    }

    /// The text card placement as a matrix from card to page units.
    pub fn text_matrix(&self) -> Affine {
        let (o, s) = self.text_placement();
        Affine::scale(s, s).then(Affine::translate(o.0, o.1))
    }

    /// Card units to view units under the displayed transform.
    pub fn text_to_view(&self) -> Affine {
        self.text_matrix()
            .then(Affine::from(self.state.transform()))
    }

    /// View-unit boxes of a byte range of the text being edited (see
    /// [TextCard::range_boxes]), for platforms that ask where text is.
    pub fn text_range_boxes(&self, range: std::ops::Range<usize>) -> Vec<Rect> {
        let m = self.text_to_view();
        let boxes = self.text.as_ref().map(|t| t.range_boxes(range));
        boxes
            .unwrap_or_default()
            .into_iter()
            .map(|r| {
                let (a, b) = (
                    m.apply(Point(r.0, r.1)),
                    m.apply(Point(r.0 + r.2, r.1 + r.3)),
                );
                Rect(a.0, a.1, b.0 - a.0, b.1 - a.1)
            })
            .collect()
    }

    /// The offset in the text being edited nearest a view point.
    pub fn text_offset_near(&self, at: Point) -> Option<usize> {
        let at = self.text_to_view().invert()?.apply(at);
        self.text.as_ref()?.offset_near(at)
    }

    /// The M9 annotated page.
    pub fn page(&self) -> Option<&AnnotatedPage> {
        self.page.as_ref()
    }

    /// Where the page card sits in page units, below the text card, scaled
    /// to the chart's width: `(origin, chart units per point)`.
    pub fn page_placement(&self) -> (Point, f64) {
        let b = self.text_bounds();
        let w = self.page.as_ref().map_or(612., |p| p.size().width);
        (Point(0., b.1 + b.3 + GALLERY_GAP * self.k), self.width / w)
    }

    /// The page card's bounds in chart units.
    pub fn page_bounds(&self) -> Rect {
        let (o, s) = self.page_placement();
        let size = self
            .page
            .as_ref()
            .map_or((612., 792.), |p| (p.size().width, p.size().height));
        Rect(o.0, o.1, size.0 * s, size.1 * s)
    }

    pub fn page_shown(&self) -> bool {
        self.visible_page().is_none_or(|r| {
            let b = self.page_bounds();
            b.0 <= r.0 + r.2 && r.0 <= b.0 + b.2 && b.1 <= r.1 + r.3 && r.1 <= b.1 + b.3
        })
    }

    /// The page placement as a matrix from page points to chart units.
    pub fn page_matrix(&self) -> Affine {
        let (o, s) = self.page_placement();
        Affine::scale(s, s).then(Affine::translate(o.0, o.1))
    }

    /// The print preview, when open.
    pub fn preview(&self) -> Option<&PrintPreview> {
        self.preview.as_ref().filter(|_| self.preview_open)
    }

    /// Open or close the print preview (Ctrl/Cmd+P). It opens at actual
    /// size, centred, over the view the host last set.
    pub fn toggle_preview(&mut self) -> Reply {
        if self.page.is_none() || !self.show_gallery {
            return Reply::default();
        }
        self.text_finish();
        self.preview_open = !self.preview_open;
        if let Some(pv) = &mut self.preview {
            if let Some(v) = self.state.view {
                pv.set_view(v);
            }
            pv.zoom = 1.;
            pv.offset = Point(0., 0.);
        }
        Reply {
            handled: true,
            redraw: true,
            ..Reply::default()
        }
    }

    /// Put the page on another paper (the layout moves, unchanged).
    pub fn set_paper(&mut self, paper: Paper) -> Reply {
        match &mut self.page {
            Some(p) if p.paper() != paper => {
                p.set_paper(paper);
                Reply {
                    handled: true,
                    redraw: true,
                    ..Reply::default()
                }
            }
            _ => Reply::default(),
        }
    }

    /// One event while the preview is open: it is modal, so every event
    /// is handled here (pointers and clicks are ignored).
    fn preview_input(&mut self, event: stavro_application::Event<'_>) -> Reply {
        use stavro_application::Event;
        let (Some(pv), Some(page)) = (&mut self.preview, &mut self.page) else {
            return Reply::default();
        };
        let size = page.size();
        let swallow = Reply {
            handled: true,
            ..Reply::default()
        };
        match event {
            Event::Key("Escape") => {
                self.preview_open = false;
                Reply {
                    handled: true,
                    redraw: true,
                    ..Reply::default()
                }
            }
            Event::Key(k) if k.eq_ignore_ascii_case("a") => {
                let other = page.paper().other();
                page.set_paper(other);
                pv.offset = Point(0., 0.);
                Reply {
                    handled: true,
                    redraw: true,
                    ..Reply::default()
                }
            }
            Event::Key(k) => pv.key(k, size).merge(swallow),
            Event::Zoom { anchor, factor } => pv.zoom_by(anchor, factor, size).merge(swallow),
            Event::Pan { delta } => pv.pan(delta).merge(swallow),
            Event::Scroll { delta } => pv.pan(Point(-delta.0, -delta.1)).merge(swallow),
            _ => swallow,
        }
    }

    /// Route one event into the text card (in view units).
    fn text_input(&mut self, event: stavro_application::Event<'_>) -> Reply {
        if !self.show_gallery {
            return Reply::default();
        }
        let Some(inv) = self.text_to_view().invert() else {
            return Reply::default();
        };
        let mut pts = Vec::new();
        let mapped = map_event(inv, event, &mut pts);
        match &mut self.text {
            Some(t) => {
                let r = t.input(mapped);
                self.placed(r, self.text_to_view())
            }
            None => Reply::default(),
        }
    }

    /// Keep an open composition's text before a modal page covers it.
    fn text_finish(&mut self) {
        self.text_input(stavro_application::Event::Text(
            stavro_application::TextEdit::Finish,
        ));
    }

    fn text_unfocus(&mut self) -> Reply {
        match &mut self.text {
            Some(t) => {
                let r = t.unfocus();
                self.placed(r, self.text_to_view())
            }
            None => Reply::default(),
        }
    }

    /// Route one event into the book (in view units). Returns the book's
    /// reply; unhandled input is the chart's.
    fn book_input(&mut self, event: stavro_application::Event<'_>, now: Duration) -> Reply {
        if !self.show_gallery {
            return Reply::default();
        }
        let Some(inv) = self.book_to_view().invert() else {
            return Reply::default();
        };
        let mut pts = Vec::new();
        let mapped = map_event(inv, event, &mut pts);
        match &mut self.book {
            // Its pages are images of their own: a change repaints it all.
            Some(b) => b.input(mapped, now).map_damage(|_| Damage::All),
            None => Reply::default(),
        }
    }

    /// Route one event into the desk (in view units). Returns the desk's
    /// reply; unhandled input is the chart's.
    fn desk_input(&mut self, event: stavro_application::Event<'_>, now: Duration) -> Reply {
        if !self.show_gallery {
            return Reply::default();
        }
        let Some(inv) = self.desk_to_view().invert() else {
            return Reply::default();
        };
        let mut pts = Vec::new();
        let mapped = map_event(inv, event, &mut pts);
        match &mut self.desk {
            // Its children are images of their own: a change repaints it all.
            Some(d) => d.input(mapped, now).map_damage(|_| Damage::All),
            None => Reply::default(),
        }
    }

    /// The page-unit top of `card`, if the chart shows it (M11). The chart
    /// itself is at 0; the document is not on the page.
    pub fn card_top(&self, card: crate::commands::Card) -> Option<f64> {
        use crate::commands::Card;
        let cards = self.show_gallery;
        match card {
            Card::Chart => Some(0.),
            Card::Gallery => {
                (cards && self.gallery.is_some()).then(|| self.gallery_placement().0 .1)
            }
            Card::Board => (cards && self.board.is_some()).then(|| self.board_placement().0 .1),
            Card::Desk => (cards && self.desk.is_some()).then(|| self.desk_placement().0 .1),
            Card::Book => (cards && self.book.is_some()).then(|| self.book_placement().0 .1),
            Card::Text => (cards && self.text.is_some()).then(|| self.text_placement().0 .1),
            Card::Page => (cards && self.page.is_some()).then(|| self.page_placement().0 .1),
            Card::Document => None,
        }
    }

    /// The card in view (M11): the open document, else the last card in
    /// page order whose top is at or above the page point under the view's
    /// content origin, where the viewport is heading (so a command issued
    /// while a step eases sees its destination).
    pub fn current_card(&self) -> crate::commands::Card {
        use crate::commands::Card;
        if self.document_open {
            return Card::Document;
        }
        let y = self
            .state
            .viewport
            .target()
            .to_page(crate::interact::ORIGIN)
            .1;
        Card::PAGE_ORDER
            .into_iter()
            .filter(|c| self.card_top(*c).is_some_and(|top| top <= y + 0.5))
            .last()
            .unwrap_or(Card::Chart)
    }

    /// Ease to `card` at 100 %, its top at the view's content origin, as
    /// its navigation key does (`G`, `J`, `D`, `K`, `8`, `9`); the chart
    /// itself as `0`. [Card::Document] opens or closes the document (`7`).
    /// Unlike the key, this works while the text or a desk child has focus
    /// (a menu command is not a typed character). The open document or
    /// print preview is closed first.
    pub fn show_card(&mut self, card: crate::commands::Card, now: Duration) -> Reply {
        use crate::commands::Card;
        if card == Card::Document {
            return self.toggle_document();
        }
        let Some(top) = self.card_top(card) else {
            return Reply::default();
        };
        let mut r = Reply::default();
        if self.document_open {
            r = self.toggle_document();
        }
        if self.preview_open {
            r = r.merge(self.toggle_preview());
        }
        r.merge(self.state.go_to(Point(0., top), now))
    }

    /// A zoom or navigation key (`+`, `-`, `0`, `Z`, `I`, arrows) for the
    /// page itself, as a menu command: it bypasses the focused text and desk
    /// child. The open document and print preview are modal and take it.
    pub fn view_key(&mut self, key: &str, now: Duration) -> Reply {
        if self.document_open || self.preview_open {
            return stavro_application::dispatch(self, stavro_application::Event::Key(key), now);
        }
        self.state.key(key, now)
    }

    /// True while zoom and scroll ease (key `I` toggles).
    pub fn eased(&self) -> bool {
        self.state.eased
    }

    /// True if the 100-page document can open (the host gave a measure).
    pub fn document_available(&self) -> bool {
        self.document.is_some() || (self.doc_measure.is_some() && self.doc_photo.is_some())
    }

    /// The document's counters, open or closed, once it was created.
    pub fn document_stats(&self) -> Option<crate::doc::DocStats> {
        self.document.as_ref().map(|d| d.stats())
    }

    /// True while the print preview is open.
    pub fn preview_open(&self) -> bool {
        self.preview_open
    }

    /// True while the 100-page document is open.
    pub fn document_open(&self) -> bool {
        self.document_open
    }

    /// The index of the selected word (M11 accessibility ids).
    pub fn selected_word_index(&self) -> Option<usize> {
        self.selected_word.filter(|_| self.state.selected)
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
        self.state.transform()
    }
    pub fn selected_word(&self) -> Option<&Word> {
        self.selected_word
            .filter(|_| self.state.selected)
            .map(|i| &self.words[i])
    }
    /// True while the fade runs and the host should keep asking for frames.
    /// The M2 motion tile.
    /// The view's drawing area in view units: rendering then draws only the
    /// text runs that meet the visible page region (M3). Without it (print
    /// sheet, tests) everything is drawn. Keyboard zooms anchor at its centre.
    pub fn set_view(&mut self, view: Rect) {
        self.state.view = Some(view);
        if let Some(pv) = &mut self.preview {
            pv.set_view(view);
        }
        if let Some(d) = &mut self.document {
            d.set_view(view);
        }
    }

    /// The page region visible under the displayed transform, if the view
    /// size is known.
    pub fn visible_page(&self) -> Option<Rect> {
        self.state.view.map(|v| self.state.viewport.visible(v))
    }

    /// Text runs drawn by the next render, and all text runs.
    pub fn runs_drawn(&self) -> (usize, usize) {
        let all = self
            .title
            .iter()
            .chain(&self.subtitle)
            .chain(&self.italic)
            .chain(&self.bold)
            .chain(&self.labels)
            .chain(&self.chords)
            .chain(&self.lyrics)
            .chain(&self.music);
        let vis = self.visible_page();
        let (mut drawn, mut total) = (0, 0);
        for run in all {
            total += 1;
            drawn += usize::from(vis.is_none_or(|r| run_meets(run, r)));
        }
        (drawn, total)
    }

    /// The viewport (M3): displayed transform, steps and completions.
    pub fn viewport(&self) -> &stavro_graphics::viewport::Viewport {
        &self.state.viewport
    }

    /// Navigation steps started, finished and cancelled so far.
    pub fn nav_counts(&self) -> crate::interact::NavCounts {
        self.state.counts.clone()
    }

    /// True once M3 input (zoom, scroll, navigation keys) has been seen.
    pub fn navigated(&self) -> bool {
        self.state.navigated
    }

    /// True while an inertial pan runs.
    pub fn flinging(&self) -> bool {
        self.state.flinging()
    }

    /// Eased (true) or immediate zoom and scroll.
    pub fn nav_eased(&self) -> bool {
        self.state.eased
    }

    pub fn motion(&self) -> &Motion {
        &self.motion
    }
    pub fn motion_mut(&mut self) -> &mut Motion {
        &mut self.motion
    }

    pub fn animating(&self) -> bool {
        // The open document is modal: only its own motion asks for frames.
        if let Some(d) = self.document() {
            return d.animating();
        }
        self.state.animating()
            || self.motion.animating()
            || self.board.as_ref().is_some_and(Board::animating)
            || self.desk.as_ref().is_some_and(Desk::animating)
            || self.book.as_ref().is_some_and(BookCard::animating)
    }

    /// Clear the desk's focus; a redraw if it had one (the ring goes).
    fn desk_unfocus(&mut self) -> Reply {
        match &mut self.desk {
            Some(d) if d.focus().is_some() => {
                d.set_focus(None);
                Reply {
                    handled: true,
                    redraw: true,
                    ..Reply::default()
                }
            }
            _ => Reply::default(),
        }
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
        self.show_gallery = false;
        self.state.place(stavro_graphics::Transform {
            offset: Point(upper.0, upper.1),
            scale: 1.,
        });
        View::render(&self, painter);
        self.state.place(stavro_graphics::Transform {
            offset: Point(lower.0, lower.1),
            scale,
        });
        let click = self
            .state
            .transform()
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

/// True if `run` may draw inside page rectangle `r`: its glyph origins
/// grown by one em on every side (glyph ink stays within that).
fn run_meets(run: &PlacedRun, r: Rect) -> bool {
    let Some(first) = run.glyphs.first() else {
        return false;
    };
    let (mut x0, mut y0) = (first.baseline.0, first.baseline.1);
    let (mut x1, mut y1) = (x0, y0);
    for g in &run.glyphs {
        x0 = x0.min(g.baseline.0);
        x1 = x1.max(g.baseline.0);
        y0 = y0.min(g.baseline.1);
        y1 = y1.max(g.baseline.1);
    }
    let em = run.size;
    x1 + em >= r.0 && x0 - em <= r.0 + r.2 && y1 + em >= r.1 && y0 - em <= r.1 + r.3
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
        // M10: the open document covers the whole view.
        if let Some(d) = self.document() {
            d.render(p);
            return;
        }
        // M9: the open print preview covers the whole view.
        if let (Some(pv), Some(page)) = (self.preview(), &self.page) {
            pv.render(page, p);
            return;
        }
        // M4: the gallery card below the page, drawn first so ink written
        // over it stays on top. The chart's own block that follows is
        // byte-identical to M0 (demo/tests/m0_ops.rs).
        if let (Some(g), true) = (&self.gallery, self.show_gallery) {
            let shown = self.visible_page().is_none_or(|r| {
                let b = self.gallery_bounds();
                b.0 <= r.0 + r.2 && r.0 <= b.0 + b.2 && b.1 <= r.1 + r.3 && r.1 <= b.1 + b.3
            });
            if shown {
                p.save();
                p.transform(self.state.transform());
                p.concat(self.gallery_matrix());
                g.render(p);
                p.restore();
            }
        }
        // M5: the images board below the gallery, its own block.
        if let (Some(b), true) = (&self.board, self.show_gallery) {
            if self.board_shown() {
                p.save();
                p.transform(self.state.transform());
                p.concat(self.board_matrix());
                b.render(p);
                p.restore();
            }
        }
        // M6: the desk of nested views below the board, its own block.
        if let (Some(d), true) = (&self.desk, self.show_gallery) {
            if self.desk_shown() {
                p.save();
                p.transform(self.state.transform());
                p.concat(self.desk_matrix());
                d.render(p);
                p.restore();
            }
        }
        // M7: the book below the desk, its own block.
        if let (Some(b), true) = (&self.book, self.show_gallery) {
            if self.book_shown() {
                p.save();
                p.transform(self.state.transform());
                p.concat(self.book_matrix());
                b.render(p);
                p.restore();
            }
        }
        // M8: the text card below the book, its own block.
        if let (Some(t), true) = (&self.text, self.show_gallery) {
            if self.text_shown() {
                p.save();
                p.transform(self.state.transform());
                p.concat(self.text_matrix());
                t.render(p);
                p.restore();
            }
        }
        // M9: the annotated page below the text card, its own block.
        if let (Some(pg), true) = (&self.page, self.show_gallery) {
            if self.page_shown() {
                p.save();
                p.transform(self.state.transform());
                p.concat(self.page_matrix());
                pg.render(p);
                p.restore();
            }
        }
        p.save();
        p.transform(self.state.transform());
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
        self.ink.render_under(p);
        if let (Some(i), true) = (self.selected_word, self.state.opacity > 0.) {
            let [r, g, b] = HIGHLIGHT;
            let a = (96. * self.state.opacity).round() as u8;
            for rect in &self.words[i].rects {
                p.fill(*rect, [r, g, b, a]);
            }
        }
        let vis = self.visible_page();
        let shown = |run: &PlacedRun| vis.is_none_or(|r| run_meets(run, r));
        for run in &self.title {
            if shown(run) {
                run.draw(p, INK);
            }
        }
        for run in &self.subtitle {
            if shown(run) {
                run.draw(p, MUTED);
            }
        }
        for run in &self.italic {
            if shown(run) {
                run.draw(p, INK);
            }
        }
        for run in &self.bold {
            if shown(run) {
                run.draw(p, INK);
            }
        }
        for run in &self.labels {
            if shown(run) {
                run.draw(p, MUTED);
            }
        }
        for run in &self.chords {
            if shown(run) {
                run.draw(p, CHORD);
            }
        }
        for run in &self.lyrics {
            if shown(run) {
                run.draw(p, INK);
            }
        }
        let s = &self.staff;
        for i in 0..5u8 {
            let y = s.top + s.space * f64::from(i);
            p.line(Point(s.left, y), Point(s.right, y), s.line_thickness, INK);
        }
        for run in &self.music {
            if shown(run) {
                run.draw(p, INK);
            }
        }
        p.fill(s.quarter.stem, INK);
        p.fill(s.half.stem, INK);
        self.swatches.draw(p, INK);
        self.ink.render_over(p);
        self.motion.render(p);
        p.restore();
    }

    fn on_click(&mut self, at: Point, now: Duration) -> Reply {
        if self.document_open {
            return self.document_input(stavro_application::Event::Click(at), now);
        }
        if self.preview_open {
            return self.preview_input(stavro_application::Event::Click(at));
        }
        self.state.sync(now);
        if std::mem::take(&mut self.state.caught) {
            // The tap that caught an inertial pan only stops it.
            return Reply {
                handled: true,
                ..Reply::default()
            };
        }
        let r = self.desk_input(stavro_application::Event::Click(at), now);
        if r.handled {
            return r;
        }
        // M8: a tap in a text block places the caret; elsewhere it leaves
        // the text.
        let r = self.text_input(stavro_application::Event::Click(at));
        if r.handled {
            return r;
        }
        let leave = self.text_unfocus();
        // A click anywhere else takes focus away from the desk's children.
        let unfocus = self.desk_unfocus().merge(leave);
        let Some(hit) = self.word_at(self.state.transform().to_page(at)) else {
            return unfocus;
        };
        let before = self.highlight();
        let r = if self.selected_word == Some(hit) {
            self.state.toggle(now)
        } else {
            self.selected_word = Some(hit);
            self.state.reselect(now)
        };
        let damage = before.union(self.highlight());
        self.page_reply(r.map_damage(|_| damage)).merge(unfocus)
    }

    fn access(&self, tree: &mut stavro_application::access::AccessTree) {
        crate::chart_access::build(self, tree);
    }

    fn on_access_action(
        &mut self,
        id: stavro_application::access::AccessId,
        action: stavro_application::access::AccessAction,
        now: Duration,
    ) -> Reply {
        crate::chart_access::action(self, id, action, now)
    }

    fn on_key(&mut self, key: &str, now: Duration) -> Reply {
        if self.document_open {
            return self.document_input(stavro_application::Event::Key(key), now);
        }
        if self.preview_open {
            return self.preview_input(stavro_application::Event::Key(key));
        }
        if key == "7" && !self.text_focused() {
            return self.toggle_document();
        }
        // M8: the focused text takes keys first (typing, arrows, Escape).
        if self.text_focused() {
            let r = self.text_input(stavro_application::Event::Key(key));
            if r.handled {
                return r;
            }
        }
        // A focused child of the desk takes keys first.
        if self.desk.as_ref().is_some_and(|d| d.focus().is_some()) {
            let r = self.desk_input(stavro_application::Event::Key(key), now);
            if r.handled {
                return r;
            }
            if key == "Escape" {
                return self.desk_unfocus();
            }
        }
        let r = self.motion.key(key, now);
        if r.handled {
            return self.page_reply(r);
        }
        if key.eq_ignore_ascii_case("g") && self.show_gallery {
            // Ease to the gallery card at 100%, its top at the view's top.
            let top = self.gallery_placement().0 .1;
            return self.state.go_to(Point(0., top), now);
        }
        if self.show_gallery {
            if let Some(b) = &mut self.board {
                match key.to_ascii_lowercase().as_str() {
                    // Ease to the board card at 100%.
                    "j" => {
                        let top = self.board_placement().0 .1;
                        return self.state.go_to(Point(0., top), now);
                    }
                    "y" => return b.toggle_slide(now),
                    "w" => return b.edit_annotation(),
                    "u" => {
                        let on = !b.caching();
                        b.set_caching(on);
                        return Reply {
                            handled: true,
                            redraw: true,
                            ..Reply::default()
                        };
                    }
                    _ => {}
                }
            }
            if self.book.is_some() {
                match key.to_ascii_lowercase().as_str() {
                    // Ease to the book card at 100%.
                    "k" => {
                        let top = self.book_placement().0 .1;
                        return self.state.go_to(Point(0., top), now);
                    }
                    "q" | "a" => return self.book_input(stavro_application::Event::Key(key), now),
                    _ => {}
                }
            }
            if self.page.is_some() && key == "9" {
                // Ease to the page card at 100%.
                let top = self.page_placement().0 .1;
                return self.state.go_to(Point(0., top), now);
            }
            if self.text.is_some() && key == "8" {
                // Ease to the text card at 100%.
                let top = self.text_placement().0 .1;
                return self.state.go_to(Point(0., top), now);
            }
            if let Some(d) = &mut self.desk {
                match key.to_ascii_lowercase().as_str() {
                    // Ease to the desk card at 100%.
                    "d" => {
                        let top = self.desk_placement().0 .1;
                        return self.state.go_to(Point(0., top), now);
                    }
                    "f" => return d.toggle_slide(now),
                    _ => {}
                }
            }
        }
        self.state.key(key, now)
    }

    /// Ctrl/Cmd+P opens and closes the print preview (M9). Otherwise Shift,
    /// Alt and Ctrl/Cmd combinations reach the focused text (selection
    /// keys, undo, select all).
    fn on_modified_key(
        &mut self,
        key: &str,
        modifiers: stavro_application::Modifiers,
        _now: Duration,
    ) -> Reply {
        if self.document_open {
            return Reply {
                handled: true,
                ..Reply::default()
            };
        }
        if key.eq_ignore_ascii_case("p") && modifiers.command && !modifiers.alt {
            return self.toggle_preview();
        }
        if self.preview_open {
            return self.preview_input(stavro_application::Event::ModifiedKey { key, modifiers });
        }
        if !self.text_focused() {
            return Reply::default();
        }
        self.text_input(stavro_application::Event::ModifiedKey { key, modifiers })
    }

    /// An input method edits the focused text card, never a modal page.
    fn on_text(&mut self, edit: stavro_application::TextEdit<'_>, _now: Duration) -> Reply {
        if self.document_open || self.preview_open || !self.text_focused() {
            return Reply::default();
        }
        self.text_input(stavro_application::Event::Text(edit))
    }

    fn text_target(&self) -> Option<stavro_application::TextTarget> {
        if self.document_open || self.preview_open || !self.text_focused() {
            return None;
        }
        let target = self.text.as_ref()?.target()?;
        Some(target.mapped(self.text_to_view()))
    }

    fn on_zoom(&mut self, anchor: Point, factor: f64, now: Duration) -> Reply {
        if self.document_open {
            return self.document_input(stavro_application::Event::Zoom { anchor, factor }, now);
        }
        if self.preview_open {
            return self.preview_input(stavro_application::Event::Zoom { anchor, factor });
        }
        // A pinch or ctrl-wheel over the desk's chart zooms that chart.
        let r = self.desk_input(stavro_application::Event::Zoom { anchor, factor }, now);
        if r.handled {
            return r;
        }
        self.state.zoom(anchor, factor, now)
    }

    fn on_pan(&mut self, delta: Point, now: Duration) -> Reply {
        if self.document_open {
            return self.document_input(stavro_application::Event::Pan { delta }, now);
        }
        if self.preview_open {
            return self.preview_input(stavro_application::Event::Pan { delta });
        }
        let r = self.desk_input(stavro_application::Event::Pan { delta }, now);
        if r.handled {
            return r;
        }
        self.state.pan(delta, now)
    }

    fn on_scroll(&mut self, delta: Point, now: Duration) -> Reply {
        if self.document_open {
            return self.document_input(stavro_application::Event::Scroll { delta }, now);
        }
        if self.preview_open {
            return self.preview_input(stavro_application::Event::Scroll { delta });
        }
        let r = self.desk_input(stavro_application::Event::Scroll { delta }, now);
        if r.handled {
            return r;
        }
        self.state.scroll(delta, now)
    }

    fn on_pan_end(&mut self, velocity: Point, now: Duration) -> Reply {
        if self.document_open {
            return self.document_input(stavro_application::Event::PanEnd { velocity }, now);
        }
        if self.preview_open {
            return self.preview_input(stavro_application::Event::PanEnd { velocity });
        }
        let r = self.desk_input(stavro_application::Event::PanEnd { velocity }, now);
        if r.handled {
            return r;
        }
        self.state.pan_end(velocity, now)
    }

    /// Ink in page units, so strokes stay on the same page points at every
    /// zoom. A contact that starts a stroke asks the host to capture it.
    fn on_pointer(&mut self, sample: PointerSample, now: Duration) -> Reply {
        if self.document_open {
            return self.document_input(stavro_application::Event::Pointer(sample), now);
        }
        if self.preview_open {
            return self.preview_input(stavro_application::Event::Pointer(sample));
        }
        // Hits use the transform displayed at the sample's own time. A
        // contact going down catches an inertial pan where it is shown.
        self.state.sync(now);
        if sample.phase == stavro_application::PointerPhase::Down {
            self.state.caught = self.state.catch(now);
        }
        // M6: a contact on (or captured by) a child of the desk is the
        // child's; the desk answers only what one of its children handles.
        let r = self.desk_input(stavro_application::Event::Pointer(sample), now);
        if r.handled {
            return r;
        }
        if sample.phase == stavro_application::PointerPhase::Down {
            // Its ring goes with the next repaint.
            self.state.stale |= self.desk_unfocus().redraw;
        }
        // M7: a contact on the book (or holding its page) is the book's.
        let r = self.book_input(stavro_application::Event::Pointer(sample), now);
        if r.handled {
            return r;
        }
        // M8: a mouse or pen press in a text block places the caret and
        // drags a selection; a touch on the caret drags it.
        let r = self.text_input(stavro_application::Event::Pointer(sample));
        if r.handled {
            return r;
        }
        let mut leave = Reply::default();
        if sample.phase == stavro_application::PointerPhase::Down {
            let r = self.text_unfocus();
            (leave.redraw, leave.damage) = (r.redraw, r.damage);
        }
        // The tile takes mouse and touch contacts that land on it while
        // the Select tool is active (a pen always writes).
        if self.ink.tool == crate::ink::Tool::Select || self.motion.dragging() {
            if let Some(r) = self.motion.pointer(sample, self.state.transform(), now) {
                return self.page_reply(r).merge(leave);
            }
        }
        let r = self.ink.pointer(sample, self.state.transform(), now);
        self.page_reply(r).merge(leave)
    }

    /// Display-only: drawn after the open stroke, never committed.
    fn on_predicted(&mut self, id: PointerId, points: &[Point], now: Duration) -> Reply {
        if self.document_open {
            return Reply::default();
        }
        self.state.sync(now);
        let r = self.desk_input(stavro_application::Event::Predicted { id, points }, now);
        if r.handled {
            return r;
        }
        let r = self.ink.predict(id, points, self.state.transform());
        self.page_reply(r)
    }

    fn on_frame(&mut self, now: Duration) -> Reply {
        if let Some(d) = self.document.as_mut().filter(|_| self.document_open) {
            return d.on_frame(now);
        }
        // While the page rests, its own frame is only the highlight's fade.
        let rests = self.state.viewport.is_settled();
        let mut r = self.state.frame(now);
        if rests {
            let highlight = self.highlight();
            r = self.page_reply(r.map_damage(|_| highlight));
        }
        let tile = self.motion.frame(now);
        r = r.merge(self.page_reply(tile));
        if let Some(b) = &mut self.board {
            r = r.merge(b.frame(now));
        }
        if let Some(d) = &mut self.desk {
            r = r.merge(d.frame(now));
        }
        if let Some(b) = &mut self.book {
            r = r.merge(b.input(stavro_application::Event::Frame, now));
        }
        r
    }
}

/// An event in view units mapped into a card's units through `inv` (view
/// to card). `pts` holds mapped predicted points.
fn map_event<'a>(
    inv: Affine,
    event: stavro_application::Event<'a>,
    pts: &'a mut Vec<Point>,
) -> stavro_application::Event<'a> {
    use stavro_application::Event;
    match event {
        Event::Pointer(s) => Event::Pointer(PointerSample {
            at: inv.apply(s.at),
            ..s
        }),
        Event::Click(at) => Event::Click(inv.apply(at)),
        Event::Zoom { anchor, factor } => Event::Zoom {
            anchor: inv.apply(anchor),
            factor,
        },
        Event::Predicted { id, points } => {
            pts.extend(points.iter().map(|p| inv.apply(*p)));
            Event::Predicted { id, points: pts }
        }
        Event::Scroll { delta } => Event::Scroll {
            delta: inv.apply_vector(delta),
        },
        Event::Pan { delta } => Event::Pan {
            delta: inv.apply_vector(delta),
        },
        Event::PanEnd { velocity } => Event::PanEnd {
            velocity: inv.apply_vector(velocity),
        },
        other => other,
    }
}

#[cfg(test)]
mod smufl_tests {
    use super::{parse_smufl, smufl, BRAVURA};
    use stavro_graphics_skia::fonts::bundled::BRAVURA_METADATA;

    #[test]
    fn known_metrics_are_those_of_the_metadata() {
        assert_eq!(parse_smufl(BRAVURA_METADATA).unwrap(), BRAVURA);
        assert_eq!(smufl(BRAVURA_METADATA).unwrap(), BRAVURA);
        // Any other text is read, a copy of the same one too.
        let other = BRAVURA_METADATA.replace("\"stemThickness\": 0.12", "\"stemThickness\": 0.5");
        assert_eq!(smufl(&other).unwrap().stem_thickness, 0.5);
        assert!(smufl("{}").is_err());
    }
}
