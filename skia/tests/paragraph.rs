//! Rich paragraphs through SkParagraph with the bundled faces: graphemes,
//! ligatures, bidi carets, hit testing and selection against real shaping.
#![forbid(unsafe_code)]

use stavro_graphics::{
    Caret, Direction, FontId, Motion, Paragraph, Point, TextError, TextMeasure, TextSpan, TextStyle,
};
use stavro_graphics_skia::fonts::bundled;

const TEXT: &str = "Find the official 120 BPM set: שלום עולם, مرحبا لا, कि, 한글, e\u{301}, \
                    👩\u{200D}👩\u{200D}👧\u{200D}👦 👍🏽 done.";

fn spans(text: &str) -> Vec<TextSpan<'static>> {
    const BOLD: [FontId; 6] = [
        bundled::BOLD,
        bundled::KOREAN,
        bundled::HEBREW,
        bundled::ARABIC,
        bundled::DEVANAGARI,
        bundled::EMOJI,
    ];
    let cut = |s: &str| text.find(s).unwrap();
    let a = cut("official");
    let b = cut(" 120");
    let c = cut("שלום");
    vec![
        TextSpan {
            range: 0..a,
            style: TextStyle {
                fonts: &bundled::SERIF_ALL_SCRIPTS,
                size: 24.,
            },
            color: [20, 30, 90, 255],
        },
        TextSpan {
            range: a..b,
            style: TextStyle {
                fonts: &BOLD,
                size: 18.,
            },
            color: [160, 30, 30, 255],
        },
        TextSpan {
            range: b..c,
            style: TextStyle {
                fonts: &bundled::ALL_SCRIPTS,
                size: 18.,
            },
            color: [0, 0, 0, 255],
        },
        TextSpan {
            range: c..text.len(),
            style: TextStyle {
                fonts: &bundled::ALL_SCRIPTS,
                size: 20.,
            },
            color: [0, 90, 40, 255],
        },
    ]
}

fn layout(base: Direction, width: f64) -> Paragraph {
    let book = bundled::book().unwrap();
    book.paragraph(TEXT, &spans(TEXT), base, width).unwrap()
}

fn grapheme_of<'a>(p: &'a Paragraph, s: &str) -> &'a stavro_graphics::Grapheme {
    let at = TEXT.find(s).unwrap();
    p.graphemes.iter().find(|g| g.range.start == at).unwrap()
}

#[test]
fn complex_characters_are_whole_graphemes_and_ligatures_split() {
    let p = layout(Direction::Ltr, 260.);
    assert!(p.lines.len() >= 3, "wraps: {}", p.lines.len());
    let family = "👩\u{200D}👩\u{200D}👧\u{200D}👦";
    assert_eq!(grapheme_of(&p, family).range.len(), family.len());
    assert_eq!(grapheme_of(&p, "👍🏽").range.len(), "👍🏽".len());
    assert_eq!(grapheme_of(&p, "e\u{301}").range.len(), 3);
    assert_eq!(grapheme_of(&p, "한").range.len(), 3);
    assert_eq!(
        grapheme_of(&p, "कि").range.len(),
        "कि".len(),
        "consonant + vowel sign"
    );
    // "ffi" is one glyph (a ligature) but three graphemes with carets inside.
    let ffi = TEXT.find("ffi").unwrap();
    let glyphs_in_ffi: usize = p
        .lines
        .iter()
        .flat_map(|l| &l.runs)
        .flat_map(|r| &r.glyphs)
        .filter(|g| (ffi..ffi + 3).contains(&g.cluster))
        .count();
    assert_eq!(glyphs_in_ffi, 1, "Noto Sans Bold forms the ffi ligature");
    for o in [ffi + 1, ffi + 2] {
        assert!(p.is_boundary(o));
        let x = p.caret_rect(Caret::downstream(o)).unwrap().x;
        let (l, r) = (
            p.caret_rect(Caret::downstream(ffi)).unwrap().x,
            p.caret_rect(Caret::downstream(ffi + 3)).unwrap().x,
        );
        assert!(l < x && x < r, "inside the ligature: {l} < {x} < {r}");
    }
    assert!(!p.is_boundary(TEXT.find("e\u{301}").unwrap() + 1));
}

