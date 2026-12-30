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
//! - [GlSurface] wraps the default framebuffer of the current OpenGL /
//!   WebGL 2 context (Skia Ganesh). It exists on Windows and Linux (whose
//!   Skia build always has GL) and with the `gl` feature (the web host).
//!   Apple builds keep the prebuilt CPU-only Skia.
//! - With the `desktop-gl` feature on Windows and Linux, [GlShare] makes
//!   winit windows that all draw with one glutin OpenGL context, each a
//!   [GlWindow] around a [GlSurface]: the desktop demo's GPU renderer.
//!
//! - [load_image] makes a portable [Image](stavro_graphics::Image) from PNG
//!   or JPEG bytes; [OffscreenPool] lends a [SkiaOffscreen] that draws a
//!   closure or a View into a raster surface (or, with `gl`, a GPU render
//!   target) and returns its content as an image the painter can draw again.
//!
//! - [RetainedFrame] keeps the last CPU frame and repaints only its
//!   [Damage](stavro_graphics::Damage), to the same pixels as a full paint.
//!
//! No first-party unsafe code, except four functions in the `desktop-gl`
//! module (GL context creation, window surface creation, the driver's reset
//! status, and the WGL display and pixel format; docs/DESKTOP-GPU.md).
//! Without that feature the crate is `forbid(unsafe_code)`; with it, it is
//! `deny(unsafe_code)` and only those functions allow it.
#![cfg_attr(
    not(all(feature = "desktop-gl", any(windows, target_os = "linux"))),
    forbid(unsafe_code)
)]
#![cfg_attr(
    all(feature = "desktop-gl", any(windows, target_os = "linux")),
    deny(unsafe_code)
)]
#![warn(missing_docs)]

/// Compiles and runs the README's example.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

#[cfg(all(feature = "desktop-gl", any(windows, target_os = "linux")))]
mod desktop_gl;
pub mod fonts;
#[cfg(any(feature = "gl", windows, target_os = "linux"))]
mod gl;
mod offscreen;
mod painter;
mod pdf;
mod raster;
mod retained;
mod shaper;

#[cfg(all(feature = "desktop-gl", any(windows, target_os = "linux")))]
pub use desktop_gl::{GlInfo, GlShare, GlWindow};
pub use fonts::{FontBook, FontError};
#[cfg(any(feature = "gl", windows, target_os = "linux"))]
pub use gl::{GlError, GlSurface};
pub use offscreen::{
    image_from_rgba, image_pixels, load_image, OffscreenPool, OffscreenStats, SkiaImage,
    SkiaOffscreen,
};
pub use painter::{PaintError, SkiaPainter};
pub use pdf::{PdfDocument, PdfPage};
pub use raster::{decode_image, png_dpi, Pixels, RasterSurface};
pub use retained::{PixelRect, RetainedError, RetainedFrame};
pub use skia_safe;
