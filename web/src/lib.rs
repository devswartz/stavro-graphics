//! The web host for Stavro Graphics M0: the demo chart compiled to
//! `wasm32-unknown-emscripten` and drawn in a browser canvas.
//!
//! Everything here is portable Rust and is tested natively: the page-width
//! policy, the input lines the page sends, and the layout dump the parity
//! test compares between the desktop build and the wasm build. The browser
//! wiring lives in `main.rs` (wasm) and `static/` (the page).
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod host;
pub mod parity;
pub mod warm;
