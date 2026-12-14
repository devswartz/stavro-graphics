//! PDF Surface through SkPDF. Text stays vector with subset-embedded fonts.

use crate::{FontBook, PaintError, SkiaPainter};
use skia_safe::{document, pdf, Document};
use std::io::Write;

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
            doc: Some(pdf::new_document(out, None)),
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
    pub fn painter<'a>(&'a mut self, fonts: &'a FontBook) -> SkiaPainter<'a> {
        let canvas = self.page.as_mut().expect("page is open").canvas();
        SkiaPainter::new(canvas, fonts, &mut self.owner.errors, 1.)
    }
}

impl Drop for PdfPage<'_, '_> {
    fn drop(&mut self) {
        if let Some(page) = self.page.take() {
            self.owner.doc = Some(page.end_page());
        }
    }
}
