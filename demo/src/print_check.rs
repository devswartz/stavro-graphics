//! M9 printing: the annotated page's exports and the acceptance suite,
//! shared by the demo binary, the native Apple apps (through the FFI) and
//! the wasm build. Every export draws the one [AnnotatedPage] View; a
//! [Tee] painter records what each surface was asked to draw so the
//! checks can prove the PDF, the PNGs, the screen and the preview got the
//! same drawing.

use crate::board::PHOTO_PNG;
use crate::page::{ops_text, AnnotatedPage, Paper};
use stavro_graphics::recording::{Op, Surface};
use stavro_graphics::{
    Affine, FontId, Glyph, Image, Layer, Mesh, Paint, Painter, Path, Point, Rect, Rgba, Stroke,
    Transform, View,
};
use stavro_graphics_skia::{load_image, FontBook, PdfDocument, RasterSurface};

/// The dpi every target exports PNGs at (Letter), and A4's.
pub const LETTER_DPIS: [f64; 3] = [72., 144., 300.];
pub const A4_DPIS: [f64; 1] = [144.];

/// Lay the page out on `paper` with the bundled fonts and the M5 photo.
pub fn page(paper: Paper, book: &FontBook) -> Result<AnnotatedPage, String> {
    let photo = load_image(PHOTO_PNG, 1.).ok_or("the M5 photo did not decode")?;
    AnnotatedPage::new(paper, book, photo)
}

/// Forwards every call to two painters: a real surface and the recorder.
pub struct Tee<'a, 'b>(pub &'a mut dyn Painter, pub &'b mut dyn Painter);

impl Painter for Tee<'_, '_> {
    fn save(&mut self) {
        self.0.save();
        self.1.save();
    }
    fn restore(&mut self) {
        self.0.restore();
        self.1.restore();
    }
    fn transform(&mut self, t: Transform) {
        self.0.transform(t);
        self.1.transform(t);
    }
    fn clip(&mut self, r: Rect) {
        self.0.clip(r);
        self.1.clip(r);
    }
    fn fill(&mut self, r: Rect, c: Rgba) {
        self.0.fill(r, c);
        self.1.fill(r, c);
    }
    fn line(&mut self, a: Point, b: Point, w: f64, c: Rgba) {
        self.0.line(a, b, w, c);
        self.1.line(a, b, w, c);
    }
    fn glyphs(&mut self, f: FontId, size: f64, g: &[Glyph], c: Rgba) {
        self.0.glyphs(f, size, g, c);
        self.1.glyphs(f, size, g, c);
    }
    fn polyline(&mut self, p: &[Point], w: f64, c: Rgba) {
        self.0.polyline(p, w, c);
        self.1.polyline(p, w, c);
    }
    fn concat(&mut self, m: Affine) {
        self.0.concat(m);
        self.1.concat(m);
    }
    fn clip_path(&mut self, p: &Path) {
        self.0.clip_path(p);
        self.1.clip_path(p);
    }
    fn fill_path(&mut self, p: &Path, paint: &Paint) {
        self.0.fill_path(p, paint);
        self.1.fill_path(p, paint);
    }
    fn stroke_path(&mut self, p: &Path, s: &Stroke, paint: &Paint) {
        self.0.stroke_path(p, s, paint);
        self.1.stroke_path(p, s, paint);
    }
    fn draw_image(&mut self, i: &Image, src: Rect, dst: Rect, o: f64) {
        self.0.draw_image(i, src, dst, o);
        self.1.draw_image(i, src, dst, o);
    }
    fn save_layer(&mut self, l: &Layer) {
        self.0.save_layer(l);
        self.1.save_layer(l);
    }
    fn draw_mesh(&mut self, i: &Image, m: &Mesh, o: f64) {
        self.0.draw_mesh(i, m, o);
        self.1.draw_mesh(i, m, o);
    }
}

/// An export and the drawing its surface was asked for.
pub struct Export {
    pub bytes: Vec<u8>,
    pub ops: Vec<Op>,
}

fn paint_errors(e: Vec<stavro_graphics_skia::PaintError>) -> String {
    format!("paint errors: {e:?}")
}

/// One PDF page of the physical paper size with `draw` on it.
fn pdf_with(
    paper: Paper,
    book: &FontBook,
    draw: impl FnOnce(&mut dyn Painter),
) -> Result<Export, String> {
    let mut bytes = Vec::new();
    let mut rec = Surface::default();
    {
        let mut doc = PdfDocument::new(&mut bytes);
        {
            let mut page = doc.page_sized(paper.size());
            let mut painter = page.painter(book);
            let mut r = rec.painter();
            draw(&mut Tee(&mut painter, &mut r));
        }
        doc.finish().map_err(paint_errors)?;
    }
    if bytes.is_empty() {
        return Err("the PDF is empty".into());
    }
    Ok(Export {
        bytes,
        ops: rec.ops,
    })
}

/// The page as a one-page PDF of the paper's size.
pub fn page_pdf(page: &AnnotatedPage, book: &FontBook) -> Result<Export, String> {
    pdf_with(page.paper(), book, |p| page.render(p))
}

/// The overlay sheet for the page's paper.
pub fn overlay_pdf(page: &AnnotatedPage, book: &FontBook) -> Result<Export, String> {
    pdf_with(page.paper(), book, |p| page.render_overlay(p))
}

/// The page as a PNG at `dpi` (pixels = points x dpi / 72), carrying its
/// resolution in `pHYs`.
pub fn page_png(page: &AnnotatedPage, dpi: f64, book: &FontBook) -> Result<Export, String> {
    let mut surface =
        RasterSurface::page(page.size(), dpi).ok_or_else(|| format!("no {dpi} dpi surface"))?;
    let mut rec = Surface::default();
    {
        let mut painter = surface.painter(book);
        let mut r = rec.painter();
        page.render(&mut Tee(&mut painter, &mut r));
    }
    let errors = surface.take_errors();
    if !errors.is_empty() {
        return Err(paint_errors(errors));
    }
    let bytes = surface
        .encode_png_at_dpi(dpi)
        .ok_or("PNG encoding failed")?;
    Ok(Export {
        bytes,
        ops: rec.ops,
    })
}

/// The page's drawing as the comparison text (see [ops_text]).
pub fn page_ops(page: &AnnotatedPage) -> String {
    let mut rec = Surface::default();
    page.render(&mut rec.painter());
    ops_text(&rec.ops)
}

/// Developer tool: write the page as `<path>` (PDF when it ends in .pdf,
/// otherwise a PNG at `dpi`).
pub fn write_one(path: &str, paper: Paper, dpi: f64, book: &FontBook) -> Result<(), String> {
    let p = page(paper, book)?;
    let e = if path.ends_with(".pdf") {
        page_pdf(&p, book)?
    } else {
        page_png(&p, dpi, book)?
    };
    std::fs::write(path, e.bytes).map_err(|e| format!("{path}: {e}"))
}
