//! The M8 text card: two selectable rich paragraphs below the M7 book.
//!
//! The demo owns everything about the text: the strings and their styled
//! spans ([Doc]), which chords sit over which syllables, editing, undo and
//! redo, focus, and which key or pointer does what. The library lays each
//! block out once per change ([TextMeasure::paragraph]) and answers every
//! geometric question from that one [Paragraph]: where glyphs go, where a
//! caret stands, what a click hits, how arrows move and which rectangles a
//! selection covers. The chords are placed from the same paragraph's caret
//! positions, so they follow their syllables after an edit or a rewrap.
//!
//! - Block 0 is left-to-right with serif, bold and sans spans in several
//!   sizes and colours, an "ffi" ligature, Hebrew, Arabic, Devanagari,
//!   Hangul, a combining accent and emoji sequences (font fallback through
//!   the bundled faces). Chords sit in a lane above each line.
//! - Block 1 has a right-to-left base direction with English inside.
//!
//! Input (card units):
//!
//! - A mouse or pen press in a block places the caret (Shift extends the
//!   selection) and dragging selects, across lines and direction changes.
//!   A touch tap places the caret; a touch that starts on the caret drags
//!   the selection's moving end. Other touches pan the chart as usual.
//! - With a block focused: arrows move (visually left and right, with a
//!   sticky column up and down), Home and End go to the line's logical start
//!   and end, Shift extends; Ctrl or Cmd with Left/Right acts as Home/End and
//!   with Up/Down goes to the block's start or end; Ctrl or Cmd+A selects
//!   the block. Typing inserts, Backspace and Delete remove a grapheme or the
//!   selection, Enter breaks the line, Ctrl or Cmd+Z undoes and Shift+Z or
//!   Y redoes. Escape leaves the text.
//! - An input method composes in the focused block ([TextEdit]): the preedit
//!   stands underlined in the text, the clause being converted with a
//!   thicker line, and only the commit is an undo step.
//!
//! The caret does not blink: an idle card asks for no frames.

use stavro_application::caret::{move_caret, Motion};
use stavro_application::{
    Event, Modifiers, PointerId, PointerKind, PointerPhase, PointerSample, Reply, TextEdit,
    TextTarget,
};
use stavro_graphics::text_input::floor_boundary;
use stavro_graphics::{
    Affinity, Caret, Damage, Direction, FontId, Glyph, Paragraph, Path, PlacedRun, Point, Rect,
    Rgba, Stroke, TextError, TextMeasure, TextSpan, TextStyle, WordBreak,
};
use stavro_graphics_skia::fonts::bundled;
use std::ops::Range;
use std::rc::Rc;

/// Card size in card units.
pub const TEXT_CARD: (f64, f64) = (576., 440.);
/// Where the blocks start and how wide they wrap.
pub const BLOCK_LEFT: f64 = 108.;
const HINT_LEFT: f64 = 38.;
pub const BLOCK_TOP: f64 = 66.;
pub const PARA_WIDTH: f64 = 360.;
const BLOCK_GAP: f64 = 30.;
/// Room above each line of block 0 for its chords.
pub const CHORD_LANE: f64 = 18.;
pub const CHORD_SIZE: f64 = 12.;
/// Wrap width for a chord name: wide enough that one never wraps.
const CHORD_LINE: f64 = 1.0e4;
pub const CARET_WIDTH: f64 = 1.5;
/// A touch within this distance (card units) of the caret drags it.
pub const HANDLE_REACH: f64 = 14.;
/// Margin around a block's text that still counts as the block.
const BLOCK_MARGIN: f64 = 6.;
/// How far from its origin a glyph may draw, in ems.
const GLYPH_REACH: f64 = 1.5;

const PAPER: Rgba = [253, 251, 246, 255];
const MUTED: Rgba = [120, 104, 80, 255];
const INK_TEXT: Rgba = [32, 39, 47, 255];
const CHORD: Rgba = [176, 64, 24, 255];
pub const SELECTION: Rgba = [178, 208, 255, 255];
pub const CARET: Rgba = [20, 90, 220, 255];
const FOCUS_RING: Rgba = [120, 160, 230, 255];
const BLOCK_RULE: Rgba = [226, 218, 204, 255];

const BOLD_ALL: [FontId; 6] = [
    bundled::BOLD,
    bundled::KOREAN,
    bundled::HEBREW,
    bundled::ARABIC,
    bundled::DEVANAGARI,
    bundled::EMOJI,
];
const ITALIC_ALL: [FontId; 6] = [
    bundled::ITALIC,
    bundled::KOREAN,
    bundled::HEBREW,
    bundled::ARABIC,
    bundled::DEVANAGARI,
    bundled::EMOJI,
];

/// The demo's character styles. Each names a face list (with fallback), a
/// size and a colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Style {
    Serif,
    Bold,
    Body,
    Script,
    Italic,
}

