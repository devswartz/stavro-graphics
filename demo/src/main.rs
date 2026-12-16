//! `stavro-graphics-demo`: the desktop window (winit + software Skia), the
//! scripted `--smoke` run, and headless `--export-pdf <path>`. The native
//! Apple apps under `apple/` reach the same view through `stavro-graphics-ffi`.
//!
//! The export needs no display or GPU, and no files next to the executable:
//! the fonts are embedded in the binary by the Skia backend crate.

use stavro_graphics_demo::export::export_pdf;
use std::process::ExitCode;

const USAGE: &str = "\
Stavro Graphics M0 demo

usage: stavro-graphics-demo                  open the window
       stavro-graphics-demo --smoke          scripted window run: replay input,
                                             two idle seconds, print timings
       stavro-graphics-demo --export-pdf <path>

  --export-pdf <path>  render the fixture chart to a Letter PDF (100% above,
                       125% with a selected word below). No display or GPU.
                       Prints the two sample regions as JSON on success.

The window is a winit + softbuffer host with software rendering. Click a word
to select it (200 ms fade), press Z to toggle 100% / 125%, Ctrl + wheel zooms,
the wheel pans. The macOS and iPad hosts are the native apps (see apple/README.md).";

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
        #[cfg(feature = "window")]
        [] => window_exit(false),
        #[cfg(feature = "window")]
        [flag] if flag == "--smoke" => window_exit(true),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[cfg(feature = "window")]
fn window_exit(smoke: bool) -> ExitCode {
    match stavro_graphics_demo::window::run(smoke) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("stavro-graphics-demo: {e}");
            ExitCode::FAILURE
        }
    }
}
