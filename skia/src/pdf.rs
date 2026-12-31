//! PDF Surface through SkPDF. Text stays vector with subset-embedded fonts.
//!
//! SkPDF takes a stream and ignores what goes wrong on it, so it is only
//! ever given memory. [PdfDocument::write_to] writes the finished bytes and
//! reports the errors of the writer.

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

/// Why [PdfDocument::write_to] delivered no PDF.
#[non_exhaustive]
#[derive(Debug)]
pub enum PdfError {
    /// Something could not be drawn. Nothing was written.
    Paint(Vec<PaintError>),
    /// The document has no page, so there is no PDF. Nothing was written.
    NoPages,
    /// The writer failed. What it has taken is not a whole PDF, or may not
    /// have arrived.
    Write(std::io::Error),
}

impl std::fmt::Display for PdfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PdfError::Paint(errors) => {
                write!(f, "the PDF is missing content")?;
                errors.iter().try_for_each(|e| write!(f, "; {e}"))
            }
            PdfError::NoPages => write!(f, "the PDF has no page"),
            PdfError::Write(e) => write!(f, "the PDF could not be written: {e}"),
        }
    }
}

impl std::error::Error for PdfError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PdfError::Write(e) => Some(e),
            _ => None,
        }
    }
}

/// A PDF being made in memory. Add pages, then [PdfDocument::finish]; or let
/// [PdfDocument::write_to] do both and deliver the bytes to a writer.
pub struct PdfDocument<'w> {
    doc: Option<Document<'w>>,
    errors: Vec<PaintError>,
}

impl<'w> PdfDocument<'w> {
    /// Start a document whose bytes go to `out`, which should be empty. They
    /// are a whole PDF once [PdfDocument::finish] has returned `Ok`.
    pub fn new(out: &'w mut Vec<u8>) -> Self {
        Self {
            doc: Some(pdf::new_document(out, Some(METADATA.with(|m| *m)))),
            errors: Vec::new(),
        }
    }

    /// Make a whole document with `draw` and write it to `out`, then flush
    /// `out`. On a drawing error, or with no page, nothing is written. A file
    /// still needs `sync_all` to be known to be on disk.
    ///
    /// ```
    /// use stavro_graphics_skia::PdfDocument;
    /// let mut out = Vec::new(); // or a file, or a socket
    /// PdfDocument::write_to(&mut out, |pdf| {
    ///     pdf.page(612., 792.);
    /// })?;
    /// # Ok::<(), stavro_graphics_skia::PdfError>(())
    /// ```
    pub fn write_to<W: Write + ?Sized>(
        out: &mut W,
        draw: impl FnOnce(&mut PdfDocument<'_>),
    ) -> Result<(), PdfError> {
        let mut bytes = Vec::new();
        let mut doc = PdfDocument::new(&mut bytes);
        draw(&mut doc);
        doc.finish().map_err(PdfError::Paint)?;
        // SkPDF writes nothing at all for a document without pages.
        if bytes.is_empty() {
            return Err(PdfError::NoPages);
        }
        out.write_all(&bytes)
            .and_then(|()| out.flush())
            .map_err(PdfError::Write)
    }

    /// Begin a page of `width` x `height` points. The page is the Surface;
    /// it ends when dropped. The file states the size to the nearest quarter
    /// point (A4 becomes 595.25 x 842); what is drawn keeps its own places.
    /// A side that is not a finite positive number is reported by
    /// [PdfDocument::finish] as [PaintError::NonFinite].
    pub fn page(&mut self, width: f64, height: f64) -> PdfPage<'_, 'w> {
        let doc = self.doc.take().expect("document is open until finish");
        let mut size = (width as f32, height as f32);
        // SkPDF has no page of no size, and would take an infinite one.
        if ![size.0, size.1].iter().all(|v| v.is_finite() && *v > 0.) {
            self.errors.push(PaintError::NonFinite("page size"));
            size = (1., 1.);
        }
        let page = doc.begin_page(size, None);
        PdfPage {
            owner: self,
            page: Some(page),
        }
    }

    /// Begin a page of a paper size (M9). Same as [PdfDocument::page] with
    /// the paper's width and height in points, so the MediaBox is the
    /// physical paper (to the quarter point of [PdfDocument::page]).
    pub fn page_sized(&mut self, size: PageSize) -> PdfPage<'_, 'w> {
        self.page(size.width, size.height)
    }

    /// Close the document, which completes its bytes. Returns the paint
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