impl Style {
    pub fn text_style(self) -> TextStyle<'static> {
        let (fonts, size): (&'static [FontId], f64) = match self {
            Style::Serif => (&bundled::SERIF_ALL_SCRIPTS, 24.),
            Style::Bold => (&BOLD_ALL, 18.),
            Style::Body => (&bundled::ALL_SCRIPTS, 18.),
            Style::Script => (&bundled::ALL_SCRIPTS, 21.),
            Style::Italic => (&ITALIC_ALL, 17.),
        };
        TextStyle { fonts, size }
    }

    pub fn color(self) -> Rgba {
        match self {
            Style::Serif => [20, 30, 90, 255],
            Style::Bold => [160, 30, 30, 255],
            Style::Body => [24, 24, 24, 255],
            Style::Script => [0, 96, 48, 255],
            Style::Italic => [90, 40, 120, 255],
        }
    }
}

/// The text of one block: a string, styled spans covering it in order and
/// chords over byte offsets. Pure data, edited only by [Doc::replace].
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub text: String,
    pub spans: Vec<(Range<usize>, Style)>,
    /// Chord name over the grapheme starting at the byte.
    pub chords: Vec<(usize, String)>,
}

impl Doc {
    /// A document from `(text, style)` pieces.
    pub fn from_pieces(pieces: &[(&str, Style)]) -> Self {
        let mut doc = Doc {
            text: String::new(),
            spans: Vec::new(),
            chords: Vec::new(),
        };
        for (t, s) in pieces {
            let a = doc.text.len();
            doc.text.push_str(t);
            doc.spans.push((a..doc.text.len(), *s));
        }
        doc.merge();
        doc
    }

    /// The style new text at `offset` takes: that of the character before
    /// it, or at the very start the first character's.
    pub fn style_at(&self, offset: usize) -> Style {
        self.spans
            .iter()
            .find(|(r, _)| r.start < offset && offset <= r.end)
            .or(self.spans.first())
            .map_or(Style::Body, |(_, s)| *s)
    }

    /// Replace the bytes `range` with `with` in style `style`. Spans and
    /// chords move with the text; a chord whose syllable is deleted goes.
    pub fn replace(&mut self, range: Range<usize>, with: &str, style: Style) {
        let (a, b) = (range.start, range.end);
        let shift = |o: usize| o + with.len() - (b - a);
        let mut out = Vec::new();
        for (r, s) in &self.spans {
            if r.start < a {
                out.push((r.start..r.end.min(a), *s));
            }
            if r.end > b {
                out.push((shift(r.start.max(b))..shift(r.end), *s));
            }
        }
        if !with.is_empty() {
            out.push((a..a + with.len(), style));
        }
        out.sort_by_key(|(r, _)| r.start);
        self.spans = out;
        self.merge();
        self.chords.retain(|(o, _)| a == b || !(a..b).contains(o));
        for (o, _) in &mut self.chords {
            if *o >= b {
                *o = shift(*o);
            }
        }
        self.text.replace_range(a..b, with);
    }

    fn merge(&mut self) {
        let mut out: Vec<(Range<usize>, Style)> = Vec::new();
        for (r, s) in self.spans.drain(..) {
            if r.is_empty() {
                continue;
            }
            match out.last_mut() {
                Some((l, ls)) if *ls == s && l.end == r.start => l.end = r.end,
                _ => out.push((r, s)),
            }
        }
        self.spans = out;
    }

    pub fn text_spans(&self) -> Vec<TextSpan<'static>> {
        self.spans
            .iter()
            .map(|(r, s)| TextSpan {
                range: r.clone(),
                style: s.text_style(),
                color: s.color(),
            })
            .collect()
    }
}

/// The two blocks the card starts with.
pub fn initial_docs() -> [(Direction, Doc); 2] {
    let mut first = Doc::from_pieces(&[
        ("Find the ", Style::Serif),
        ("official", Style::Bold),
        (" 120 BPM set: ", Style::Body),
        (
            "שלום עולם, مرحبا, कि, 한글, e\u{301}, \
             👩\u{200D}👩\u{200D}👧\u{200D}👦 👍🏽 ",
            Style::Script,
        ),
        ("and sing it once more.", Style::Italic),
    ]);
    for (word, chord) in [
        ("Find", "G"),
        ("official", "C"),
        ("set", "D7"),
        ("שלום", "Em"),
        ("한글", "Am"),
        ("sing", "G"),
    ] {
        let at = first.text.find(word).expect("chord word in the text");
        first.chords.push((at, chord.to_owned()));
    }
    let second = Doc::from_pieces(&[
        ("שיר הערב: ", Style::Script),
        ("Amazing Grace", Style::Bold),
        (
            " בגרסה 2, שורה ארוכה שעוברת לשורה הבאה ונבחרת כולה.",
            Style::Script,
        ),
    ]);
    [(Direction::Ltr, first), (Direction::Rtl, second)]
}

/// One laid-out block.
#[derive(Debug, Clone)]
pub struct Block {
    pub base: Direction,
    pub doc: Doc,
    /// Top-left of the paragraph in card units.
    pub origin: Point,
    pub para: Paragraph,
    chords: Vec<(PlacedRun, Rect)>,
    lanes: bool,
}

impl Block {
    /// The block's box in card units (its text plus a small margin).
    pub fn bounds(&self) -> Rect {
        Rect(
            self.origin.0 - BLOCK_MARGIN,
            self.origin.1 - BLOCK_MARGIN,
            PARA_WIDTH + 2. * BLOCK_MARGIN,
            self.para.height + 2. * BLOCK_MARGIN,
        )
    }

    /// A card point in paragraph coordinates.
    pub fn local(&self, at: Point) -> Point {
        Point(at.0 - self.origin.0, at.1 - self.origin.1)
    }

