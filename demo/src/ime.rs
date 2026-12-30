//! winit's input-method events as the portable composition model.
//!
//! winit reports the preedit with byte offsets, as [TextEdit] does, and says
//! an empty preedit right before every commit. It has no "commit what is
//! there" call and no way to give the input method the text around the caret,
//! so reconversion and autocorrect of older text are not available here (a
//! winit limit; the GTK, web and Swift hosts have both).
//!
//! The input method is on only while the view has a [TextTarget]: elsewhere
//! letters are the chart's shortcuts and must arrive as keys.

use stavro_application::{TextEdit, TextTarget};
use stavro_graphics::{Point, Rect};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::Ime;
use winit::window::Window;

/// What a window should tell its input method.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tell {
    /// Turn the input method on or off for the window.
    Allow(bool),
    /// Put the candidate window beside this box (window logical units).
    Beside(Rect),
}

/// One window's input-method state.
#[derive(Debug, Default)]
pub struct WindowIme {
    allowed: bool,
    composing: bool,
    beside: Option<Rect>,
}

impl WindowIme {
    /// The edit a winit event asks for, to send as [stavro_application::Event::Text].
    pub fn edit<'a>(&mut self, event: &'a Ime) -> Option<TextEdit<'a>> {
        match event {
            Ime::Preedit(text, cursor) => {
                let was = std::mem::replace(&mut self.composing, !text.is_empty());
                (was || self.composing).then_some(TextEdit::Preedit {
                    text,
                    cursor: *cursor,
                })
            }
            Ime::Commit(text) => {
                self.composing = false;
                Some(TextEdit::Commit {
                    text,
                    replace: None,
                })
            }
            // The input method went away: keep what the user sees.
            Ime::Disabled => std::mem::take(&mut self.composing).then_some(TextEdit::Finish),
            Ime::Enabled => None,
        }
    }

    /// What to tell the input method after an input, given the view's target
    /// and the view's origin in the window. A composition the view ended by
    /// itself is dropped by switching the input method off and on.
    pub fn update(&mut self, target: Option<&TextTarget>, origin: Point) -> Vec<Tell> {
        let mut tell = Vec::new();
        let marked = target.is_some_and(|t| t.marked.is_some());
        let stale = self.composing && !marked;
        self.composing &= marked;
        if self.allowed && (stale || target.is_none()) {
            tell.push(Tell::Allow(false));
            self.allowed = false;
        }
        let Some(t) = target else { return tell };
        if !self.allowed {
            tell.push(Tell::Allow(true));
            self.allowed = true;
            self.beside = None;
        }
        let Rect(x, y, w, h) = t.candidate;
        let at = Rect(x + origin.0, y + origin.1, w, h);
        if self.beside != Some(at) {
            self.beside = Some(at);
            tell.push(Tell::Beside(at));
        }
        tell
    }

    /// [WindowIme::update], applied to `window`.
    pub fn sync(&mut self, window: &Window, target: Option<&TextTarget>, origin: Point) {
        for t in self.update(target, origin) {
            match t {
                Tell::Allow(on) => window.set_ime_allowed(on),
                Tell::Beside(Rect(x, y, w, h)) => window.set_ime_cursor_area(
                    LogicalPosition::new(x, y),
                    LogicalSize::new(w.max(1.), h.max(1.)),
                ),
            }
        }
    }
}
