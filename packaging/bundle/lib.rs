//! Stavro Graphics, compiled. Everything is in the libraries beside this
//! package, which its build script finds; see README.md.
#![forbid(unsafe_code)]

extern crate stavro_graphics_sdk as compiled;
pub use compiled::*;
