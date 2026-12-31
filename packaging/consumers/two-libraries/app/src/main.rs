//! The program: it owns the one font book, has one library measure with it and
//! the other draw, to pixels and to the PDF named by the first argument.
#![forbid(unsafe_code)]

use stavro_graphics_sdk::{fonts::bundled, FontBook, PdfDocument, RasterSurface, TextLayout};

const PAPER: [u8; 4] = [255; 4];

/// The dark pixels where the label goes, after drawing the badge.
fn inked(fonts: &FontBook, label: &TextLayout) -> usize {
    let mut surface = RasterSurface::new(240, 100, 2.).expect("a small surface");
    surface.clear(PAPER);
    badge::draw(&mut surface.painter(fonts), label);
    assert_eq!(surface.take_errors(), vec![]);
    let pixels = surface.pixels();
    assert_eq!(pixels.get(60, 50), badge::BLUE);
    assert_eq!(pixels.get(4, 4), PAPER);
    let area = (120..240).flat_map(|x| (20..80).map(move |y| (x, y)));
    area.filter(|&(x, y)| pixels.get(x, y)[0] < 128).count()
}

fn main() {
    let path = std::env::args().nth(1).expect("usage: app FILE.pdf");
    let fonts = bundled::book().expect("the bundled fonts load");
    let label = labels::label(&fonts, "Colour");
    let (long, short) = (
        inked(&fonts, &label),
        inked(&fonts, &labels::label(&fonts, "C")),
    );
    assert!(long > short && short > 0, "{long} and {short} dark pixels");

    let mut pdf = Vec::new();
    let mut document = PdfDocument::new(&mut pdf);
    badge::draw(&mut document.page(120., 50.).painter(&fonts), &label);
    document.finish().expect("the page drew");
    assert!(pdf.starts_with(b"%PDF-") && pdf.windows(5).any(|w| w == b"%%EOF"));
    std::fs::write(&path, &pdf).expect("the PDF is written");
    println!(
        "two libraries ok: {long} label pixels, {} PDF bytes",
        pdf.len()
    );
}
