//! A drawing kept as its commands, replayed on the CPU and into a PDF. The
//! checks of the pixels run on GL in the demo's example `caret_gpu`.
#![forbid(unsafe_code)]

mod checks;
#[path = "../caret/fixture.rs"]
#[allow(dead_code)] // the caret's own checks
mod fixture;

use checks::Sample;
use fixture::Cpu;
use stavro_graphics_sdk::fonts::bundled;
use stavro_graphics_sdk::{
    FontBook, PaintError, Painter, PdfDocument, RasterSurface, Recording, Rect,
};

#[test]
fn a_replay_has_the_pixels_of_the_drawing() {
    for scale in [1., 1.25, 2.] {
        checks::replays(|| Cpu::new(scale));
    }
}

#[test]
fn an_evicted_image_comes_back_from_the_recording() {
    for scale in [1., 1.25, 2.] {
        checks::rebuilds(Cpu::new(scale));
    }
}

fn pdf(fonts: &FontBook, draw: impl Fn(&mut dyn Painter)) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut document = PdfDocument::new(&mut bytes);
    draw(&mut document.page(320., 200.).painter(fonts));
    document.finish().expect("the page draws");
    bytes
}

/// The same bytes, and so the same fonts and the same text to select and
/// search. The control draws the glyphs without what they spell.
#[test]
fn a_replay_writes_the_same_pdf() {
    let fonts = bundled::book().expect("the bundled fonts load");
    let sample = Sample::new("Office files flow.");
    let direct = |spelled: bool| {
        pdf(&fonts, |p| {
            p.save();
            sample.draw(p, spelled);
            p.restore();
        })
    };
    let recording = Recording::new(|p| sample.draw(p, true));
    let replayed = pdf(&fonts, |p| recording.replay(p));
    assert!(replayed == direct(true), "the replayed PDF differs");
    assert!(replayed != direct(false), "the control passes");
}

/// The recording says nothing; the surface it is replayed on does.
#[test]
fn a_replay_reports_what_is_wrong() {
    let fonts = bundled::book().expect("the bundled fonts load");
    let sample = Sample::new("Measured with other fonts.");
    let recording = Recording::new(|p| {
        sample.draw(p, true);
        p.fill(Rect(0., 0., f64::NAN, 1.), [0, 0, 0, 255]);
    });
    let errors = |fonts: &FontBook| {
        let mut surface = RasterSurface::new(320, 200, 1.).expect("a surface");
        recording.replay(&mut surface.painter(fonts));
        surface.take_errors()
    };
    // A book of the same faces has the same identity; one face alone has not.
    let one = FontBook::from_bytes([("text", bundled::NOTO_SANS)]).expect("the face loads");
    let stale = |e: &[PaintError]| e.iter().any(|e| matches!(e, PaintError::StaleFonts(_)));
    let bad = |e: &[PaintError]| e.iter().any(|e| matches!(e, PaintError::NonFinite(_)));
    let (same, other) = (errors(&fonts), errors(&one));
    assert!(bad(&same) && !stale(&same), "{same:?}");
    assert!(bad(&other) && stale(&other), "{other:?}");
}
