//! Text input for the native text systems (`NSTextInputClient`,
//! `UITextInput`): the core's composition model with offsets in UTF-16 code
//! units, the units of an `NSRange` and of the positions UIKit hands out.

use crate::{time, Bounds, ChartEngine, Inner, Reply};
use stavro_application::{Event, TextEdit, TextTarget};
use stavro_graphics::text_input::{utf16_from_utf8, utf8_from_utf16};
use stavro_graphics::Point;

/// A range of the edited text in UTF-16 code units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct TextSpan {
    pub start: u32,
    pub length: u32,
}

impl TextSpan {
    fn from_bytes(text: &str, (a, b): (usize, usize)) -> Self {
        let start = utf16_from_utf8(text, a.min(b)) as u32;
        let end = utf16_from_utf8(text, a.max(b)) as u32;
        TextSpan {
            start,
            length: end - start,
        }
    }

    fn bytes(self, text: &str) -> (usize, usize) {
        let end = self.start.saturating_add(self.length);
        (
            utf8_from_utf16(text, self.start as usize),
            utf8_from_utf16(text, end as usize),
        )
    }
}

/// The text an input method edits now.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TextInputState {
    /// The text, with any composed (marked) text in it.
    pub value: String,
    pub selection: TextSpan,
    /// The end of the selection that moves.
    pub caret: u32,
    /// The composed text while a composition is open.
    pub marked: Option<TextSpan>,
    /// The box a candidate window goes beside, in view points.
    pub candidate: Bounds,
}

impl TextInputState {
    fn from_core(t: TextTarget) -> Self {
        TextInputState {
            selection: TextSpan::from_bytes(&t.value, t.selection()),
            caret: utf16_from_utf8(&t.value, t.caret) as u32,
            marked: t.marked.map(|m| TextSpan::from_bytes(&t.value, m)),
            candidate: crate::bounds(t.candidate),
            value: t.value,
        }
    }
}

impl Inner {
    /// Send the edit `f` makes from the edited text, if there is one.
    fn text_edit<'a>(&mut self, at: f64, f: impl FnOnce(&TextTarget) -> TextEdit<'a>) -> Reply {
        match (time(at), self.area.text_target()) {
            (Some(now), Some(target)) => self.area.input(Event::Text(f(&target)), now).into(),
            _ => Reply::default(),
        }
    }
}

#[uniffi::export]
impl ChartEngine {
    /// The text being edited, or `None` when keys are the chart's own. Ask
    /// after each input: the host shows its keyboard and input method only
    /// while there is one.
    pub fn text_input(&self) -> Option<TextInputState> {
        self.call(|i| i.area.text_target().map(TextInputState::from_core))
            .ok()
            .flatten()
    }

    /// Composed text (`setMarkedText`): replaces the composition before it,
    /// or `replace`, or the selection. `selected` is the highlighted part
    /// within `text`. Empty text cancels the composition.
    pub fn text_preedit(
        &self,
        text: String,
        selected: Option<TextSpan>,
        replace: Option<TextSpan>,
        time: f64,
    ) -> Reply {
        self.input(move |i| {
            let mut first = Reply::default();
            if let Some(r) = replace {
                first = i.text_edit(time, |t| {
                    let (anchor, caret) = r.bytes(&t.value);
                    TextEdit::Select { anchor, caret }
                });
            }
            let cursor = selected.map(|s| s.bytes(&text));
            first.merge(i.text_edit(time, |_| TextEdit::Preedit {
                text: &text,
                cursor,
            }))
        })
    }

    /// Final text (`insertText`): replaces `replace`, else the composition,
    /// else the selection.
    pub fn text_commit(&self, text: String, replace: Option<TextSpan>, time: f64) -> Reply {
        self.input(move |i| {
            i.text_edit(time, |t| TextEdit::Commit {
                text: &text,
                replace: replace.map(|r| r.bytes(&t.value)),
            })
        })
    }

    /// Keep the composed text as it stands (`unmarkText`).
    pub fn text_finish(&self, time: f64) -> Reply {
        self.input(move |i| i.text_edit(time, |_| TextEdit::Finish))
    }

    /// Move the selection: its fixed end and the caret.
    pub fn text_select(&self, anchor: u32, caret: u32, time: f64) -> Reply {
        self.input(move |i| {
            i.text_edit(time, |t| TextEdit::Select {
                anchor: utf8_from_utf16(&t.value, anchor as usize),
                caret: utf8_from_utf16(&t.value, caret as usize),
            })
        })
    }

    /// Boxes of a range of the edited text in view points, one per run on
    /// each line; the caret's box for an empty range.
    pub fn text_boxes(&self, span: TextSpan) -> Vec<Bounds> {
        self.call(move |i| {
            let Some(t) = i.area.text_target() else {
                return Vec::new();
            };
            let (a, b) = span.bytes(&t.value);
            let boxes = i.chart().text_range_boxes(a..b);
            boxes.into_iter().map(crate::bounds).collect()
        })
        .unwrap_or_default()
    }

    /// The offset in the edited text nearest a view point.
    pub fn text_offset_near(&self, x: f64, y: f64) -> Option<u32> {
        self.call(move |i| {
            let t = i.area.text_target()?;
            let at = i.chart().text_offset_near(Point(x, y))?;
            Some(utf16_from_utf8(&t.value, at) as u32)
        })
        .ok()
        .flatten()
    }
}
