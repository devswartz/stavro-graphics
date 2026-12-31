//! GPU Surface over the current OpenGL / WebGL 2 context (feature `gl` on the
//! web; always built on Windows and Linux, where the desktop window uses it
//! through `GlWindow`).
//!
//! Skia's Ganesh GL backend draws straight into the context's default
//! framebuffer (framebuffer 0). The host creates the context, makes it
//! current, sizes the drawable to the backing store and presents it; this
//! Surface only lends a [Painter] and flushes Skia's work to GL. Nothing
//! here reads pixels back except [GlSurface::pixels], which exists for tests
//! and parity checks and must not be called on the interactive path.

use crate::offscreen::SkiaImage;
use crate::painter::SkiaPainter;
use crate::{FontBook, OffscreenPool, OffscreenStats, PaintError, Pixels, PoolOffscreen};
use skia_safe::gpu::{
    self, backend_render_targets, direct_contexts, gl::FramebufferInfo, gl::Interface,
    DirectContext, PurgeResourceOptions, SurfaceOrigin,
};
use skia_safe::{AlphaType, Color, ColorType, ImageInfo};
use stavro_graphics::{Painter, Rgba};
use std::ffi::{c_void, CStr};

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
            Self::NoInterface => write!(f, "no current GL context, or no GL support"),
            Self::NoContext => write!(f, "the renderer does not accept this GL context"),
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
    samples: usize,
    stencil_bits: usize,
    device_scale: f64,
    errors: Vec<PaintError>,
    pool: OffscreenPool,
    /// GPU-to-CPU copies made through this surface ([GlSurface::pixels],
    /// [GlSurface::image_pixels]). Must stay 0 on the interactive path.
    readbacks: u64,
    /// Wall time of the last [GlSurface::finish]: Skia's flush, submit and
    /// sync, then the one-pixel wait (diagnostic, M10 frame phases).
    last_finish: [std::time::Duration; 2],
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
        Self::with_interface(interface, width, height, 0, stencil_bits, device_scale)
    }

    /// Like [GlSurface::new_current], with the GL functions the host finds
    /// for the current context, usually through its `get_proc_address`, and
    /// the default framebuffer's sample count (0 or 1: none).
    ///
    /// `load` is called with the name of each GL function, only during this
    /// call, and returns its address, or null if there is none. The addresses
    /// are called as those functions, so each must be the named function of
    /// the current context. GLX and WGL may return a pointer for any name:
    /// unless the context is an EGL one, return null for names that start
    /// with `egl`.
    pub fn with_loader(
        load: impl FnMut(&CStr) -> *const c_void,
        width: u32,
        height: u32,
        samples: usize,
        stencil_bits: usize,
        device_scale: f64,
    ) -> Result<Self, GlError> {
        let interface = Interface::new_load_with_cstr(load).ok_or(GlError::NoInterface)?;
        Self::with_interface(
            interface,
            width,
            height,
            samples,
            stencil_bits,
            device_scale,
        )
    }

    fn with_interface(
        interface: Interface,
        width: u32,
        height: u32,
        samples: usize,
        stencil_bits: usize,
        device_scale: f64,
    ) -> Result<Self, GlError> {
        let context = direct_contexts::make_gl(interface, None).ok_or(GlError::NoContext)?;
        Self::with_context(context, width, height, samples, stencil_bits, device_scale)
    }

    /// Like [GlSurface::with_interface], on a Skia context the host already
    /// has: windows that share one GL context pass clones of one
    /// [DirectContext], and so share its programs, glyph atlas and resource
    /// cache. The host makes the right window current before each pass, and
    /// flushes one window's pass before making another current.
    pub(crate) fn with_context(
        mut context: DirectContext,
        width: u32,
        height: u32,
        samples: usize,
        stencil_bits: usize,
        device_scale: f64,
    ) -> Result<Self, GlError> {
        let surface = wrap(&mut context, width, height, samples, stencil_bits)?;
        Ok(Self {
            surface,
            context,
            samples,
            stencil_bits,
            device_scale: checked_scale(device_scale)?,
            errors: Vec::new(),
            pool: OffscreenPool::new(),
            readbacks: 0,
            last_finish: Default::default(),
        })
    }

    /// Re-wrap the default framebuffer after the host resized the drawable,
    /// keeping the GL context and Skia's caches (glyph atlas, programs).
    pub fn resize(&mut self, width: u32, height: u32, device_scale: f64) -> Result<(), GlError> {
        self.device_scale = checked_scale(device_scale)?;
        if width != self.width() || height != self.height() {
            self.surface = wrap(
                &mut self.context,
                width,
                height,
                self.samples,
                self.stencil_bits,
            )?;
        }
        Ok(())
    }

    /// Width in device pixels.
    pub fn width(&self) -> u32 {
        self.surface.width() as u32
    }

    /// Height in device pixels.
    pub fn height(&self) -> u32 {
        self.surface.height() as u32
    }

    /// Device pixels per logical unit.
    pub fn device_scale(&self) -> f64 {
        self.device_scale
    }

    /// Fill every pixel, ignoring transforms and clips.
    pub fn clear(&mut self, [r, g, b, a]: Rgba) {
        self.surface.canvas().clear(Color::from_argb(a, r, g, b));
    }

    /// Borrow a painter for one draw pass, in logical units.
    pub fn painter<'a>(&'a mut self, fonts: &'a FontBook) -> impl Painter + 'a {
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

    /// Flush, submit and wait until the GPU has finished the pass (M10
    /// frame timing counts GPU work instead of deferring it). Returns false
    /// if Skia reported a failed flush or submit, or the wait failed.
    ///
    /// Skia's CPU sync is `glFinish`, which does not block in WebGL
    /// (Chromium runs it as a flush), so queued GPU work was billed to the
    /// next call that happened to wait (a shader status query, a capture).
    /// Reading one pixel waits for every earlier command on any GL. It is
    /// a GPU-to-CPU copy of 4 bytes, for measuring only, and is not
    /// counted in [GlSurface::readbacks] (which counts content reads).
    pub fn finish(&mut self) -> bool {
        let t0 = std::time::Instant::now();
        if self.context.flush_submit_and_sync_cpu().is_err() {
            return false;
        }
        let t1 = std::time::Instant::now();
        let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
        let mut px = [0u8; 4];
        let ok = self.surface.read_pixels(&info, &mut px, 4, (0, 0));
        self.last_finish = [t1 - t0, t1.elapsed()];
        ok
    }

    /// How long the last [GlSurface::finish] spent in Skia's flush, submit
    /// and sync, and in the one-pixel wait (diagnostic).
    pub fn last_finish(&self) -> [std::time::Duration; 2] {
        self.last_finish
    }

    /// The context was lost: drop GPU resources without touching GL.
    pub fn abandon(&mut self) {
        self.context.abandon();
    }

    /// Cap the bytes Skia keeps in its GPU resource cache (default about
    /// 256 MB). Purgeable resources past the cap are freed at the next flush;
    /// resources in use are never dropped.
    pub fn set_resource_cache_limit(&mut self, bytes: usize) {
        self.context.set_resource_cache_limit(bytes);
    }

    /// Free the scratch buffers and textures Skia keeps for reuse and no
    /// draw is using. Their sizes follow what was drawn, so after the content
    /// changes the old ones may never fit again, and would hold GPU memory
    /// until the byte limit evicted them. Uploaded images, glyphs and
    /// programs stay. Not for every frame: the next pass makes its own again.
    pub fn release_scratch(&mut self) {
        self.context
            .purge_unlocked_resources(PurgeResourceOptions::ScratchResourcesOnly);
    }

    /// Bytes Skia holds in GPU resources (textures, buffers) right now.
    pub fn gpu_resource_bytes(&self) -> usize {
        self.context.resource_cache_usage().resource_bytes
    }

    /// Lend an offscreen renderer whose surfaces are GPU render targets of
    /// this context: the content stays in GPU memory and draws back through
    /// [GlSurface::painter] as a texture. Images it makes must be dropped
    /// before this surface (the host's chart goes first).
    pub fn offscreen<'a>(&'a mut self, fonts: &'a FontBook) -> PoolOffscreen<'a> {
        PoolOffscreen::gl(&mut self.pool, fonts, &mut self.context)
    }

    /// Counters of the surface's offscreen renders.
    pub fn offscreen_stats(&self) -> OffscreenStats {
        self.pool.stats()
    }

    /// GPU-to-CPU copies made so far (tests and parity captures only).
    pub fn readbacks(&self) -> u64 {
        self.readbacks
    }

    /// Skia's count of GPU resources (textures, render targets, buffers).
    pub fn gpu_resource_count(&self) -> usize {
        self.context.resource_cache_usage().resource_count
    }

    /// **Test only:** read a GPU image back (counted in
    /// [GlSurface::readbacks]); a CPU image is read without counting.
    pub fn image_pixels(&mut self, image: &stavro_graphics::Image) -> Option<Pixels> {
        let sk = image.backend::<SkiaImage>()?.image();
        if !sk.is_texture_backed() {
            return crate::image_pixels(image);
        }
        self.readbacks += 1;
        let (w, h) = (sk.width(), sk.height());
        let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None);
        let mut data = vec![0u8; (w * h * 4) as usize];
        sk.read_pixels_with_context(
            &mut self.context,
            &info,
            &mut data,
            (w * 4) as usize,
            (0, 0),
            skia_safe::image::CachingHint::Disallow,
        )
        .then_some(Pixels {
            width: w as u32,
            height: h as u32,
            data,
        })
    }

    /// **Test and parity only:** read the framebuffer back as unpremultiplied
    /// RGBA, top row first. This stalls on the GPU. Call it after drawing
    /// and before the host presents (WebGL clears the drawing buffer once
    /// the frame is composited unless `preserveDrawingBuffer` is set).
    pub fn pixels(&mut self) -> Option<Pixels> {
        self.readbacks += 1;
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
    samples: usize,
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
    let target = backend_render_targets::make_gl(size, samples, stencil_bits, info);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loader_without_functions_is_no_interface() {
        let mut asked = 0;
        let load = |_: &CStr| {
            asked += 1;
            std::ptr::null()
        };
        let made = GlSurface::with_loader(load, 64, 64, 4, 8, 1.);
        assert_eq!(made.err(), Some(GlError::NoInterface));
        assert!(asked > 0, "the loader was never asked");
    }
}