    /// Chord runs and their boxes in card units.
    pub fn chords(&self) -> &[(PlacedRun, Rect)] {
        &self.chords
    }
}

/// What an undo step restores.
#[derive(Debug, Clone)]
struct Snapshot {
    block: usize,
    doc: Doc,
    anchor: Caret,
    caret: Caret,
}

/// An open composition.
#[derive(Debug, Clone)]
struct Composing {
    /// The block before the composition: every preedit starts from it.
    base: Snapshot,
    /// The preedit's bytes in the block's text (empty while none can show).
    marked: Range<usize>,
    /// The clause being converted (empty at a caret).
    clause: Range<usize>,
}

/// Why the last edit was refused (shown on the card).
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// No bundled face covers a typed character.
    MissingGlyph(char),
    /// The demo keeps at least one character in each block.
    KeepOne,
    /// The host gave the card no text measure, so it cannot re-lay out.
    ReadOnly,
}

pub struct TextCard {
    measure: Option<Rc<dyn TextMeasure>>,
    hint_fonts: Vec<FontId>,
    heading: Vec<PlacedRun>,
    hints: Vec<PlacedRun>,
    status: Vec<PlacedRun>,
    pub blocks: Vec<Block>,
    pub focus: Option<usize>,
    /// The fixed end of the selection and the moving end (the caret).
    pub anchor: Caret,
    pub caret: Caret,
    goal: Option<f64>,
    drag: Option<PointerId>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Consecutive typed characters share one undo step.
    typing: bool,
    composing: Option<Composing>,
    pub notice: Option<Notice>,
    /// Paragraph layouts since construction (each block counts once per
    /// change; pointer and caret work never re-lays out).
    pub layouts: u64,
}

/// The parts of the card that input changes, as drawn.
struct Drawn {
    /// Each block's ring, and whether it is the focused one.
    rings: Vec<(Rect, bool)>,
    /// The caret, the selection and the preedit's underlines.
    marks: Vec<Rect>,
    /// Text, chords and the status line.
    runs: Vec<Run>,
}

/// One drawn run: face, size, colour, positioned glyphs.
type Run = (FontId, f64, Rgba, Vec<Glyph>);

impl Drawn {
    /// Where the two draw something the other does not.
    fn changed(&self, now: &Drawn) -> Damage {
        fn differing<'a, T: PartialEq>(a: &'a [T], b: &'a [T]) -> impl Iterator<Item = &'a T> {
            let gone = a.iter().filter(|x| !b.contains(x));
            gone.chain(b.iter().filter(|x| !a.contains(x)))
        }
        let rings = differing(&self.rings, &now.rings).map(|(r, _)| Damage::rect(*r, 1.));
        let marks = differing(&self.marks, &now.marks).map(|r| Damage::rect(*r, 0.));
        let runs = differing(&self.runs, &now.runs).map(|(_, size, _, glyphs)| {
            Damage::around(glyphs.iter().map(|g| g.baseline), size * GLYPH_REACH)
        });
        rings
            .chain(marks)
            .chain(runs)
            .fold(Damage::NONE, Damage::union)
    }
}

fn redraw() -> Reply {
    Reply {
        handled: true,
        redraw: true,
        ..Reply::default()
    }
}

impl TextCard {
    pub fn new(hint_fonts: &[FontId], measure: &dyn TextMeasure) -> Result<Self, TextError> {
        let mut heading = Vec::new();
        let mut hints = Vec::new();
        let style = |size| TextStyle {
            fonts: hint_fonts,
            size,
        };
        for l in &measure
            .layout("M8 · Rich text", style(15.), f64::INFINITY)?
            .lines
        {
            l.place_into(Point(14., 26.), &mut heading);
        }
        let mut y = 44.;
        for line in [
            "Press 8 to come here. Click between letters, drag or Shift+click to select.",
            "Arrows, Home, End; Shift extends. Type, Backspace, Enter; Ctrl/Cmd+Z undoes.",
        ] {
            for l in &measure.layout(line, style(10.), f64::INFINITY)?.lines {
                l.place_into(Point(HINT_LEFT, y), &mut hints);
            }
            y += 13.;
        }
        let blocks = initial_docs()
            .into_iter()
            .enumerate()
            .map(|(i, (base, doc))| Block {
                base,
                doc,
                origin: Point(BLOCK_LEFT, BLOCK_TOP),
                para: Paragraph::default(),
                chords: Vec::new(),
                lanes: i == 0,
            })
            .collect();
        let mut card = TextCard {
            measure: None,
            hint_fonts: hint_fonts.to_vec(),
            heading,
            hints,
            status: Vec::new(),
            blocks,
            focus: None,
            anchor: Caret::default(),
            caret: Caret::default(),
            goal: None,
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
            typing: false,
            composing: None,
            notice: None,
            layouts: 0,
        };
        for i in 0..card.blocks.len() {
            card.lay_block(i, measure)?;
        }
        card.place_blocks(measure)?;
        card.lay_status(measure)?;
        Ok(card)
    }

    /// Give the card the measure it re-lays text out with after an edit.
    /// Without one the text is selectable but read-only.
    pub fn set_measure(&mut self, measure: Rc<dyn TextMeasure>) {
        self.measure = Some(measure);
    }