#[test]
fn every_caret_maps_to_screen_and_back() {
    for base in [Direction::Ltr, Direction::Rtl] {
        for width in [180., 260., 400., f64::INFINITY] {
            let p = layout(base, width);
            let carets = p.carets();
            assert!(carets.len() > TEXT.chars().count() / 2);
            let mut ambiguous = 0;
            for &c in &carets {
                let r = p.caret_rect(c).unwrap();
                let back = p.hit(Point(r.x, (r.top + r.bottom) / 2.));
                assert_eq!(
                    p.caret_rect(back),
                    Some(r),
                    "{base:?} {width} {c:?} -> {back:?}"
                );
                let shared = carets
                    .iter()
                    .filter(|&&o| p.caret_rect(o) == Some(r))
                    .count();
                if shared == 1 {
                    assert_eq!(
                        back, c,
                        "{base:?} {width}: a unique position returns its caret"
                    );
                } else {
                    ambiguous += 1;
                }
                assert_eq!(p.caret(back), Some(back), "hit returns canonical carets");
            }
            // Mixed directions always produce shared positions somewhere.
            assert!(ambiguous > 0, "{base:?} {width}");
        }
    }
}

#[test]
fn glyphs_sit_inside_their_grapheme_boxes() {
    for base in [Direction::Ltr, Direction::Rtl] {
        let p = layout(base, 260.);
        for (li, l) in p.lines.iter().enumerate() {
            for g in l.runs.iter().flat_map(|r| &r.glyphs) {
                let gr = p
                    .graphemes
                    .iter()
                    .find(|gr| gr.range.contains(&g.cluster))
                    .unwrap();
                assert_eq!(gr.line, li);
                // Origins may sit a little outside the advance box where the
                // font shifts a glyph (Arabic cursive attachment).
                assert!(
                    g.x >= gr.x0 - 1. && g.x <= gr.x1 + 1.,
                    "{base:?} glyph at {} outside {:?}",
                    g.x,
                    gr
                );
            }
        }
    }
}

#[test]
fn walking_right_and_left_visits_every_position() {
    for base in [Direction::Ltr, Direction::Rtl] {
        let p = layout(base, 260.);
        let start = match base {
            Direction::Ltr => Caret::downstream(0),
            // Right moves backwards through the text: start at the end.
            Direction::Rtl => p.hit(Point(-1., p.height - 1.)),
        };
        let mut seen = vec![p.caret_rect(start).unwrap()];
        let mut c = start;
        for _ in 0..10_000 {
            let (n, _) = p.move_caret(c, Motion::Right, None);
            if n == c {
                break;
            }
            c = n;
            seen.push(p.caret_rect(c).unwrap());
        }
        // Each line's slots, visited left to right, then the next line in
        // reading order.
        let slots: usize = p
            .lines
            .iter()
            .enumerate()
            .map(|(li, _)| {
                p.graphemes
                    .iter()
                    .filter(|g| g.line == li && !g.newline)
                    .count()
                    + 1
            })
            .sum();
        assert_eq!(seen.len(), slots, "{base:?}");
        let mut back = c;
        for _ in 0..seen.len() - 1 {
            back = p.move_caret(back, Motion::Left, None).0;
        }
        assert_eq!(p.caret_rect(back), p.caret_rect(start), "{base:?}");
    }
}

#[test]
fn layout_is_deterministic_and_reports_missing_glyphs() {
    assert_eq!(layout(Direction::Ltr, 260.), layout(Direction::Ltr, 260.));
    let book = bundled::book().unwrap();
    let text = "a\u{2713}";
    let r = book.paragraph(
        text,
        &[TextSpan {
            range: 0..text.len(),
            style: TextStyle {
                fonts: &bundled::ALL_SCRIPTS,
                size: 10.,
            },
            color: [0; 4],
        }],
        Direction::Ltr,
        100.,
    );
    assert_eq!(
        r,
        Err(TextError::MissingGlyph {
            ch: '\u{2713}',
            byte: 1
        })
    );
}
