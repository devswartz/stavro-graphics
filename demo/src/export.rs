//! The headless print-sheet export, shared by the `stavro-graphics-demo`
//! binary and the native hosts (through the FFI crate).
//!
//! It needs no display or GPU and no files next to the executable: the fonts
//! are embedded by the Skia backend crate.

use crate::board::BOARD;
use crate::chart::{ChartConfig, FixtureChart, PRINT, PRINT_LYRIC_SIZE, SHEET};
use crate::gallery::GALLERY;
use stavro_graphics::{Affine, Painter};
use stavro_graphics_skia::{fonts::bundled, FontBook, PdfDocument};
use std::io::Write;
use std::path::Path;

/// The word selected in the lower sample, after its fade has finished.
pub const PRINT_WORD: &str = "lamp";

/// Where page 2 places the M4 gallery: gallery units times [GALLERY_SCALE],
/// then moved to [GALLERY_ORIGIN] (points). 7/8 fits the 576 x 820 card on
/// Letter with 35 pt above; the origin is a whole number of pixels at the
/// validator's 72/(7/8) dpi, so it can crop the card at reference size.
pub const GALLERY_SCALE: f64 = 0.875;
pub const GALLERY_ORIGIN: (f64, f64) = (52.5, 35.);

/// Where page 3 places the M5 image board (points, one board unit per
/// point). The origin is a whole number of pixels at 96 dpi, the scale of
/// the board's reference capture.
pub const BOARD_ORIGIN: (f64, f64) = (18., 36.);

/// A finished print sheet: the PDF bytes, the two sample regions
/// `(x, y, w, h)` in sheet points on page 1 (upper 100%, lower 125%), and
/// the M4 path gallery's region on page 2 and the M5 board's on page 3.
pub struct PrintSheet {
    pub pdf: Vec<u8>,
    pub page: (f64, f64),
    pub word: &'static str,
    pub upper: (f64, f64, f64, f64),
    pub lower: (f64, f64, f64, f64),
    pub gallery: (f64, f64, f64, f64),
    pub gallery_scale: f64,
    pub board: (f64, f64, f64, f64),
}

impl PrintSheet {
    /// The summary line the CLI prints and the CI validator reads.
    pub fn summary_json(&self, path: &str) -> String {
        let region = |r: (f64, f64, f64, f64)| format!("[{}, {}, {}, {}]", r.0, r.1, r.2, r.3);
        format!(
            "{{\"pdf\": {path:?}, \"bytes\": {}, \"page\": [{}, {}], \"word\": {:?}, \"upper\": {}, \"lower\": {}, \"gallery\": {}, \"gallery_scale\": {}, \"board\": {}}}",
            self.pdf.len(),
            self.page.0,
            self.page.1,
            self.word,
            region(self.upper),
            region(self.lower),
            region(self.gallery),
            self.gallery_scale,
            region(self.board)
        )
    }
}

/// Lay out the fixture at print width and draw both samples into one Letter
/// page through a PDF Surface, then the M4 path gallery on page 2 (vector
/// paths, no images) and the M5 image board on page 3 (the photo cropped,
/// scaled, soft-masked and faded; translucent text; gradients; shadows;
/// multiply annotations). Print draws the board's page directly, so its
/// text stays vector text: the offscreen caches are a screen optimisation.
/// Fails on any paint error or an empty PDF.
pub fn print_sheet(book: &FontBook) -> Result<PrintSheet, String> {
    let mut chart = FixtureChart::new(&ChartConfig::bundled(PRINT.1, PRINT_LYRIC_SIZE), book)
        .map_err(|e| e.to_string())?;
    let [upper, lower] = chart.print_regions()?;
    let gallery = chart
        .gallery()
        .cloned()
        .ok_or("the chart has no M4 gallery")?;
    let board = chart.take_board().ok_or("the chart has no M5 board")?;
    if board.caches() != (None, None) {
        return Err("the print board must draw directly".into());
    }

    let mut bytes = Vec::new();
    {
        let mut doc = PdfDocument::new(&mut bytes);
        let drawn = {
            let mut page = doc.page(SHEET.0, SHEET.1);
            let mut painter = page.painter(book);
            chart.render_print_sheet(PRINT_WORD, &mut painter)
        };
        if drawn.is_ok() {
            let mut page = doc.page(SHEET.0, SHEET.1);
            let mut painter = page.painter(book);
            painter.save();
            painter.concat(
                Affine::scale(GALLERY_SCALE, GALLERY_SCALE)
                    .then(Affine::translate(GALLERY_ORIGIN.0, GALLERY_ORIGIN.1)),
            );
            gallery.render(&mut painter);
            painter.restore();
        }
        if drawn.is_ok() {
            let mut page = doc.page(SHEET.0, SHEET.1);
            let mut painter = page.painter(book);
            painter.save();
            painter.concat(Affine::translate(BOARD_ORIGIN.0, BOARD_ORIGIN.1));
            board.render(&mut painter);
            painter.restore();
        }
        drawn.and_then(|()| {
            doc.finish().map_err(|errors| {
                errors
                    .iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            })
        })?;
    }
    if bytes.is_empty() {
        return Err("the PDF writer produced no bytes".into());
    }
    Ok(PrintSheet {
        pdf: bytes,
        page: SHEET,
        word: PRINT_WORD,
        upper,
        lower,
        gallery: (
            GALLERY_ORIGIN.0,
            GALLERY_ORIGIN.1,
            GALLERY.0 * GALLERY_SCALE,
            GALLERY.1 * GALLERY_SCALE,
        ),
        gallery_scale: GALLERY_SCALE,
        board: (BOARD_ORIGIN.0, BOARD_ORIGIN.1, BOARD.0, BOARD.1),
    })
}

/// Write `bytes` to `path`, creating parent directories, and flush to disk
/// before returning so a reported success means the file is complete.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Build the print sheet with the bundled fonts and save it to `path`.
pub fn export_pdf(path: &Path) -> Result<PrintSheet, String> {
    let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
    let sheet = print_sheet(&book)?;
    write_file(path, &sheet.pdf)?;
    Ok(sheet)
}
