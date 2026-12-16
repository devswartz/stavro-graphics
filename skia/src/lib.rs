//! Skia backend for Stavro Graphics.
//!
//! - [FontBook] loads faces from bundled bytes only and assigns each a
//!   [FontId](stavro_graphics::FontId). [fonts::bundled] holds the faces the
//!   demo ships.
//! - [FontBook] implements [TextMeasure](stavro_graphics::TextMeasure) as a
//!   thin facade over SkParagraph (HarfBuzz shaping, ICU line breaking), with
//!   system font fallback disabled.
//! - [RasterSurface] and [PdfDocument]/[PdfPage] are concrete Surfaces. Each
//!   lends a [SkiaPainter] for one draw pass and collects [PaintError]s that
//!   the host must check before presenting or saving.
//! - With the `gl` feature, [GlSurface] wraps the default framebuffer of the
//!   current OpenGL / WebGL 2 context (Skia Ganesh). Only the web host enables
//!   it; the desktop and Apple builds keep the prebuilt CPU-only Skia.
//!
//! - [load_image] makes a portable [Image](stavro_graphics::Image) from PNG
//!   or JPEG bytes; [OffscreenPool] lends a [SkiaOffscreen] that renders a
//!   View into a raster surface (or, with `gl`, a GPU render target) and
//!   returns its content as an image the painter can draw again.
//!
//! No first-party unsafe code: all FFI is inside `skia-safe`.
#![forbid(unsafe_code)]

pub mod fonts;
#[cfg(feature = "gl")]
mod gl;
mod offscreen;
mod painter;
mod pdf;
mod raster;
mod shaper;

pub use fonts::{FontBook, FontError};
#[cfg(feature = "gl")]
pub use gl::{GlError, GlSurface};
pub use offscreen::{
    image_from_rgba, image_pixels, load_image, OffscreenPool, OffscreenStats, SkiaImage,
    SkiaOffscreen,
};
pub use painter::{PaintError, SkiaPainter};
pub use pdf::{PdfDocument, PdfPage};
pub use raster::{decode_image, png_dpi, Pixels, RasterSurface};
pub use skia_safe;
