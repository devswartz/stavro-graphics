//! Input-method composition replayed through the real chart: the lines a
//! host records ([replay]) drive the text card, and the text, the selection,
//! the undo depth and the candidate rectangle are checked after each.

use stavro_application::access::{AccessAction, AccessId};
use stavro_application::{Event, Modifiers, TextEdit, TextTarget, View};
use stavro_graphics::recording::{Op, Surface};
use stavro_graphics::{Caret, Point, Rect};
use stavro_graphics_demo::area::ChartArea;
use stavro_graphics_demo::replay::{self, Line};
use stavro_graphics_demo::text::{Notice, TextCard};
use stavro_graphics_skia::fonts::bundled;
use std::time::Duration;

const NOW: Duration = Duration::from_secs(2);

/// The chart with block 0 focused at its start and the text card at rest.
fn area() -> ChartArea {
    let mut a = ChartArea::new((820., 1000.), 1., bundled::book().unwrap()).unwrap();
    a.input(Event::Key("8"), Duration::ZERO);
    for ms in (0..1200).step_by(100) {
        a.frame(Duration::from_millis(ms));
    }
    assert!(a.text_target().is_none(), "no text focus, no input method");
    assert!(
        a.access_action(AccessId(100), AccessAction::Focus, NOW)
            .handled
    );
    a
}

fn play(a: &mut ChartArea, script: &str) {
    for line in replay::parse_script(script).unwrap() {
        assert_eq!(Line::parse(&line.to_string()).unwrap(), line);
        a.apply(|chart, router| replay::apply(chart, router, &line));
    }
    assert!(!a.wants_frame(), "composition asks for no frames");
}

fn card(a: &ChartArea) -> &TextCard {
    a.chart().text().unwrap()
}

fn target(a: &ChartArea) -> TextTarget {
    a.text_target().expect("the text card is focused")
}

fn close(a: Rect, b: Rect) {
    for (a, b) in [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)] {
        assert!((a - b).abs() < 1e-6, "{a} is not {b}");
    }
}

#[test]
fn hangul_composes_in_place_and_each_commit_is_one_undo_step() {
    let mut a = area();
    let before = target(&a).value;
    for (jamo, ms) in [("ㅎ", 1), ("하", 2), ("한", 3)] {
        play(&mut a, &format!("preedit {ms} - \"{jamo}\""));
        let t = target(&a);
        assert_eq!(t.value, format!("{jamo}{before}"));
        assert_eq!(t.marked, Some((0, 3)));
        assert_eq!((t.anchor, t.caret), (3, 3));
        assert_eq!(card(&a).undo_depth(), (0, 0), "a preedit is not undone");
    }
    play(
        &mut a,
        "commit 4 - \"한\"\npreedit 5 - \"ㄱ\"\npreedit 6 - \"글\"",
    );
    assert_eq!(target(&a).marked, Some((3, 6)));
    play(&mut a, "preedit 7 - \"\"\ncommit 8 - \"글\"");
    assert_eq!(target(&a).value, format!("한글{before}"));
    assert_eq!(target(&a).marked, None);
    play(&mut a, "mkey z c 9");
    assert_eq!(target(&a).value, before, "typed characters undo together");
    play(&mut a, "mkey z sc 10");
    assert_eq!(target(&a).value, format!("한글{before}"));
}

#[test]
fn a_cancelled_composition_gives_back_the_selection() {
    let mut a = area();
    let before = target(&a).value;
    play(&mut a, "select 1 0,4\npreedit 2 0,3 \"가나\"");
    assert_eq!(target(&a).value, format!("가나{}", &before[4..]));
    let chords = card(&a).blocks[0].doc.chords.len();
    play(&mut a, "preedit 3 - \"\"");
    let t = target(&a);
    assert_eq!((t.value, t.anchor, t.caret), (before, 0, 4));
    assert_eq!(card(&a).undo_depth(), (0, 0));
    assert_eq!(card(&a).blocks[0].doc.chords.len(), chords + 1);
}

#[test]
fn the_candidate_box_follows_the_clause_and_the_zoom() {
    let mut a = area();
    play(&mut a, "preedit 1 3,6 \"가나다\"");
    let expect = |a: &ChartArea, range| {
        let b = &card(a).blocks[0];
        let r = b.para.selection_rects(range)[0];
        let m = a.chart().text_to_view();
        let p = m.apply(Point(b.origin.0 + r.0, b.origin.1 + r.1));
        let q = m.apply(Point(b.origin.0 + r.0 + r.2, b.origin.1 + r.1 + r.3));
        Rect(p.0, p.1, q.0 - p.0, q.1 - p.1)
    };
    assert_eq!(target(&a).caret, 6);
    close(target(&a).candidate, expect(&a, 3..6));
    let old = target(&a).candidate;
    a.input(
        Event::Zoom {
            anchor: Point(0., 0.),
            factor: 0.8,
        },
        NOW,
    );
    for ms in 0..20 {
        a.frame(NOW + Duration::from_millis(ms * 50));
    }
    close(target(&a).candidate, expect(&a, 3..6));
    let ratio = target(&a).candidate.2 / old.2;
    assert!((ratio - 0.8).abs() < 1e-6, "{ratio}");
    // At a caret the box is the caret's.
    play(&mut a, "preedit 3 3,3 \"가나다\"");
    let caret = card(&a).caret_box().unwrap();
    assert!((target(&a).candidate.3 - caret.3 * a.chart().text_to_view().d).abs() < 1e-6);
    // The preedit is underlined, the clause again and thicker.
    play(&mut a, "preedit 4 3,6 \"가나다\"");
    let lines = card(&a).underlines();
    assert_eq!(lines.len(), 2);
    assert!(lines[1].3 > lines[0].3 && lines[1].2 < lines[0].2);
    let mut s = Surface::default();
    card(&a).render(&mut s.painter());
    for l in lines {
        assert!(s.ops.iter().any(|o| matches!(o, Op::Fill(r, _) if *r == l)));
    }
}

