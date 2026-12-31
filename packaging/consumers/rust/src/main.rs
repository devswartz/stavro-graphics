//! A drawing outside the Stavro Graphics repository, made with the SDK
//! alone: to pixels, to a PDF page and to an offscreen image that is
//! then used twice. No window, no input and no `View`.
#![cfg_attr(not(feature = "gl"), forbid(unsafe_code))]
// One call allows it: the surface on the program's GL context, in `on_gpu`.
#![cfg_attr(feature = "gl", deny(unsafe_code))]

use stavro_graphics_sdk::fonts::bundled;
use stavro_graphics_sdk::{
    FontId, Offscreen, OffscreenPool, Painter, PdfDocument, Point, RasterSurface, Rect, Rgba,
    TextLayout, TextMeasure, TextStyle,
};

const INK: Rgba = [32, 39, 47, 255];
const BLUE: Rgba = [60, 90, 160, 255];
const PAPER: Rgba = [255; 4];
const SWATCH: Rect = Rect(10., 10., 40., 30.);

/// The one drawing, for every surface.
fn draw(painter: &mut dyn Painter, label: &TextLayout) {
    painter.fill(SWATCH, BLUE);
    for run in label.place(Point(60., 10.)) {
        painter.glyphs(run.font, run.size, &run.glyphs, INK);
    }
}

/// A white surface of 240 x 100 pixels, two per unit.
fn sheet() -> RasterSurface {
    let mut raster = RasterSurface::new(240, 100, 2.).expect("a small surface");
    raster.clear(PAPER);
    raster
}

/// On the GPU, into the GL context the program made current. A headless run has
/// none, and the SDK says so.
#[cfg(feature = "gl")]
fn on_gpu(fonts: &stavro_graphics_sdk::FontBook, label: &TextLayout) {
    use stavro_graphics_sdk::GlSurface;
    // SAFETY: this program makes no GL context, so there is none to keep
    // current. One that does would make it current before this and leave it so.
    #[allow(unsafe_code)]
    let surface = unsafe { GlSurface::new_current(240, 100, 0, 2.) };
    match surface {
        Ok(mut surface) => {
            surface.clear(PAPER);
            draw(&mut surface.painter(fonts), label);
            assert_eq!(surface.take_errors(), vec![]);
            println!("drawn on the GPU");
        }
        Err(error) => println!("no GPU surface here: {error}"),
    }
}

fn main() {
    let fonts = bundled::book().expect("the bundled fonts load");
    let faces: [FontId; 1] = [bundled::TEXT];
    let style = TextStyle {
        fonts: &faces,
        size: 16.,
    };
    let label = fonts.layout("Colour", style, f64::INFINITY);
    let label = label.expect("the bundled face has the label");

    // Pixels.
    let mut raster = sheet();
    draw(&mut raster.painter(&fonts), &label);
    assert_eq!(raster.take_errors(), vec![]);
    let pixels = raster.pixels();
    assert_eq!(pixels.get(60, 50), BLUE);
    assert_eq!(pixels.get(4, 4), PAPER);
    let area = (120..240).flat_map(|x| (20..80).map(move |y| (x, y)));
    let inked = area.filter(|&(x, y)| pixels.get(x, y)[0] < 128).count();
    assert!(inked > 50, "the label drew {inked} dark pixels");

    // The same drawing on a PDF page.
    let mut pdf = Vec::new();
    let mut document = PdfDocument::new(&mut pdf);
    draw(&mut document.page(120., 50.).painter(&fonts), &label);
    document.finish().expect("the page drew");
    assert!(pdf.starts_with(b"%PDF-") && pdf.windows(5).any(|w| w == b"%%EOF"));

    // And once into an image, which is then drawn in two places.
    let mut pool = OffscreenPool::new();
    let image = pool
        .raster(&fonts)
        .paint(120., 50., 1., None, &mut |p| draw(p, &label))
        .expect("an offscreen image");
    let mut twice = sheet();
    {
        let mut painter = twice.painter(&fonts);
        let whole = Rect(0., 0., 120., 50.);
        for x in [0., 60.] {
            painter.draw_image(&image, whole, Rect(x, 0., 60., 25.), 1.);
        }
    }
    assert_eq!(twice.take_errors(), vec![]);
    let pixels = twice.pixels();
    for x in [30, 150] {
        assert_eq!(pixels.get(x, 25), BLUE, "the copy at {x}");
    }
    assert_eq!(pixels.get(2, 2), PAPER);

    #[cfg(feature = "gl")]
    on_gpu(&fonts, &label);

    println!("consumer ok: {inked} label pixels, {} PDF bytes", pdf.len());
}
