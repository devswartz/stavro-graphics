//! Stavro Graphics in one crate, without the name of a renderer.
//!
//! Everything of [`stavro_graphics`] is here: [Painter], [TextMeasure],
//! paths, images, animation and page geometry. Beside it are the surfaces of
//! the renderer:
//!
//! - [FontBook] loads fonts from bytes and measures text.
//! - [RasterSurface] draws to pixels, [PdfDocument] to PDF pages, and
//!   [RetainedFrame] repaints only what changed.
//! - [OffscreenPool] draws into images that are then drawn again.
//! - With the feature `gl`, `GlSurface` draws on the GPU, through the OpenGL
//!   or WebGL 2 context the program made current.
//!
//! Every surface lends a [Painter], and every pool an [Offscreen], so drawing
//! code that takes `&mut dyn Painter` is the same for all of them.
//!
//! The feature `test-support` adds the module `recording` for tests.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Compiles and runs the README's example.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

#[doc(inline)]
pub use stavro_graphics::*;
// By name, so that nothing gets in unnoticed; packaging/check-backend.py
// fails if this list and the renderer's public items differ.
#[doc(inline)]
pub use stavro_graphics_skia::{
    decode_image, fonts, image_from_rgba, image_pixels, load_image, png_dpi, purge_caches,
    FaceInfo, FontBook, FontError, FontMatch, FontSlant, FontStyle, OffscreenPool, OffscreenStats,
    PaintError, PdfDocument, PdfError, PdfPage, PixelRect, Pixels, PoolOffscreen, RasterSurface,
    RetainedError, RetainedFrame,
};
#[cfg(feature = "gl")]
#[doc(inline)]
pub use stavro_graphics_skia::{GlError, GlSurface};
