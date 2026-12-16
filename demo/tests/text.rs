//! M8: the text card's layout, chords and document edits against real
//! shaping (the bundled faces through SkParagraph). Interaction through the
//! chart is the acceptance suite's ([stavro_graphics_demo::text_check]).

use stavro_graphics::Caret;
use stavro_graphics_demo::text::{Doc, Style, TextCard, CHORD_LANE, TEXT_CARD};
use stavro_graphics_skia::fonts::bundled;
use std::rc::Rc;

fn card() -> TextCard {
    let book = bundled::book().unwrap();
    let mut c = TextCard::new(&bundled::TEXT_FALLBACK, &book).unwrap();
    c.set_measure(Rc::new(book));
    c
}

#[test]
fn layout_fits_and_chords_sit_on_their_syllables() {
    let c = card();
    let (a, b) = (&c.blocks[0], &c.blocks[1]);
    assert!(a.para.lines.len() >= 3);
    assert!(b.para.lines.len() >= 2);
    assert!(b.bounds().1 + b.bounds().3 < TEXT_CARD.1 - 24.);
    assert_eq!(a.chords().len(), a.doc.chords.len());
    for ((at, _), (_, bounds)) in a.doc.chords.iter().zip(a.chords()) {
        let r = a.para.caret_rect(Caret::downstream(*at)).unwrap();
        let rtl = a
            .para
            .graphemes
            .iter()
            .find(|g| g.range.start == *at)
            .unwrap()
            .rtl;
        // Over the syllable's start edge: left for LTR, right for RTL.
        let edge = if rtl { bounds.0 + bounds.2 } else { bounds.0 };
        assert!((edge - (a.origin.0 + r.x)).abs() < 1e-9, "{at}");
        assert!(bounds.1 + bounds.3 <= a.origin.1 + r.top);
        assert!(bounds.1 >= a.origin.1 + r.top - CHORD_LANE - 2.);
    }
}

#[test]
fn doc_replace_moves_spans_and_chords() {
    let mut d = Doc::from_pieces(&[("ab", Style::Serif), ("cd", Style::Bold)]);
    d.chords.push((2, "G".into()));
    d.replace(1..1, "XY", Style::Serif);
    assert_eq!(d.text, "aXYbcd");
    assert_eq!(d.spans, vec![(0..4, Style::Serif), (4..6, Style::Bold)]);
    assert_eq!(d.chords[0].0, 4);
    d.replace(3..5, "", Style::Serif);
    assert_eq!(d.text, "aXYd");
    assert!(d.chords.is_empty(), "the chord's syllable went");
    assert_eq!(d.spans, vec![(0..3, Style::Serif), (3..4, Style::Bold)]);
}
