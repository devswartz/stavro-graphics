//! What a font set says about itself and its glyphs: which set measured a
//! text, how a glyph is shaped, and where a fallback face was used.

use crate::{FontId, GlyphId, Rect};
use std::ops::Range;

/// Which fonts a text was measured with: the bytes of every face of a font
/// set, in order. Two sets made from the same bytes in the same order have
/// the same identity, also in different threads, so a worker can measure with
/// its own set and another thread can draw with its own. Any change of the
/// faces or their order gives another identity.
///
/// Compare it within one run of a program. Do not store it: another version
/// may compute it differently. It is no protection against bytes made to
/// collide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontSetId(u64);

impl FontSetId {
    /// An identity from a number the backend computed from the fonts.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
}

/// A text was measured with other fonts than those it is now used with. Its
/// glyph ids and positions mean nothing there: measure it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaleFonts {
    /// The fonts the text was measured with.
    pub measured: FontSetId,
    /// The fonts it met.
    pub current: FontSetId,
}

impl std::fmt::Display for StaleFonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the text was measured with other fonts ({:016x}, now {:016x})",
            self.measured.0, self.current.0
        )
    }
}

impl std::error::Error for StaleFonts {}

/// The size and place of one glyph at one font size, in logical units
/// relative to its origin on the baseline, x right and y down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphMetrics {
    /// The font's own advance width. Shaping may place the next glyph
    /// elsewhere (kerning, marks).
    pub advance: f64,
    /// The box of the glyph's outline; `None` when it draws nothing, like a
    /// space.
    pub ink: Option<Rect>,
}

impl GlyphMetrics {
    /// From the origin to the left edge of the ink.
    pub fn left_bearing(&self) -> Option<f64> {
        self.ink.map(|r| r.0)
    }
    /// From the right edge of the ink to the advance; negative where the
    /// glyph reaches beyond its advance.
    pub fn right_bearing(&self) -> Option<f64> {
        self.ink.map(|r| self.advance - (r.0 + r.2))
    }
}

/// Why the metrics of a run could not be given.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricsError {
    /// The run was measured with other fonts.
    StaleFonts(StaleFonts),
    /// The backend has no metrics for this glyph: an unknown font, a glyph
    /// the face does not have, or a backend without glyph metrics.
    UnknownGlyph {
        /// The run's font.
        font: FontId,
        /// The glyph.
        id: GlyphId,
    },
}

impl std::fmt::Display for MetricsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StaleFonts(e) => e.fmt(f),
            Self::UnknownGlyph { font, id } => write!(f, "no metrics for glyph {id} of {font:?}"),
        }
    }
}

impl std::error::Error for MetricsError {}

/// Text drawn with a fallback face, because the first face of its style has
/// no glyph for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Substitution {
    /// UTF-8 byte range of the text.
    pub range: Range<usize>,
    /// The first face of the style.
    pub requested: FontId,
    /// The face that was used.
    pub used: FontId,
}

/// Sort by place in the text and join neighbours with the same faces.
pub(crate) fn join(mut all: Vec<Substitution>) -> Vec<Substitution> {
    all.sort_by_key(|s| (s.range.start, s.range.end));
    let mut out: Vec<Substitution> = Vec::new();
    for s in all {
        match out.last_mut() {
            Some(l)
                if l.range.end >= s.range.start
                    && l.used == s.used
                    && l.requested == s.requested =>
            {
                l.range.end = l.range.end.max(s.range.end)
            }
            _ => out.push(s),
        }
    }
    out
}

/// The smallest rectangle around both.
pub(crate) fn union(a: Option<Rect>, b: Rect) -> Rect {
    let Some(a) = a else { return b };
    let (x, y) = (a.0.min(b.0), a.1.min(b.1));
    let (r, l) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
    Rect(x, y, r - x, l - y)
}

// Everything a worker thread takes in or hands back when it measures text.
// This does not compile if one of them stops being Send or Sync.
const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<crate::TextStyle<'static>>();
    shared::<crate::TextSpan<'static>>();
    shared::<crate::TextLayout>();
    shared::<crate::Paragraph>();
    shared::<crate::PlacedRun>();
    shared::<crate::TextError>();
    shared::<FontSetId>();
    shared::<StaleFonts>();
    shared::<GlyphMetrics>();
    shared::<MetricsError>();
    shared::<Substitution>();
};