#[test]
fn focus_loss_a_click_and_a_command_keep_the_composed_text() {
    let before = target(&area()).value;
    for script in ["blur 2", "finish 2", "key ArrowRight 2"] {
        let mut a = area();
        play(&mut a, &format!("preedit 1 - \"한\"\n{script}"));
        assert_eq!(target(&a).value, format!("한{before}"), "{script}");
        assert_eq!(target(&a).marked, None, "{script}");
        assert_eq!(card(&a).undo_depth(), (1, 0), "{script}");
        play(&mut a, "mkey z c 3");
        assert_eq!(target(&a).value, before);
    }
    // The host's own focus-out, and a click in the other block.
    let mut a = area();
    play(&mut a, "preedit 1 - \"한\"");
    a.focus(false, NOW);
    assert_eq!(target(&a).marked, None);
    play(&mut a, "preedit 1 - \"글\"");
    let o = card(&a).blocks[1].origin;
    let at = a.chart().text_to_view().apply(Point(o.0 + 20., o.1 + 10.));
    a.input(Event::Click(at), NOW);
    assert_eq!(card(&a).focus, Some(1));
    assert_eq!(card(&a).blocks[0].doc.text, format!("한글{before}"));
    // A modal page covers the text: kept, and no longer a target.
    play(&mut a, "preedit 1 - \"한\"");
    a.key(
        "p",
        Modifiers {
            command: true,
            ..Modifiers::NONE
        },
        NOW,
    );
    assert!(a.text_target().is_none());
    assert_eq!(card(&a).marked(), None);
    let edit = TextEdit::Commit {
        text: "x",
        replace: None,
    };
    assert!(!a.input(Event::Text(edit), NOW).handled);
}

#[test]
fn commits_replace_ranges_and_carry_whole_strings() {
    let mut a = area();
    let before = target(&a).value;
    assert!(before.starts_with("Find the "));
    // Autocorrect replaces a word away from the caret.
    play(&mut a, "commit 1 0,4 \"Look for\"");
    assert_eq!(target(&a).value, format!("Look for{}", &before[4..]));
    assert_eq!(target(&a).caret, 8);
    // Deleting around the caret, a line break and a stripped control.
    play(&mut a, "commit 2 5,8 \"\"\ncommit 3 - \"a\\r\\nb\\u0007\"");
    assert_eq!(target(&a).value, format!("Look a\nb{}", &before[4..]));
    assert_eq!(card(&a).undo_depth().0, 3);
    // Offsets inside a character round down; a selection may run backwards.
    play(&mut a, "commit 4 0,8 \"한\"\nselect 5 4,1");
    assert_eq!((target(&a).anchor, target(&a).caret), (4, 0));
    // Inside a preedit the caret moves and the composition goes on.
    play(&mut a, "select 6 3,3\npreedit 7 - \"가나\"\nselect 8 6,6");
    assert_eq!(target(&a).marked, Some((3, 9)));
    play(&mut a, "select 9 0,0");
    assert_eq!(target(&a).marked, None);
}

#[test]
fn a_character_no_face_covers_never_reaches_the_text() {
    let mut a = area();
    let before = target(&a).value;
    play(&mut a, "preedit 1 - \"\u{12000}\"");
    assert_eq!(target(&a).value, before);
    assert_eq!(target(&a).marked, None);
    assert_eq!(card(&a).notice, Some(Notice::MissingGlyph('\u{12000}')));
    // The composition goes on, and a refused commit changes nothing.
    play(&mut a, "preedit 2 - \"한\"");
    assert_eq!(target(&a).value, format!("한{before}"));
    play(&mut a, "commit 3 - \"\u{12000}\"");
    assert_eq!(target(&a).value, before);
    assert_eq!(card(&a).undo_depth(), (0, 0));
    assert_eq!(card(&a).caret, Caret::downstream(0));
}

#[test]
fn malformed_text_lines_are_errors() {
    for bad in [
        "preedit 1 -",
        "preedit 1 - open",
        "commit 1 3 \"a\"",
        "commit 1 -1,2 \"a\"",
        "select 1 -",
        "finish",
    ] {
        assert!(Line::parse(bad).is_err(), "{bad}");
    }
    let spaces = "commit 1 - \"two  spaces\"";
    assert_eq!(Line::parse(spaces).unwrap().to_string(), spaces);
}

#[test]
fn a_view_without_text_ignores_the_input_method() {
    struct Plain;
    impl View for Plain {
        fn render(&self, _: &mut dyn stavro_graphics::Painter) {}
    }
    let edit = Event::Text(TextEdit::Finish);
    assert!(Plain.text_target().is_none());
    assert!(!stavro_application::dispatch(&mut Plain, edit, NOW).handled);
}
