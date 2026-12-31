//! Skia backend for Stavro Graphics.
//!
//! - [FontBook] loads faces from bundled bytes only and assigns each a
//!   [FontId](stavro_graphics::FontId). [fonts::bundled] holds the faces the
//!   demo ships.
//! - [FontBook] implements [TextMeasure](stavro_graphics::TextMeasure) as a
//!   thin facade over SkParagraph (HarfBuzz shaping, ICU line breaking), with
//!   system font fallback disabled.
//! - [RasterSurface] and [PdfDocument]/[PdfPage] are concrete Surfaces. Each
//!   lends a [Painter](stavro_graphics::Painter) for one draw pass and collects [PaintError]s that
//!   the host must check before presenting or saving.
//! - [GlSurface] wraps the default framebuffer of the current OpenGL /
//!   WebGL 2 context (Skia Ganesh). It exists on Windows and Linux (whose
//!   Skia build always has GL) and with the `gl` feature (the web host).
//!   Apple builds keep the prebuilt CPU-only Skia.
//! - With the `desktop-gl` feature on Windows and Linux, `GlShare` makes
//!   winit windows that all draw with one glutin OpenGL context, each a
//!   `GlWindow` around a [GlSurface]: the desktop demo's GPU renderer.
//!
//! - [load_image] makes a portable [Image](stavro_graphics::Image) from PNG
//!   or JPEG bytes; [OffscreenPool] lends an
//!   [Offscreen](stavro_graphics::Offscreen) that draws a closure into a raster surface (or, with `gl`, a GPU render
//!   target) and returns its content as an image the painter can draw again.
//!
//! - [RetainedFrame] keeps the last CPU frame and repaints only its
//!   [Damage](stavro_graphics::Damage), to the same pixels as a full paint.
//!
//! The only first-party unsafe operations are in four functions of the
//! `desktop-gl` module (GL context creation, window surface creation, the
//! driver's reset status, and the WGL display and pixel format;
//! docs/DESKTOP-GPU.md). `GlSurface::new_current` and `GlSurface::with_loader`
//! are each an `unsafe fn`, because their caller has rules to keep. A build
//! without [GlSurface] is `forbid(unsafe_code)`; one with it is
//! `deny(unsafe_code)`, and only those six functions allow it.
#![cfg_attr(
    not(any(feature = "gl", windows, target_os = "linux")),
    forbid(unsafe_code)
)]
#![cfg_attr(any(feature = "gl", windows, target_os = "linux"), deny(unsafe_code))]
#![deny(unsafe_op_in_unsafe_fn)]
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
pub use fonts::{FaceInfo, FontBook, FontError, FontMatch, FontSlant, FontStyle};
#[cfg(any(feature = "gl", windows, target_os = "linux"))]
pub use gl::{GlError, GlSurface};
pub use offscreen::{
    image_from_rgba, image_pixels, load_image, OffscreenPool, OffscreenStats, PoolOffscreen,
};
pub use painter::PaintError;
pub use pdf::{PdfDocument, PdfError, PdfPage};
pub use raster::{decode_image, png_dpi, Pixels, RasterSurface};
pub use retained::{PixelRect, RetainedError, RetainedFrame};

/// Free the process-wide caches of fonts, glyphs and decoded images. They fill
/// again as things are drawn. For a memory warning, or after a surface that
/// drew a lot has closed.
pub fn purge_caches() {
    skia_safe::graphics::purge_all_caches();
}

/// **Not part of the SDK.** Skia itself, for programs of this repository that
/// examine the renderer (the demo's example `first_launch`). It may change or
/// go in any version; `packaging/check-backend.py` keeps it out of the SDK.
#[cfg(feature = "_backend-access")]
pub mod backend {
    pub use skia_safe;

    /// Draw `window` with a Skia context the caller made over its GL context
    /// (with that current), in place of the library's own, which is freed.
    /// From here on the window treats it as its own: it abandons it when the GL
    /// context is lost or goes, so clones the caller kept call no GL then.
    ///
    /// Use it with one window on the context: the next present of another one
    /// fails, and this window's context is then lost too.
    ///
    /// After an error the window has not taken `context`, and does not abandon
    /// it: the caller drops every clone while the GL context is current.
    #[cfg(all(feature = "desktop-gl", any(windows, target_os = "linux")))]
    pub fn replace_context(
        window: &mut crate::GlWindow,
        context: skia_safe::gpu::DirectContext,
    ) -> Result<(), String> {
        window.replace_context(context)
    }
}
