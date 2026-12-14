//! `stavro-graphics-demo`. Milestone 4: headless `--export-pdf <path>`.
//! The interactive window arrives with the native hosts (milestone 5).
//!
//! The export needs no display or GPU, and no files next to the executable:
//! the fonts are embedded in the binary by the Skia backend crate.

use stavro_graphics_demo::chart::{ChartConfig, FixtureChart, PRINT, PRINT_LYRIC_SIZE, SHEET};
use stavro_graphics_skia::{fonts::bundled, PdfDocument};
use std::io::Write;
use std::process::ExitCode;

/// The word selected in the lower sample, after its fade has finished.
const PRINT_WORD: &str = "lamp";

const USAGE: &str = "\
Stavro Graphics M0 demo

usage: stavro-graphics-demo --export-pdf <path>

  --export-pdf <path>  render the fixture chart to a Letter PDF (100% above,
                       125% with a selected word below). No display or GPU.
                       Prints the two sample regions as JSON on success.

The interactive window is not part of this milestone.";

fn export(path: &str) -> Result<String, String> {
    let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
    let chart = FixtureChart::new(
        &ChartConfig {
            text_fonts: &bundled::TEXT_FALLBACK,
            music_font: bundled::MUSIC,
            smufl_metadata: bundled::BRAVURA_METADATA,
            width: PRINT.1,
            lyric_size: PRINT_LYRIC_SIZE,
        },
        &book,
    )
    .map_err(|e| e.to_string())?;
    let [upper, lower] = chart.print_regions()?;

    let mut bytes = Vec::new();
    let result = {
        let mut doc = PdfDocument::new(&mut bytes);
        let drawn = {
            let mut page = doc.page(SHEET.0, SHEET.1);
            let mut painter = page.painter(&book);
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
        })
    };
    result?;
    if bytes.is_empty() {
        return Err("the PDF writer produced no bytes".into());
    }

    let target = std::path::Path::new(path);
    if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut file = std::fs::File::create(target).map_err(|e| format!("{path}: {e}"))?;
    file.write_all(&bytes)
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("{path}: {e}"))?;

    let region = |r: (f64, f64, f64, f64)| format!("[{}, {}, {}, {}]", r.0, r.1, r.2, r.3);
    Ok(format!(
        "{{\"pdf\": {path:?}, \"bytes\": {}, \"page\": [{}, {}], \"word\": {PRINT_WORD:?}, \"upper\": {}, \"lower\": {}}}",
        bytes.len(),
        SHEET.0,
        SHEET.1,
        region(upper),
        region(lower)
    ))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag, path] if flag == "--export-pdf" => match export(path) {
            Ok(json) => {
                println!("{json}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("stavro-graphics-demo: export failed: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
