//! Text input from an input method: the composition model every host shares.
//!
//! A keyboard, an input method (IME), dictation or autocorrect changes text
//! in four ways, the variants of [TextEdit]. A host translates its native
//! callbacks into them and sends each as [crate::Event::Text]; the view owns
//! the text. In the other direction the host asks the view for its
//! [TextTarget] ([crate::View::text_target]): whether text is wanted, the
//! text and selection the input method may look at, and the rectangle its
//! candidate window goes beside.
//!
//! # Rules
//!
//! - Every offset is a UTF-8 byte offset. [utf16_from_utf8] and
//!   [utf8_from_utf16] convert for platforms that count UTF-16 units. A view
//!   rounds an offset inside a character down.
//! - Composed text (the preedit) stands in the text, where it wraps and
//!   shapes like any other, but it is provisional: each [TextEdit::Preedit]
//!   replaces the one before and an empty one takes it away, leaving the
//!   text and the selection as they were before the composition.
//! - [TextEdit::Commit] replaces the preedit, or the selection when there is
//!   none, and is one undo step. The preedits before it are not undo steps.
//! - A composition a view or host has to end by itself (focus moves, the
//!   pointer places the caret, a command runs) is finished, not dropped:
//!   [TextEdit::Finish] keeps the text the user sees. The host then resets
//!   its input method so the same text does not arrive again.

use crate::{Affine, Point, Rect};

/// One change from an input method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEdit<'a> {
    /// The provisional text now, replacing the previous one. Empty cancels
    /// the composition. `cursor` is the part the input method highlights, as
    /// byte offsets into `text`: a caret when both are equal, the clause
    /// being converted otherwise. `None` puts the caret at the end.
    Preedit {
        /// The preedit text.
        text: &'a str,
        /// Highlighted byte range of `text`.
        cursor: Option<(usize, usize)>,
    },
    /// Final text. `replace` names the bytes of the target's text it
    /// replaces (autocorrect, deleting around the caret); a composition is
    /// finished first. `None` is the preedit, else the selection.
    Commit {
        /// The text to insert.
        text: &'a str,
        /// Byte range of the target's text to replace.
        replace: Option<(usize, usize)>,
    },
    /// Keep the preedit as it stands and end the composition.
    Finish,
    /// Move the selection: its fixed end and the caret. Inside the preedit
    /// the composition goes on, elsewhere it is finished.
    Select {
        /// The fixed end, a UTF-8 byte offset.
        anchor: usize,
        /// The moving end, a UTF-8 byte offset.
        caret: usize,
    },
}

/// Where typed and composed text goes now.
#[derive(Debug, Clone, PartialEq)]
pub struct TextTarget {
    /// The text being edited, with the preedit in it.
    pub value: String,
    /// The fixed end of the selection and the moving end.
    pub anchor: usize,
    /// The moving end of the selection, a UTF-8 byte offset into
    /// [TextTarget::value].
    pub caret: usize,
    /// The preedit's bytes in `value` while a composition is open.
    pub marked: Option<(usize, usize)>,
    /// The box to keep clear of a candidate window, in view units: the
    /// clause being converted, else the caret.
    pub candidate: Rect,
}

impl TextTarget {
    /// The same target seen by a parent that places the view with `to_parent`.
    pub fn mapped(self, to_parent: Affine) -> TextTarget {
        TextTarget {
            candidate: map_rect(to_parent, self.candidate),
            ..self
        }
    }

    /// The selected bytes in order (empty at a caret).
    pub fn selection(&self) -> (usize, usize) {
        (self.anchor.min(self.caret), self.anchor.max(self.caret))
    }
}

/// The bounding box of `r` under `m`.
fn map_rect(m: Affine, Rect(x, y, w, h): Rect) -> Rect {
    let p = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].map(|(x, y)| m.apply(Point(x, y)));
    let min = |f: fn(&Point) -> f64| p.iter().map(f).fold(f64::INFINITY, f64::min);
    let max = |f: fn(&Point) -> f64| p.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let (x0, y0) = (min(|p| p.0), min(|p| p.1));
    Rect(x0, y0, max(|p| p.0) - x0, max(|p| p.1) - y0)
}

/// `offset` rounded down to a character boundary inside `text`.
pub fn floor_boundary(text: &str, offset: usize) -> usize {
    let mut at = offset.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// A byte offset as UTF-16 code units (rounded down to a character).
pub fn utf16_from_utf8(text: &str, offset: usize) -> usize {
    text[..floor_boundary(text, offset)].encode_utf16().count()
}

/// A UTF-16 offset as bytes. Inside a surrogate pair it rounds down; past
/// the end it is the end.
pub fn utf8_from_utf16(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        units += c.len_utf16();
        if units > offset {
            return at;
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_convert_and_round_down() {
        let t = "a한😀b";
        let pairs = [(0, 0), (1, 1), (4, 2), (8, 4), (9, 5)];
        for (utf8, utf16) in pairs {
            assert_eq!(utf16_from_utf8(t, utf8), utf16);
            assert_eq!(utf8_from_utf16(t, utf16), utf8);
        }
        assert_eq!(utf8_from_utf16(t, 3), 4, "inside the surrogate pair");
        assert_eq!(utf16_from_utf8(t, 6), 2, "inside the emoji's bytes");
        assert_eq!(utf8_from_utf16(t, 99), t.len());
        assert_eq!(floor_boundary(t, 3), 1);
    }

    #[test]
    fn a_target_maps_into_its_parent() {
        let t = TextTarget {
            value: "ab".into(),
            anchor: 2,
            caret: 1,
            marked: None,
            candidate: Rect(1., 2., 3., 4.),
        };
        assert_eq!(t.selection(), (1, 2));
        let m = Affine::scale(2., 2.).then(Affine::translate(10., 0.));
        assert_eq!(t.mapped(m).candidate, Rect(12., 4., 6., 8.));
    }
}
