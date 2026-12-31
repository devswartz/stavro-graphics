//! The mixed-script paragraph the caret tests lay out.

use stavro_graphics::{Direction, FontId, Paragraph, TextMeasure, TextSpan, TextStyle};
use stavro_graphics_skia::fonts::bundled;

pub const TEXT: &str = "Find the official 120 BPM set: שלום עולם, مرحبا لا, कि, 한글, e\u{301}, \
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

pub fn layout(base: Direction, width: f64) -> Paragraph {
    let book = bundled::book().unwrap();
    book.paragraph(TEXT, &spans(TEXT), base, width).unwrap()
}
