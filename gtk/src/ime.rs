//! GTK's input-method context as the portable composition model.
//!
//! The context is attached to the area's key controller only while the view
//! has a [TextTarget]; elsewhere letters are the chart's shortcuts and must
//! arrive as keys. While attached, typed characters arrive as `commit` like
//! composed ones, and the keys the input method leaves (arrows, Enter,
//! Ctrl+Z) arrive as keys. GTK counts the preedit's cursor and deletions in
//! characters; the portable model counts bytes.

use crate::area::StavroArea;
use gtk::prelude::*;
use gtk::{gdk, glib};
use stavro_application::{Event, TextEdit, TextTarget};
use stavro_graphics::Rect;
use std::cell::Cell;
use std::rc::Rc;

pub struct Ime {
    context: gtk::IMMulticontext,
    keys: gtk::EventControllerKey,
    on: Cell<bool>,
    state: Rc<State>,
}

#[derive(Default)]
struct State {
    composing: Cell<bool>,
    /// The context is being reset because the view already ended the
    /// composition: what it says about that text is dropped.
    muted: Cell<bool>,
}

/// The byte offset of character `n` (clamped to the end).
fn byte_of(text: &str, n: usize) -> usize {
    text.char_indices().nth(n).map_or(text.len(), |(i, _)| i)
}

/// The text without the preedit, and the caret and anchor in it, as GTK
/// wants the surrounding text.
fn surrounding(t: &TextTarget) -> (String, usize, usize) {
    let mut text = t.value.clone();
    let Some((a, b)) = t.marked else {
        return (text, t.caret, t.anchor);
    };
    text.replace_range(a..b, "");
    (text, a, a)
}

/// The bytes to delete for `count` characters from `offset` characters
/// after the caret (negative: before it).
fn deletion(t: &TextTarget, offset: i32, count: i32) -> Option<(usize, usize)> {
    if t.marked.is_some() || count <= 0 {
        return None;
    }
    let caret = t.value.get(..t.caret)?.chars().count() as i64;
    let from = usize::try_from(caret + i64::from(offset)).ok()?;
    let range = (
        byte_of(&t.value, from),
        byte_of(&t.value, from + count as usize),
    );
    (range.0 < range.1).then_some(range)
}

impl Ime {
    pub fn new(area: &StavroArea, keys: &gtk::EventControllerKey) -> Self {
        let context = gtk::IMMulticontext::new();
        context.set_use_preedit(true);
        let state = Rc::new(State::default());
        let target = |a: &StavroArea| a.with_core(|c| c.text_target()).flatten();
        // The event being filtered, if this is a synchronous answer to one.
        let send = glib::clone!(
            #[weak]
            keys,
            move |area: &StavroArea, edit: TextEdit<'_>| {
                area.stamp(keys.current_event_time());
                area.send(Event::Text(edit));
            }
        );
        context.connect_preedit_changed(glib::clone!(
            #[weak]
            area,
            #[strong]
            state,
            #[strong]
            send,
            move |im| {
                if state.muted.get() {
                    return;
                }
                let (text, _, cursor) = im.preedit_string();
                let was = state.composing.replace(!text.is_empty());
                if was || !text.is_empty() {
                    let at = byte_of(&text, cursor.max(0) as usize);
                    let edit = TextEdit::Preedit {
                        text: &text,
                        cursor: Some((at, at)),
                    };
                    send(&area, edit);
                }
            }
        ));
        context.connect_commit(glib::clone!(
            #[weak]
            area,
            #[strong]
            state,
            #[strong]
            send,
            move |_, text| {
                if !state.muted.get() {
                    state.composing.set(false);
                    let edit = TextEdit::Commit {
                        text,
                        replace: None,
                    };
                    send(&area, edit);
                }
            }
        ));
        context.connect_retrieve_surrounding(glib::clone!(
            #[weak]
            area,
            #[upgrade_or]
            false,
            move |im| {
                let Some(t) = target(&area) else { return false };
                let (text, caret, anchor) = surrounding(&t);
                im.set_surrounding_with_selection(&text, caret as i32, anchor as i32);
                true
            }
        ));
        context.connect_delete_surrounding(glib::clone!(
            #[weak]
            area,
            #[upgrade_or]
            false,
            move |_, offset, count| {
                let range = target(&area).and_then(|t| deletion(&t, offset, count));
                if range.is_some() {
                    let edit = TextEdit::Commit {
                        text: "",
                        replace: range,
                    };
                    send(&area, edit);
                }
                range.is_some()
            }
        ));
        Self {
            context,
            keys: keys.clone(),
            on: Cell::new(false),
            state,
        }
    }

    /// The widget whose surface the context works with (while realized).
    pub fn client(&self, widget: Option<&gtk::Widget>) {
        self.context.set_client_widget(widget);
    }

    /// Follow the view after an input: attach or detach the context, drop a
    /// composition the view ended by itself, place the candidate window.
    pub fn sync(&self, target: Option<&TextTarget>, focused: bool) {
        let marked = target.is_some_and(|t| t.marked.is_some());
        if self.state.composing.get() && !marked {
            self.state.composing.set(false);
            self.state.muted.set(true);
            self.context.reset();
            self.state.muted.set(false);
        }
        if self.on.replace(target.is_some()) != target.is_some() {
            if target.is_some() {
                self.keys.set_im_context(Some(&self.context));
                if focused {
                    self.context.focus_in();
                }
            } else {
                self.context.focus_out();
                self.keys.set_im_context(gtk::IMContext::NONE);
            }
        }
        if let Some(t) = target {
            let Rect(x, y, w, h) = t.candidate;
            self.context.set_cursor_location(&gdk::Rectangle::new(
                x.floor() as i32,
                y.floor() as i32,
                w.ceil().max(1.) as i32,
                h.ceil().max(1.) as i32,
            ));
        }
    }

    /// Ask for the on-screen keyboard (a finger tapped the text).
    pub fn show_keyboard(&self, event: Option<&gdk::Event>) {
        if self.on.get() {
            self.context.activate_osk(event);
        }
    }

    /// True while the context is attached to the area's keys.
    pub fn attached(&self) -> bool {
        self.on.get()
    }

    /// The context, for the smoke run.
    pub fn context(&self) -> &gtk::IMMulticontext {
        &self.context
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(value: &str, caret: usize, marked: Option<(usize, usize)>) -> TextTarget {
        TextTarget {
            value: value.into(),
            anchor: caret,
            caret,
            marked,
            candidate: Rect(0., 0., 1., 1.),
        }
    }

    #[test]
    fn gtk_counts_characters_and_the_model_bytes() {
        let t = target("aé한b", 6, None);
        assert_eq!(deletion(&t, -1, 1), Some((3, 6)));
        assert_eq!(deletion(&t, -2, 3), Some((1, 7)));
        assert_eq!(deletion(&t, 0, 9), Some((6, 7)));
        assert_eq!(deletion(&t, -9, 1), None);
        assert_eq!(deletion(&t, 1, 1), None, "past the end");
    }

    #[test]
    fn the_surrounding_text_leaves_the_preedit_out() {
        assert_eq!(
            surrounding(&target("ab한c", 5, Some((2, 5)))),
            ("abc".into(), 2, 2)
        );
        assert_eq!(surrounding(&target("abc", 1, None)), ("abc".into(), 1, 1));
    }
}
