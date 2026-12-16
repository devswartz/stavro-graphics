//! GPU Surface over the current OpenGL / WebGL 2 context (feature `gl`).
//!
//! Skia's Ganesh GL backend draws straight into the context's default
//! framebuffer (framebuffer 0). The host creates the context, makes it
//! current, sizes the drawable to the backing store and presents it; this
//! Surface only lends a [SkiaPainter] and flushes Skia's work to GL. Nothing
//! here reads pixels back except [GlSurface::pixels], which exists for tests
//! and parity checks and must not be called on the interactive path.

use crate::{FontBook, PaintError, Pixels, SkiaPainter};
use skia_safe::gpu::{
    self, backend_render_targets, direct_contexts, gl::FramebufferInfo, gl::Interface,
    DirectContext, SurfaceOrigin,
};
use skia_safe::{AlphaType, Color, ColorType, ImageInfo};
use stavro_graphics::Rgba;

/// `GL_RGBA8`, the format of a WebGL 2 / GLES default framebuffer with alpha.
const GL_RGBA8: u32 = 0x8058;

/// Why a [GlSurface] could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlError {
    /// No GL interface: no current context, or Skia was built without GL.
    NoInterface,
    /// Skia refused the context (for example, an unsupported GL version).
    NoContext,
    /// The default framebuffer could not be wrapped at this size.
    BadSize(u32, u32),
}

impl std::fmt::Display for GlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoInterface => write!(f, "no current GL context for Skia"),
            Self::NoContext => write!(f, "Skia could not create a GL direct context"),
            Self::BadSize(w, h) => write!(f, "cannot wrap a {w} x {h} default framebuffer"),
        }
    }
}

impl std::error::Error for GlError {}

/// The default framebuffer of the current GL context as a Skia surface.
///
/// The GL context must stay current on this thread for the Surface's
/// lifetime (a browser page has one thread and one context, so it does).
pub struct GlSurface {
    // Field order: the surface must drop before the context that owns it.
    surface: skia_safe::Surface,
    context: DirectContext,
    stencil_bits: usize,
    device_scale: f64,
    errors: Vec<PaintError>,
}

impl GlSurface {
    /// Wrap framebuffer 0 of the current context at `width` x `height`
    /// device pixels. `stencil_bits` must match the context's default
    /// framebuffer (8 when the WebGL context was created with
    /// `stencil: true`, else 0). `device_scale` maps logical units to pixels.
    pub fn new_current(
        width: u32,
        height: u32,
        stencil_bits: usize,
        device_scale: f64,
    ) -> Result<Self, GlError> {
        let interface = Interface::new_native().ok_or(GlError::NoInterface)?;
        let mut context = direct_contexts::make_gl(interface, None).ok_or(GlError::NoContext)?;
        let surface = wrap(&mut context, width, height, stencil_bits)?;
        Ok(Self {
            surface,
            context,
            stencil_bits,
            device_scale: checked_scale(device_scale)?,
            errors: Vec::new(),
        })
    }

    /// Re-wrap the default framebuffer after the host resized the drawable,
    /// keeping the GL context and Skia's caches (glyph atlas, programs).
    pub fn resize(&mut self, width: u32, height: u32, device_scale: f64) -> Result<(), GlError> {
        self.device_scale = checked_scale(device_scale)?;
        if width != self.width() || height != self.height() {
            self.surface = wrap(&mut self.context, width, height, self.stencil_bits)?;
        }
        Ok(())
    }

    pub fn width(&self) -> u32 {
        self.surface.width() as u32
    }

    pub fn height(&self) -> u32 {
        self.surface.height() as u32
    }

    pub fn device_scale(&self) -> f64 {
        self.device_scale
    }

    /// Fill every pixel, ignoring transforms and clips.
    pub fn clear(&mut self, [r, g, b, a]: Rgba) {
        self.surface.canvas().clear(Color::from_argb(a, r, g, b));
    }

    /// Borrow a painter for one draw pass, in logical units.
    pub fn painter<'a>(&'a mut self, fonts: &'a FontBook) -> SkiaPainter<'a> {
        let scale = self.device_scale;
        SkiaPainter::new(self.surface.canvas(), fonts, &mut self.errors, scale)
    }

    /// Errors collected since the last check. Call after each pass.
    pub fn take_errors(&mut self) -> Vec<PaintError> {
        std::mem::take(&mut self.errors)
    }

    /// Send the pass to GL without waiting for the GPU. The host presents
    /// afterwards (a browser composites the canvas when the frame callback
    /// returns). Returns false if Skia reported a failed flush or submit.
    pub fn flush(&mut self) -> bool {
        self.context.flush_and_submit().is_ok()
    }

    /// The context was lost: drop GPU resources without touching GL.
    pub fn abandon(&mut self) {
        self.context.abandon();
    }

    /// Bytes Skia holds in GPU resources (textures, buffers) right now.
    pub fn gpu_resource_bytes(&self) -> usize {
        self.context.resource_cache_usage().resource_bytes
    }

    /// **Test and parity only:** read the framebuffer back as unpremultiplied
    /// RGBA, top row first. This stalls on the GPU. Call it after drawing
    /// and before the host presents (WebGL clears the drawing buffer once
    /// the frame is composited unless `preserveDrawingBuffer` is set).
    pub fn pixels(&mut self) -> Option<Pixels> {
        let (w, h) = (self.surface.width(), self.surface.height());
        let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None);
        let mut data = vec![0u8; (w * h * 4) as usize];
        self.surface
            .read_pixels(&info, &mut data, (w * 4) as usize, (0, 0))
            .then_some(Pixels {
                width: w as u32,
                height: h as u32,
                data,
            })
    }
}

fn checked_scale(device_scale: f64) -> Result<f64, GlError> {
    if device_scale.is_finite() && device_scale > 0. {
        Ok(device_scale)
    } else {
        Err(GlError::BadSize(0, 0))
    }
}

fn wrap(
    context: &mut DirectContext,
    width: u32,
    height: u32,
    stencil_bits: usize,
) -> Result<skia_safe::Surface, GlError> {
    let bad = GlError::BadSize(width, height);
    let size = (
        i32::try_from(width).map_err(|_| bad.clone())?,
        i32::try_from(height).map_err(|_| bad.clone())?,
    );
    if size.0 == 0 || size.1 == 0 {
        return Err(bad);
    }
    let info = FramebufferInfo {
        fboid: 0,
        format: GL_RGBA8,
        protected: gpu::Protected::No,
    };
    let target = backend_render_targets::make_gl(size, 0, stencil_bits, info);
    // GL's default framebuffer has its origin at the bottom left.
    gpu::surfaces::wrap_backend_render_target(
        context,
        &target,
        SurfaceOrigin::BottomLeft,
        ColorType::RGBA8888,
        None,
        None,
    )
    .ok_or(bad)
}