    pub fn editable(&self) -> bool {
        self.measure.is_some()
    }

    fn lay_block(&mut self, i: usize, measure: &dyn TextMeasure) -> Result<(), TextError> {
        let b = &mut self.blocks[i];
        let mut para = measure.paragraph_with(
            &b.doc.text,
            &b.doc.text_spans(),
            b.base,
            PARA_WIDTH,
            WordBreak::KeepAll,
        )?;
        self.layouts += 1;
        if b.lanes {
            // A chord lane above every line: lines move down; a point in a
            // lane still hits the line below it (hits use line bottoms).
            for (n, l) in para.lines.iter_mut().enumerate() {
                let d = (n + 1) as f64 * CHORD_LANE;
                l.top += d;
                l.bottom += d;
                l.baseline += d;
            }
            para.height += para.lines.len() as f64 * CHORD_LANE;
        }
        b.para = para;
        Ok(())
    }

    /// Stack the blocks and place the chords from the paragraphs' carets.
    fn place_blocks(&mut self, measure: &dyn TextMeasure) -> Result<(), TextError> {
        let mut y = BLOCK_TOP;
        for b in &mut self.blocks {
            b.origin = Point(BLOCK_LEFT, y);
            y += b.para.height + BLOCK_GAP;
            b.chords.clear();
            for (at, name) in &b.doc.chords {
                // Shaped as a one-span paragraph: the same measurement (and
                // the same whole-font-unit positions on every target) as the
                // text it sits over.
                let span = TextSpan {
                    range: 0..name.len(),
                    style: TextStyle {
                        fonts: &self.hint_fonts,
                        size: CHORD_SIZE,
                    },
                    color: CHORD,
                };
                let chord = measure.paragraph(name, &[span], Direction::Ltr, CHORD_LINE)?;
                let Some(line) = chord.lines.first() else {
                    continue;
                };
                let (ascent, descent) = (line.baseline - line.top, line.bottom - line.baseline);
                let Some(c) = b.para.caret_rect(Caret::downstream(*at)) else {
                    continue;
                };
                // Over the syllable's start: its left edge for left-to-right
                // text, its right edge (chord ending there) for right-to-left.
                let rtl = b
                    .para
                    .graphemes
                    .iter()
                    .find(|g| g.range.start == *at)
                    .is_some_and(|g| g.rtl);
                let x = b.origin.0 + if rtl { c.x - line.width } else { c.x };
                let baseline = b.origin.1 + c.top - descent - 0.5;
                let bounds = Rect(x, baseline - ascent, line.width, ascent + descent);
                let origin = Point(x - line.left, baseline - line.baseline);
                b.chords
                    .extend(chord.placed(origin).into_iter().map(|(r, _)| (r, bounds)));
            }
        }
        Ok(())
    }

    fn lay_status(&mut self, measure: &dyn TextMeasure) -> Result<(), TextError> {
        let text = self.status_text();
        let style = TextStyle {
            fonts: &self.hint_fonts,
            size: 10.,
        };
        self.status.clear();
        for l in &measure.layout(&text, style, f64::INFINITY)?.lines {
            l.place_into(Point(HINT_LEFT, TEXT_CARD.1 - 16.), &mut self.status);
        }
        Ok(())
    }

    /// The status line: caret, affinity, selection, undo depth, notice.
    pub fn status_text(&self) -> String {
        let mut s = match self.focus {
            None => "Not focused".to_owned(),
            Some(b) => {
                let aff = match self.caret.affinity {
                    Affinity::Upstream => "upstream",
                    Affinity::Downstream => "downstream",
                };
                let sel = self.selection();
                let line = self.blocks[b]
                    .para
                    .caret_rect(self.caret)
                    .map_or(0, |r| r.line + 1);
                let mut s = format!(
                    "Block {} · caret {} {aff} · line {line}",
                    b + 1,
                    self.caret.offset
                );
                if !sel.is_empty() {
                    s += &format!(" · selected {}–{}", sel.start, sel.end);
                }
                s
            }
        };
        s += &format!(" · undo {} · redo {}", self.undo.len(), self.redo.len());
        match &self.notice {
            Some(Notice::MissingGlyph(c)) => {
                s += &format!(" · no bundled face has U+{:04X}", *c as u32)
            }
            Some(Notice::KeepOne) => s += " · a block keeps one character",
            Some(Notice::ReadOnly) => s += " · read-only (no measure)",
            None => {}
        }
        s
    }

    fn refresh_status(&mut self) {
        if let Some(m) = self.measure.clone() {
            // The status line uses only covered characters; a failure here
            // would be a bundled-font bug, so keep the old line visibly.
            let _ = self.lay_status(m.as_ref());
        }
    }

    /// The selected byte range of the focused block (empty when collapsed).
    pub fn selection(&self) -> Range<usize> {
        let (a, b) = (self.anchor.offset, self.caret.offset);
        a.min(b)..a.max(b)
    }

    pub fn focused(&self) -> bool {
        self.focus.is_some()
    }

