//! `stavro-graphics-web`.
//!
//! On `wasm32-unknown-emscripten` this is the browser host (see `web.rs`);
//! with `--parity` it prints the layout dump instead. Natively it only
//! prints the desktop reference dump for the parity test.
#![cfg_attr(not(target_os = "emscripten"), forbid(unsafe_code))]
// Three calls allow it, where `web.rs` makes a surface on a WebGL context.
#![cfg_attr(target_os = "emscripten", deny(unsafe_code))]

#[cfg(target_os = "emscripten")]
mod sdk_check;
#[cfg(target_os = "emscripten")]
use sdk_check::fixture; // the SDK's checks name `crate::fixture`
#[cfg(target_os = "emscripten")]
mod web;

use stavro_graphics_skia::fonts::bundled;
use stavro_graphics_web::parity;

fn print_dump(target: &str) -> std::process::ExitCode {
    let result = bundled::book()
        .map_err(|e| format!("bundled fonts: {e}"))
        .and_then(|book| parity::dump(&book, target));
    match result {
        Ok(v) => {
            println!("{v}");
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("stavro-graphics-web: parity dump failed: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "emscripten"))]
fn main() -> std::process::ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("--parity") => print_dump("desktop"),
        _ => {
            eprintln!("usage: stavro-graphics-web --parity   (prints the desktop layout dump)");
            std::process::ExitCode::from(2)
        }
    }
}

#[cfg(target_os = "emscripten")]
fn main() -> std::process::ExitCode {
    if std::env::args().any(|a| a == "--parity") {
        return print_dump("web");
    }
    web::run();
    std::process::ExitCode::SUCCESS
}
