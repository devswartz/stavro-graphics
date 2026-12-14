//! `stavro-graphics-demo`: headless `--export-pdf <path>`.
//! The interactive hosts are the native Apple apps under `apple/` (they
//! reach the same view through `stavro-graphics-ffi`).
//!
//! The export needs no display or GPU, and no files next to the executable:
//! the fonts are embedded in the binary by the Skia backend crate.

use stavro_graphics_demo::export::export_pdf;
use std::process::ExitCode;

const USAGE: &str = "\
Stavro Graphics M0 demo

usage: stavro-graphics-demo --export-pdf <path>

  --export-pdf <path>  render the fixture chart to a Letter PDF (100% above,
                       125% with a selected word below). No display or GPU.
                       Prints the two sample regions as JSON on success.

The interactive hosts are the native apps (see apple/README.md).";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag, path] if flag == "--export-pdf" => match export_pdf(std::path::Path::new(path)) {
            Ok(sheet) => {
                println!("{}", sheet.summary_json(path));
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
