//! winit's input-method events through the window host's translation
//! ([WindowIme]) into the real chart, in the order winit documents them.
#![cfg(feature = "window")]

use stavro_application::access::{AccessAction, AccessId};
use stavro_application::{Event, Modifiers};
use stavro_graphics::{Point, Rect};
use stavro_graphics_demo::area::ChartArea;
use stavro_graphics_demo::ime::{Tell, WindowIme};
use stavro_graphics_skia::fonts::bundled;
use std::time::Duration;
use winit::event::Ime;

const NOW: Duration = Duration::from_secs(2);
const TOP: Point = Point(0., 40.);

struct Host(ChartArea, WindowIme);

impl Host {
    fn new() -> Self {
        let mut a = ChartArea::new((820., 1000.), 1., bundled::book().unwrap()).unwrap();
        a.input(Event::Key("8"), Duration::ZERO);
        for ms in (0..1200).step_by(100) {
            a.frame(Duration::from_millis(ms));
        }
        Host(a, WindowIme::default())
    }

    fn tell(&mut self) -> Vec<Tell> {
        self.1.update(self.0.text_target().as_ref(), TOP)
    }

    fn ime(&mut self, e: Ime) -> Vec<Tell> {
        if let Some(edit) = self.1.edit(&e) {
            self.0.input(Event::Text(edit), NOW);
        }
        self.tell()
    }

    fn preedit(&mut self, text: &str) -> Vec<Tell> {
        self.ime(Ime::Preedit(text.into(), Some((text.len(), text.len()))))
    }

    fn focus_text(&mut self) -> Vec<Tell> {
        self.0
            .access_action(AccessId(100), AccessAction::Focus, NOW);
        self.tell()
    }

    fn value(&self) -> String {
        self.0.text_target().unwrap().value
    }

    fn beside(&self) -> Tell {
        let Rect(x, y, w, h) = self.0.text_target().unwrap().candidate;
        Tell::Beside(Rect(x, y + TOP.1, w, h))
    }
}

#[test]
fn the_input_method_is_on_only_while_text_has_focus() {
    let mut h = Host::new();
    assert_eq!(h.tell(), [], "letters are shortcuts: no input method");
    assert_eq!(h.focus_text(), [Tell::Allow(true), h.beside()]);
    assert_eq!(h.tell(), [], "nothing changed, nothing said");
    h.0.input(Event::Key("Escape"), NOW);
    assert_eq!(h.tell(), [Tell::Allow(false)]);
}

/// The steps of `scripts/windows-uia.ps1` before its real "=".
#[test]
fn a_word_selected_by_a_screen_reader_leaves_zoom_keys_to_the_chart() {
    let area = ChartArea::new((820., 1000.), 1., bundled::book().unwrap()).unwrap();
    let mut h = Host(area, WindowIme::default());
    let word = |a: &ChartArea| {
        let tree = a.access_tree();
        let n = tree.nodes.iter().find(|n| n.label == "light").unwrap();
        (n.id, n.selected, n.bounds.2)
    };
    let (id, _, before) = word(&h.0);
    h.0.access_action(id, AccessAction::Click, NOW);
    assert!(word(&h.0).1, "selected");
    assert_eq!(h.tell(), [], "a selected word is not a text target");
    h.0.focus(false, NOW);
    h.0.focus(true, NOW);
    assert_eq!(h.tell(), [], "nor is it after the window regains focus");
    assert!(h.0.key("=", Modifiers::NONE, NOW).handled);
    for ms in (0..1200).step_by(100) {
        h.0.frame(NOW + Duration::from_millis(ms));
    }
    let after = word(&h.0).2;
    assert!(after > before * 1.05, "{before} -> {after}");
}

#[test]
fn hangul_composes_and_commits_in_winit_order() {
    let mut h = Host::new();
    h.focus_text();
    let before = h.value();
    assert_eq!(h.ime(Ime::Enabled), []);
    for s in ["ㅎ", "하", "한"] {
        let told = h.preedit(s);
        assert_eq!(h.value(), format!("{s}{before}"));
        assert!(!told.contains(&Tell::Allow(false)), "{told:?}");
    }
    h.ime(Ime::Preedit(String::new(), None));
    assert_eq!(h.value(), before);
    assert_eq!(h.ime(Ime::Commit("한".into())), [h.beside()]);
    assert_eq!(h.value(), format!("한{before}"));
    let undo = Modifiers {
        command: true,
        ..Modifiers::NONE
    };
    h.0.key("z", undo, NOW);
    assert_eq!(h.value(), before, "one undo step");
}

#[test]
fn a_composition_the_view_ended_resets_the_input_method() {
    let mut h = Host::new();
    h.focus_text();
    let before = h.value();
    h.preedit("한국");
    // Window focus goes: the view keeps the text, so the input method must
    // forget it or it would arrive again.
    h.0.focus(false, NOW);
    let told = h.tell();
    assert_eq!(told[..2], [Tell::Allow(false), Tell::Allow(true)]);
    assert_eq!(h.ime(Ime::Disabled), []);
    assert_eq!(h.value(), format!("한국{before}"), "kept, once");
}

#[test]
fn losing_the_input_method_keeps_the_text() {
    let mut h = Host::new();
    h.focus_text();
    let before = h.value();
    h.preedit("한");
    h.ime(Ime::Disabled);
    assert_eq!(h.value(), format!("한{before}"));
    assert_eq!(h.0.text_target().unwrap().marked, None);
}

#[test]
fn text_the_fonts_cannot_show_resets_the_input_method() {
    let mut h = Host::new();
    h.focus_text();
    let before = h.value();
    let told = h.preedit("にほん");
    assert_eq!(told[..2], [Tell::Allow(false), Tell::Allow(true)]);
    assert_eq!(h.value(), before, "refused, not shown as empty boxes");
}