    pub fn undo_depth(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    /// Leave the text. Returns a redraw if it had focus.
    pub fn unfocus(&mut self) -> Reply {
        self.tracked(Self::leave)
    }

    fn leave(&mut self) -> Reply {
        self.finish();
        self.drag = None;
        if self.focus.take().is_some() {
            self.typing = false;
            self.refresh_status();
            redraw()
        } else {
            Reply::default()
        }
    }

    /// Focus block `b` with the caret (and a collapsed selection) at `c`.
    pub fn place(&mut self, b: usize, c: Caret) {
        self.finish();
        let para = &self.blocks[b].para;
        let c = para
            .caret(c)
            .unwrap_or(Caret::downstream(para.snap(c.offset)));
        self.focus = Some(b);
        self.caret = c;
        self.anchor = c;
        self.goal = None;
        self.typing = false;
    }

    /// Select `range` in block `b` (the caret at its end).
    pub fn select(&mut self, b: usize, range: Range<usize>) {
        self.place(b, Caret::downstream(range.start));
        let para = &self.blocks[b].para;
        let end = para.snap(range.end);
        self.caret = para
            .caret(Caret::upstream(end))
            .unwrap_or(Caret::downstream(end));
        self.refresh_status();
    }

    pub fn block_at(&self, at: Point) -> Option<usize> {
        self.blocks.iter().position(|b| {
            let r = b.bounds();
            at.0 >= r.0 && at.0 <= r.0 + r.2 && at.1 >= r.1 && at.1 <= r.1 + r.3
        })
    }

    /// The caret bar in card units.
    pub fn caret_box(&self) -> Option<Rect> {
        let b = &self.blocks[self.focus?];
        let r = b.para.caret_rect(self.caret)?;
        Some(Rect(
            b.origin.0 + r.x - CARET_WIDTH / 2.,
            b.origin.1 + r.top,
            CARET_WIDTH,
            r.bottom - r.top,
        ))
    }

    /// Selection rectangles in card units.
    pub fn selection_boxes(&self) -> Vec<Rect> {
        let Some(i) = self.focus else {
            return Vec::new();
        };
        let b = &self.blocks[i];
        b.para
            .selection_rects(self.selection())
            .into_iter()
            .map(|r| Rect(r.0 + b.origin.0, r.1 + b.origin.1, r.2, r.3))
            .collect()
    }

    /// Boxes of a byte range of the focused block in card units: one per
    /// run on each line, or the caret there when the range is empty.
    pub fn range_boxes(&self, range: Range<usize>) -> Vec<Rect> {
        let Some(i) = self.focus else {
            return Vec::new();
        };
        let b = &self.blocks[i];
        let at = b.para.snap(range.start);
        let boxes = if b.para.snap(range.end) > at {
            b.para.selection_rects(range)
        } else {
            let caret = b.para.caret_rect(Caret::downstream(at));
            caret
                .or_else(|| b.para.caret_rect(Caret::upstream(at)))
                .map(|r| Rect(r.x - CARET_WIDTH / 2., r.top, CARET_WIDTH, r.bottom - r.top))
                .into_iter()
                .collect()
        };
        boxes
            .into_iter()
            .map(|r| Rect(r.0 + b.origin.0, r.1 + b.origin.1, r.2, r.3))
            .collect()
    }

    /// The offset in the focused block nearest a card point.
    pub fn offset_near(&self, at: Point) -> Option<usize> {
        let b = &self.blocks[self.focus?];
        Some(b.para.hit(b.local(at)).offset)
    }

    fn near_caret(&self, b: usize, at: Point) -> bool {
        self.focus == Some(b)
            && self.caret_box().is_some_and(|r| {
                (at.0 - (r.0 + r.2 / 2.)).abs() <= HANDLE_REACH
                    && at.1 >= r.1 - HANDLE_REACH
                    && at.1 <= r.1 + r.3 + HANDLE_REACH
            })
    }

    /// What an event can change on the card.
    fn drawn(&self) -> Drawn {
        let ring = |(i, b): (usize, &Block)| (b.bounds(), self.focus == Some(i));
        let run = |r: &PlacedRun, color| (r.font, r.size, color, r.glyphs.clone());
        let mut runs: Vec<Run> = Vec::new();
        for b in &self.blocks {
            runs.extend(b.para.placed(b.origin).iter().map(|(r, c)| run(r, *c)));
            runs.extend(b.chords.iter().map(|(r, _)| run(r, CHORD)));
        }
        runs.extend(self.status.iter().map(|r| run(r, MUTED)));
        let mut marks = self.selection_boxes();
        marks.extend(self.caret_box());
        marks.extend(self.underlines());
        Drawn {
            rings: self.blocks.iter().enumerate().map(ring).collect(),
            marks,
            runs,
        }
    }

    /// Run `f`, whose repaint covers what it changed, in card units.
    fn tracked(&mut self, f: impl FnOnce(&mut Self) -> Reply) -> Reply {
        let before = self.drawn();
        let r = f(self);
        r.map_damage(|_| before.changed(&self.drawn()))
    }

    /// One event in card units; so is the reply's damage.
    pub fn input(&mut self, event: Event<'_>) -> Reply {
        self.tracked(|card| card.take(event))
    }

    fn take(&mut self, event: Event<'_>) -> Reply {
        match event {
            Event::Pointer(s) => self.pointer(s),
            Event::Click(at) => match self.block_at(at) {
                Some(b) => {
                    let c = self.blocks[b].para.hit(self.blocks[b].local(at));
                    self.place(b, c);
                    self.notice = None;
                    self.refresh_status();
                    redraw()
                }
                None => Reply::default(),
            },
            Event::Key(k) => self.key(k, Modifiers::NONE),
            Event::ModifiedKey { key, modifiers } => self.key(key, modifiers),
            Event::Text(edit) => self.text_edit(edit),
            _ => Reply::default(),
        }
    }

    fn pointer(&mut self, s: PointerSample) -> Reply {
        match s.phase {
            PointerPhase::Down => {
                let Some(b) = self.block_at(s.at) else {
                    return Reply::default();
                };
                let hit = self.blocks[b].para.hit(self.blocks[b].local(s.at));
                if s.kind == PointerKind::Touch {
                    // A touch on the caret drags it; others are the chart's
                    // (pan, or a tap that comes back as a click).
                    if !self.near_caret(b, s.at) {
                        return Reply::default();
                    }
                } else if self.focus != Some(b) || !s.modifiers.shift {
                    self.place(b, hit);
                }
                self.finish();
                self.focus = Some(b);
                self.caret = hit;
                self.goal = None;
                self.typing = false;
                self.notice = None;
                self.drag = Some(s.id);
                self.refresh_status();
                Reply {
                    capture: true,
                    ..redraw()
                }
            }
            PointerPhase::Move if self.drag == Some(s.id) => {
                let Some(b) = self.focus else {
                    return Reply::default();
                };
                let hit = self.blocks[b].para.hit(self.blocks[b].local(s.at));
                if hit == self.caret {
                    return Reply {
                        handled: true,
                        ..Reply::default()
                    };
                }
                self.caret = hit;
                self.refresh_status();
                redraw()
            }
            PointerPhase::Up | PointerPhase::Cancel if self.drag == Some(s.id) => {
                self.drag = None;
                Reply {
                    handled: true,
                    ..Reply::default()
                }
            }
            _ => Reply::default(),
        }
    }

    /// A key the text uses ends an open composition; any other changes nothing.
    fn key(&mut self, key: &str, m: Modifiers) -> Reply {
        let Some(b) = self.focus else {
            return Reply::default();
        };
        let motion = match (key, m.command) {
            ("ArrowLeft", false) => Some(Motion::Left),
            ("ArrowRight", false) => Some(Motion::Right),
            ("ArrowUp", false) => Some(Motion::Up),
            ("ArrowDown", false) => Some(Motion::Down),
            ("Home", _) | ("ArrowLeft", true) => Some(Motion::LineStart),
            ("End", _) | ("ArrowRight", true) => Some(Motion::LineEnd),
            ("ArrowUp", true) => Some(Motion::Start),
            ("ArrowDown", true) => Some(Motion::End),
            _ => None,
        };
        if let Some(motion) = motion {
            if m.alt {
                return Reply::default();
            }
            self.finish();
            self.notice = None;
            self.typing = false;
            self.travel(b, motion, m.shift);
            self.refresh_status();
            return redraw();
        }
        if m.command && !m.alt {
            return match key.to_ascii_lowercase().as_str() {
                "z" if m.shift => self.redo(),
                "z" => self.undo(),
                "y" => self.redo(),
                "a" => {
                    let len = self.blocks[b].doc.text.len();
                    self.select(b, 0..len);
                    redraw()
                }
                _ => Reply::default(),
            };
        }
        if m.alt {
            return Reply::default();
        }
        match key {
            "Escape" => self.leave(),
            "Backspace" | "Delete" => {
                self.finish();
                let sel = self.selection();
                let range = if !sel.is_empty() {
                    sel
                } else {
                    let o = self.caret.offset;
                    let g = self.blocks[b].para.graphemes.iter().find(|g| {
                        if key == "Backspace" {
                            g.range.end == o
                        } else {
                            g.range.start == o
                        }
                    });
                    match g {
                        Some(g) => g.range.clone(),
                        None => return redraw(),
                    }
                };
                self.typing = false;
                self.edit(b, range, "")
            }
            "Enter" => {
                self.finish();
                self.typing = false;
                self.edit(b, self.selection(), "\n")
            }
            k if k.chars().count() == 1 && !k.chars().all(char::is_control) => {
                self.finish();
                self.type_char(b, self.selection(), k)
            }
            _ => Reply::default(),
        }
    }

    /// Insert one typed character; a run of them is one undo step.
    fn type_char(&mut self, b: usize, range: Range<usize>, ch: &str) -> Reply {
        let r = self.edit(b, range, ch);
        self.typing = r.redraw && self.notice.is_none();
        r
    }

    /// One change from an input method.
    fn text_edit(&mut self, edit: TextEdit<'_>) -> Reply {
        let quiet = Reply {
            handled: true,
            ..Reply::default()
        };
        let Some(b) = self.focus else {
            return Reply::default();
        };
        match edit {
            TextEdit::Preedit { text, cursor } => self.preedit(b, text, cursor),
            TextEdit::Commit { text, replace } => self.commit(b, text, replace),
            TextEdit::Finish if self.finish() => {
                self.refresh_status();
                redraw()
            }
            TextEdit::Finish => quiet,
            TextEdit::Select { anchor, caret } => {
                let inside = self
                    .marked()
                    .is_some_and(|m| m.start <= anchor.min(caret) && anchor.max(caret) <= m.end);
                if !inside {
                    self.finish();
                }
                let para = &self.blocks[b].para;
                let at = |o: usize| {
                    let o = para.snap(o);
                    para.caret(Caret::downstream(o))
                        .unwrap_or(Caret::upstream(o))
                };
                let next = (at(anchor), at(caret));
                if inside && (self.anchor.offset, self.caret.offset) == (anchor, caret) {
                    return quiet;
                }
                (self.anchor, self.caret) = next;
                self.goal = None;
                self.typing = false;
                self.refresh_status();
                redraw()
            }
        }
    }

    /// The preedit's bytes in the focused block.
    pub fn marked(&self) -> Option<Range<usize>> {
        self.composing
            .as_ref()
            .map(|c| c.marked.clone())
            .filter(|m| !m.is_empty())
    }

    fn preedit(&mut self, b: usize, text: &str, cursor: Option<(usize, usize)>) -> Reply {
        if self.measure.is_none() {
            self.notice = Some(Notice::ReadOnly);
            return redraw();
        }
        let base = match self.composing.take() {
            Some(c) => c.base,
            None if text.is_empty() => {
                return Reply {
                    handled: true,
                    ..Reply::default()
                }
            }
            None => self.snapshot(b),
        };
        // `typing` stays: committed syllables undo together, as typed letters do.
        self.notice = None;
        self.goal = None;
        self.reset(&base);
        if text.is_empty() {
            let _ = self.relayout(b);
            self.refresh_status();
            return redraw();
        }
        let range = self.selection();
        let style = self.blocks[b].doc.style_at(range.start);
        self.blocks[b].doc.replace(range.clone(), text, style);
        let (mut marked, mut clause) = (range.start..range.start + text.len(), 0..0);
        if let Err(e) = self.relayout(b) {
            // Show the text without the preedit; the composition goes on.
            self.refuse(e, &base);
            marked = range.start..range.start;
        } else {
            let (from, to) = cursor.unwrap_or((text.len(), text.len()));
            let para = &self.blocks[b].para;
            let at = |o| para.snap(range.start + floor_boundary(text, o));
            clause = at(from.min(to))..at(from.max(to));
            let caret = Caret::downstream(at(to));
            let caret = para.caret(caret).unwrap_or(caret);
            (self.anchor, self.caret) = (caret, caret);
        }
        self.composing = Some(Composing {
            base,
            marked,
            clause,
        });
        self.refresh_status();
        redraw()
    }

    fn commit(&mut self, b: usize, text: &str, replace: Option<(usize, usize)>) -> Reply {
        // Line breaks as the text stores them, and no other controls.
        let text: String = text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .chars()
            .filter(|c| *c == '\n' || !c.is_control())
            .collect();
        let range = match replace {
            Some((from, to)) => {
                self.finish();
                let para = &self.blocks[b].para;
                para.snap(from.min(to))..para.snap(from.max(to))
            }
            None => {
                if let Some(c) = self.composing.take() {
                    self.reset(&c.base);
                    if text.is_empty() {
                        let _ = self.relayout(b);
                    }
                }
                self.selection()
            }
        };
        if text != "\n" && text.chars().count() == 1 {
            return self.type_char(b, range, &text);
        }
        self.typing = false;
        self.edit(b, range, &text)
    }

    /// End a composition with the text as it stands: one undo step. True if
    /// one was open.
    fn finish(&mut self) -> bool {
        let Some(c) = self.composing.take() else {
            return false;
        };
        self.typing = false;
        if !c.marked.is_empty() {
            self.undo.push(c.base);
            self.redo.clear();
        }
        true
    }

    /// Put a block's text and selection back (the caller lays it out).
    fn reset(&mut self, s: &Snapshot) {
        self.blocks[s.block].doc = s.doc.clone();
        (self.anchor, self.caret) = (s.anchor, s.caret);
    }

    /// Never show a layout that failed: put the text back and say why.
    fn refuse(&mut self, e: TextError, before: &Snapshot) {
        self.reset(before);
        let _ = self.relayout(before.block);
        self.notice = Some(match e {
            TextError::MissingGlyph { ch, .. } => Notice::MissingGlyph(ch),
            _ => Notice::ReadOnly,
        });
    }

    /// What an input method edits, with the candidate box in card units.
    pub fn target(&self) -> Option<TextTarget> {
        let b = &self.blocks[self.focus?];
        self.measure.as_ref()?;
        let clause = self.composing.as_ref().map(|c| c.clause.clone());
        // The clause's first line: a candidate window opens at its start.
        let candidate = clause
            .and_then(|c| b.para.selection_rects(c).first().copied())
            .map(|r| Rect(r.0 + b.origin.0, r.1 + b.origin.1, r.2, r.3))
            .or_else(|| self.caret_box())?;
        Some(TextTarget {
            value: b.doc.text.clone(),
            anchor: self.anchor.offset,
            caret: self.caret.offset,
            marked: self.marked().map(|m| (m.start, m.end)),
            candidate,
        })
    }

    /// The preedit's underlines in card units, the clause's thicker.
    pub fn underlines(&self) -> Vec<Rect> {
        let (Some(c), Some(b)) = (&self.composing, self.focus) else {
            return Vec::new();
        };
        let b = &self.blocks[b];
        [(&c.marked, 1.), (&c.clause, 2.)]
            .into_iter()
            .flat_map(|(range, h)| {
                b.para
                    .selection_rects(range.clone())
                    .into_iter()
                    .map(move |r| Rect(r.0 + b.origin.0, r.1 + r.3 + b.origin.1 - h, r.2, h))
            })
            .collect()
    }

    fn travel(&mut self, b: usize, motion: Motion, extend: bool) {
        let para = &self.blocks[b].para;
        let sel = self.selection();
        if !extend && !sel.is_empty() && matches!(motion, Motion::Left | Motion::Right) {
            // Collapse to the visually left or right end of the selection.
            let key = |c: Caret| para.caret_rect(c).map(|r| (r.line, r.x));
            let (a, c) = (key(self.anchor), key(self.caret));
            let left_is_anchor = a.zip(c).is_some_and(|(a, c)| a < c);
            let pick = if (motion == Motion::Left) == left_is_anchor {
                self.anchor
            } else {
                self.caret
            };
            self.caret = pick;
            self.anchor = pick;
            self.goal = None;
            return;
        }
        let goal = if matches!(motion, Motion::Up | Motion::Down) {
            self.goal
        } else {
            None
        };
        let (c, g) = move_caret(para, self.caret, motion, goal);
        self.caret = c;
        self.goal = g;
        if !extend {
            self.anchor = c;
        }
    }

    fn snapshot(&self, b: usize) -> Snapshot {
        Snapshot {
            block: b,
            doc: self.blocks[b].doc.clone(),
            anchor: self.anchor,
            caret: self.caret,
        }
    }

    /// Re-lay out block `b` and the card after its text changed.
    fn relayout(&mut self, b: usize) -> Result<(), TextError> {
        let m = self.measure.clone().ok_or(TextError::InvalidStyle)?;
        self.lay_block(b, m.as_ref())?;
        self.place_blocks(m.as_ref())
    }

    /// Replace `range` of block `b` with `with`; the caret ends after it.
    fn edit(&mut self, b: usize, range: Range<usize>, with: &str) -> Reply {
        if self.measure.is_none() {
            self.notice = Some(Notice::ReadOnly);
            return redraw();
        }
        if range.is_empty() && with.is_empty() {
            return redraw();
        }
        if self.blocks[b].doc.text.len() - range.len() + with.len() == 0 {
            self.notice = Some(Notice::KeepOne);
            self.refresh_status();
            return redraw();
        }
        let before = self.snapshot(b);
        let style = self.blocks[b].doc.style_at(range.start);
        self.blocks[b].doc.replace(range.clone(), with, style);
        if let Err(e) = self.relayout(b) {
            self.refuse(e, &before);
            self.typing = false;
            self.refresh_status();
            return redraw();
        }
        if !(self.typing && with.chars().count() == 1 && range.is_empty()) {
            self.undo.push(before);
        }
        self.redo.clear();
        self.notice = None;
        let end = range.start + with.len();
        let para = &self.blocks[b].para;
        let c = para
            .caret(Caret::upstream(end))
            .unwrap_or(Caret::downstream(para.snap(end)));
        self.caret = c;
        self.anchor = c;
        self.goal = None;
        self.refresh_status();
        redraw()
    }

    fn restore(&mut self, s: Snapshot) -> Snapshot {
        let current = self.snapshot(s.block);
        self.blocks[s.block].doc = s.doc;
        // The snapshot laid out before, so it lays out again.
        let _ = self.relayout(s.block);
        self.focus = Some(s.block);
        self.anchor = s.anchor;
        self.caret = s.caret;
        self.goal = None;
        self.typing = false;
        self.notice = None;
        current
    }

    pub fn undo(&mut self) -> Reply {
        self.finish();
        let Some(s) = self.undo.pop() else {
            return redraw();
        };
        let cur = self.restore(s);
        self.redo.push(cur);
        self.refresh_status();
        redraw()
    }

    pub fn redo(&mut self) -> Reply {
        self.finish();
        let Some(s) = self.redo.pop() else {
            return redraw();
        };
        let cur = self.restore(s);
        self.undo.push(cur);
        self.refresh_status();
        redraw()
    }

    /// Draw the card in card units.
    pub fn render(&self, p: &mut dyn stavro_graphics::Painter) {
        let card = Path::rounded_rect(Rect(0., 0., TEXT_CARD.0, TEXT_CARD.1), 10.);
        p.fill_path(&card, &PAPER.into());
        for run in &self.heading {
            run.draw(p, MUTED);
        }
        for run in &self.hints {
            run.draw(p, INK_TEXT);
        }
        for (i, b) in self.blocks.iter().enumerate() {
            let ring = if self.focus == Some(i) {
                FOCUS_RING
            } else {
                BLOCK_RULE
            };
            p.stroke_path(
                &Path::rounded_rect(b.bounds(), 4.),
                &Stroke::new(0.75),
                &ring.into(),
            );
            if self.focus == Some(i) {
                for r in self.selection_boxes() {
                    p.fill(r, SELECTION);
                }
            }
            b.para.draw(p, b.origin);
            for (run, _) in &b.chords {
                run.draw(p, CHORD);
            }
        }
        for r in self.underlines() {
            p.fill(r, INK_TEXT);
        }
        if let Some(r) = self.caret_box() {
            p.fill(r, CARET);
        }
        for run in &self.status {
            run.draw(p, MUTED);
        }
    }
}
