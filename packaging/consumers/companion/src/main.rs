//! A minimal view in a project of its own: drawn to pixels and to a PDF page,
//! pressed through the companion's `DrawingArea`, and checked.
#![forbid(unsafe_code)]

use stavro_application::{
    DrawingArea, Event, PointerId, PointerKind, PointerPhase, PointerSample, Reply, View,
};
use stavro_graphics::{FontId, Painter, Point, Rect, Rgba, TextLayout, TextMeasure, TextStyle};
use stavro_graphics_skia::fonts::bundled;
use stavro_graphics_skia::{PdfDocument, RasterSurface};
use std::time::Duration;

const INK: Rgba = [32, 39, 47, 255];
const RESTING: Rgba = [60, 90, 160, 255];
const PRESSED: Rgba = [178, 34, 52, 255];
const BUTTON: Rect = Rect(10., 10., 40., 30.);

/// A button with a label, which changes colour when it is pressed.
struct Button {
    label: TextLayout,
    pressed: bool,
}

impl View for Button {
    fn render(&self, painter: &mut dyn Painter) {
        painter.fill(BUTTON, if self.pressed { PRESSED } else { RESTING });
        for run in self.label.place(Point(60., 10.)) {
            painter.glyphs(run.font, run.size, &run.glyphs, INK);
        }
    }

    fn on_pointer(&mut self, sample: PointerSample, _: Duration) -> Reply {
        if sample.phase != PointerPhase::Down || !BUTTON.contains(sample.at) {
            return Reply::default();
        }
        self.pressed = true;
        Reply {
            handled: true,
            redraw: true,
            ..Reply::default()
        }
    }
}

fn button(fonts: &dyn TextMeasure) -> Button {
    let faces: [FontId; 1] = [bundled::TEXT];
    let style = TextStyle {
        fonts: &faces,
        size: 16.,
    };
    let label = fonts.layout("Press", style, f64::INFINITY);
    Button {
        label: label.expect("the bundled face has the label"),
        pressed: false,
    }
}

fn main() {
    let fonts = bundled::book().expect("the bundled fonts load");
    let view = button(&fonts);

    // Pixels, at two device pixels per unit.
    let mut raster = RasterSurface::new(240, 100, 2.).expect("a small surface");
    raster.clear([255; 4]);
    view.render(&mut raster.painter(&fonts));
    assert_eq!(raster.take_errors(), vec![]);
    let pixels = raster.pixels();
    assert_eq!(pixels.get(60, 50), RESTING);
    assert_eq!(pixels.get(4, 4), [255; 4]);
    let label = (120..240).flat_map(|x| (20..80).map(move |y| (x, y)));
    let inked = label.filter(|&(x, y)| pixels.get(x, y)[0] < 128).count();
    assert!(inked > 50, "the label drew {inked} dark pixels");

    // The same view on a PDF page.
    let mut pdf = Vec::new();
    let mut document = PdfDocument::new(&mut pdf);
    view.render(&mut document.page(120., 50.).painter(&fonts));
    document.finish().expect("the page drew");
    assert!(pdf.starts_with(b"%PDF-") && pdf.windows(5).any(|w| w == b"%%EOF"));

    // And as a control a host embeds.
    let mut area = DrawingArea::new(view, (120., 50.), 1., fonts);
    let at = Point(20., 20.);
    let press = PointerSample::new(PointerId(1), PointerKind::Mouse, PointerPhase::Down, at);
    assert!(area.input(Event::Pointer(press), Duration::ZERO).handled);
    let frame = area.render_rgba().expect("a frame");
    let i = 4 * (25 * frame.width + 30) as usize;
    assert_eq!(frame.data[i..i + 4], PRESSED);

    println!(
        "companion consumer ok: {inked} label pixels, {} PDF bytes",
        pdf.len()
    );
}
