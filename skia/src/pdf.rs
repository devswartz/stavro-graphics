//! PDF Surface through SkPDF. Text stays vector with subset-embedded fonts.

use crate::painter::SkiaPainter;
use crate::{FontBook, PaintError};
use skia_safe::{document, pdf, Document};
use stavro_graphics::print::PageSize;
use stavro_graphics::Painter;
use std::io::Write;

/// Filtered layers (shadows, masks) are rasterized into the PDF at this
/// resolution; vectors and text stay vector. 288 dpi is four device pixels
/// per point: SkPDF scales pages by dpi/72, and only a power of two keeps a
/// Letter page exactly 612 x 792 (200 dpi gives 792.00006, one extra pixel
/// row in a 144 dpi raster); it also keeps a photo at or above its pixels.
pub const RASTER_DPI: f32 = 288.;

thread_local! {
    /// The document settings. SkPDF borrows them for a document's whole
    /// life, so each thread builds them once and keeps them (one small
    /// allocation per thread that writes PDFs).
    static METADATA: &'static pdf::Metadata<'static> = Box::leak(Box::new(pdf::Metadata {
        raster_dpi: Some(RASTER_DPI),
        ..Default::default()
    }));
}

/// A PDF being written to `W`. Add pages, then [PdfDocument::finish].
pub struct PdfDocument<'w> {
    doc: Option<Document<'w>>,
    errors: Vec<PaintError>,
}

impl<'w> PdfDocument<'w> {
    /// Start a document. Writing into a `Vec<u8>` and saving the bytes in
    /// the host keeps file errors visible; SkPDF's stream cannot report them.
    pub fn new(out: &'w mut impl Write) -> Self {
        Self {
            doc: Some(pdf::new_document(out, Some(METADATA.with(|m| *m)))),
            errors: Vec::new(),
        }
    }

    /// Begin a page of `width` x `height` points. The page is the Surface;
    /// it ends when dropped.
    pub fn page(&mut self, width: f64, height: f64) -> PdfPage<'_, 'w> {
        let doc = self.doc.take().expect("document is open until finish");
        let page = doc.begin_page((width as f32, height as f32), None);
        PdfPage {
            owner: self,
            page: Some(page),
        }
    }

    /// Begin a page of a paper size (M9). Same as [PdfDocument::page] with
    /// the paper's width and height in points, so the MediaBox is the
    /// physical paper.
    pub fn page_sized(&mut self, size: PageSize) -> PdfPage<'_, 'w> {
        self.page(size.width, size.height)
    }

    /// Close the document, flushing it to the writer. Returns the paint
    /// errors from every page; a non-empty list means the PDF is not valid
    /// output and must not be reported as a success.
    pub fn finish(mut self) -> Result<(), Vec<PaintError>> {
        if let Some(doc) = self.doc.take() {
            doc.close();
        }
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(self.errors)
        }
    }
}

/// One open PDF page: a concrete Surface in top-left points.
pub struct PdfPage<'d, 'w> {
    owner: &'d mut PdfDocument<'w>,
    page: Option<Document<'w, document::state::OnPage>>,
}

impl<'w> PdfPage<'_, 'w> {
    /// Borrow a painter. One logical unit is one point.
    pub fn painter<'a>(&'a mut self, fonts: &'a FontBook) -> impl Painter + 'a {
        let canvas = self.page.as_mut().expect("page is open").canvas();
        SkiaPainter::new(canvas, fonts, &mut self.owner.errors, 1.)
            .with_filter_masks()
            .with_source_text()
    }
}

impl Drop for PdfPage<'_, '_> {
    fn drop(&mut self) {
        if let Some(page) = self.page.take() {
            self.owner.doc = Some(page.end_page());
        }
    }
}
