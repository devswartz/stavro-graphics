//! The headless print-sheet export, shared by the `stavro-graphics-demo`
//! binary and the native hosts (through the FFI crate).
//!
//! It needs no display or GPU and no files next to the executable: the fonts
//! are embedded by the Skia backend crate.

use crate::chart::{ChartConfig, FixtureChart, PRINT, PRINT_LYRIC_SIZE, SHEET};
use stavro_graphics_skia::{fonts::bundled, FontBook, PdfDocument};
use std::io::Write;
use std::path::Path;

/// The word selected in the lower sample, after its fade has finished.
pub const PRINT_WORD: &str = "lamp";

/// A finished print sheet: the PDF bytes and the two sample regions
/// `(x, y, w, h)` in sheet points (upper 100%, lower 125%).
pub struct PrintSheet {
    pub pdf: Vec<u8>,
    pub page: (f64, f64),
    pub word: &'static str,
    pub upper: (f64, f64, f64, f64),
    pub lower: (f64, f64, f64, f64),
}

impl PrintSheet {
    /// The summary line the CLI prints and the CI validator reads.
    pub fn summary_json(&self, path: &str) -> String {
        let region = |r: (f64, f64, f64, f64)| format!("[{}, {}, {}, {}]", r.0, r.1, r.2, r.3);
        format!(
            "{{\"pdf\": {path:?}, \"bytes\": {}, \"page\": [{}, {}], \"word\": {:?}, \"upper\": {}, \"lower\": {}}}",
            self.pdf.len(),
            self.page.0,
            self.page.1,
            self.word,
            region(self.upper),
            region(self.lower)
        )
    }
}

/// Lay out the fixture at print width and draw both samples into one Letter
/// page through a PDF Surface. Fails on any paint error or an empty PDF.
pub fn print_sheet(book: &FontBook) -> Result<PrintSheet, String> {
    let chart = FixtureChart::new(
        &ChartConfig {
            text_fonts: &bundled::TEXT_FALLBACK,
            music_font: bundled::MUSIC,
            smufl_metadata: bundled::BRAVURA_METADATA,
            width: PRINT.1,
            lyric_size: PRINT_LYRIC_SIZE,
        },
        book,
    )
    .map_err(|e| e.to_string())?;
    let [upper, lower] = chart.print_regions()?;

    let mut bytes = Vec::new();
    {
        let mut doc = PdfDocument::new(&mut bytes);
        let drawn = {
            let mut page = doc.page(SHEET.0, SHEET.1);
            let mut painter = page.painter(book);
            chart.render_print_sheet(PRINT_WORD, &mut painter)
        };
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
