//! SkPDF surface: write a PDF, then reopen it with poppler and check its
//! text. chart/tests/skia_chart.rs checks pages, embedded fonts and pixels.
//!
//! Needs poppler-utils (`pdftotext`) on PATH. Missing tools fail the test; set `STAVRO_ALLOW_NO_POPPLER=1` to run
//! only the structural checks on a machine without poppler.
#![forbid(unsafe_code)]
mod common;

use common::*;
use stavro_graphics::Point;
use stavro_graphics_skia::{fonts::bundled, PdfDocument};
use std::path::Path;

/// Extracted text without layout: poppler adds bidi controls and line ends.
fn squeeze(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(*c, '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect()
}

#[test]
fn extracted_text_is_the_source_text() {
    use stavro_graphics::{Direction, TextMeasure, TextSpan, TextStyle};
    let b = book();
    // One page each: ligatures, shaped scripts, marks and a wrapped line
    // whose break falls after a ligature.
    let cases = [
        (
            "Coffee on the kitchen floor, an official affluent flight",
            1e4,
        ),
        ("off\nstaff fly", 1e4),
        ("Coffee office floor offline shuffle", 90.),
        ("한글 끝말잇기 가사", 1e4),
        ("e\u{301}t\u{65}\u{301}, cre\u{300}me", 1e4),
        ("कि क्षत्रिय हिन्दी", 1e4),
        ("👩\u{200d}👩\u{200d}👧\u{200d}👦 👍🏽", 1e4),
        ("שלום עולם", 400.),
        ("السلام عليكم لا إله", 400.),
    ];
    let mut bytes = Vec::new();
    let mut doc = PdfDocument::new(&mut bytes);
    for (text, width) in cases {
        let span = TextSpan {
            range: 0..text.len(),
            style: TextStyle {
                fonts: &bundled::ALL_SCRIPTS,
                size: 18.,
            },
            color: [0, 0, 0, 255],
        };
        let rtl = matches!(text.chars().next(), Some('\u{590}'..='\u{6ff}'));
        let base = if rtl { Direction::Rtl } else { Direction::Ltr };
        let para = b.paragraph(text, &[span], base, width).unwrap();
        let mut page = doc.page(612., 200.);
        let x = 40.;
        para.draw(&mut page.painter(&b), Point(x, 40.));
    }
    // The plain layout path carries its text too.
    {
        let style = TextStyle {
            fonts: &bundled::TEXT_FALLBACK,
            size: 18.,
        };
        let l = b.layout("Offscreen floor", style, 1e4).unwrap();
        let mut page = doc.page(612., 200.);
        for run in l.place(Point(40., 40.)) {
            run.draw(&mut page.painter(&b), [0, 0, 0, 255]);
        }
    }
    doc.finish().unwrap();
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("source-text.pdf");
    std::fs::write(&path, &bytes).unwrap();
    let Some(out) = tool("pdftotext", &["-enc", "UTF-8", path.to_str().unwrap(), "-"]) else {
        return;
    };
    let out = String::from_utf8(out).unwrap();
    let pages: Vec<&str> = out.split('\u{c}').collect();
    let sources = cases.iter().map(|c| c.0).chain(["Offscreen floor"]);
    let mut wrong = Vec::new();
    for (text, page) in sources.zip(&pages) {
        if squeeze(page) != squeeze(text) {
            wrong.push(format!("{text:?} extracted as {page:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
