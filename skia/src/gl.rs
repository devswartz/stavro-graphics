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
use crate::painter::{Cull, SkiaPainter};
use crate::retained::{count_pass, repaint_areas};
use crate::{
    FontBook, OffscreenPool, OffscreenStats, PaintError, PixelRect, Pixels, PoolOffscreen,
};
use skia_safe::gpu::{
    self, backend_render_targets, direct_contexts, gl::FramebufferInfo, gl::Interface,
    DirectContext, PurgeResourceOptions, SurfaceOrigin,
};
use skia_safe::{AlphaType, BlendMode, ClipOp, Color, ColorType, IRect, ImageInfo, Paint};
use stavro_graphics::{Damage, Painter, Rgba, WorkMeter};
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
/// The GL context it was made in must be the current one whenever the surface
/// is used or dropped: the rules are at [GlSurface::with_loader].
pub struct GlSurface {
    // Field order: the surface must drop before the context that owns it.
    surface: skia_safe::Surface,
    /// The last frame [GlSurface::paint] kept, and its backdrop. Present
    /// only while it holds that frame at this size and scale.
    kept: Option<(skia_safe::Surface, Rgba)>,
    context: DirectContext,
    samples: usize,
    stencil_bits: usize,
    device_scale: f64,
    errors: Vec<PaintError>,
    pool: OffscreenPool,
    meter: Option<WorkMeter>,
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
    ///
    /// The renderer finds the GL functions itself on Windows and on the web. On
    /// Linux it cannot, and this returns [GlError::NoInterface] also with a
    /// current context: use [GlSurface::with_loader] there.
    ///
    /// # Safety
    ///
    /// The renderer calls GL, also after this call, and cannot check the
    /// context. The caller makes sure of all of this:
    ///
    /// - A GL context is current on this thread during the call. Without one,
    ///   this returns an error.
    /// - The context stays valid until the surface and every image made with
    ///   [GlSurface::offscreen] are dropped, or until [GlSurface::abandon].
    /// - Until then that same context is current on this thread whenever the
    ///   surface or something it lent (a painter, an offscreen renderer) is
    ///   used or dropped, and whenever one of those images is drawn, on any
    ///   surface or page, or dropped. Those are all safe calls, and none of
    ///   them checks it. A context that shares its objects will not do.
    ///   A `GlWindow` of this crate makes its own context current when it is
    ///   made, used or dropped.
    /// - The program's own GL calls in that context restore the state they
    ///   change and leave the renderer's objects alone.
    ///
    /// Wrong `stencil_bits` give wrong pixels or an error, not undefined
    /// behaviour.
    #[allow(unsafe_code)] // the declaration; the body has no unsafe operation
    pub unsafe fn new_current(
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
    /// call, and returns its address, or null if there is none.
    ///
    /// # Safety
    ///
    /// The renderer calls the addresses, also after this call, and cannot
    /// check them or the context. The caller makes sure of all of this:
    ///
    /// - A GL context is current on this thread during the call.
    /// - `load` returns null, or the address of the function of that name for
    ///   that context, with GL's own signature and calling convention. GLX and
    ///   WGL may return a pointer for any name: unless the context is an EGL
    ///   one, return null for names that start with `egl`.
    /// - The context and the addresses stay valid until the surface and every
    ///   image made with [GlSurface::offscreen] are dropped, or until
    ///   [GlSurface::abandon].
    /// - Until then that same context is current on this thread whenever the
    ///   surface or something it lent (a painter, an offscreen renderer) is
    ///   used or dropped, and whenever one of those images is drawn, on any
    ///   surface or page, or dropped. Those are all safe calls, and none of
    ///   them checks it. A context that shares its objects will not do:
    ///   framebuffers and vertex arrays are not shared, and the renderer
    ///   remembers their names.
    ///   A `GlWindow` of this crate makes its own context current when it is
    ///   made, used or dropped.
    /// - The program's own GL calls in that context restore the state they
    ///   change and leave the renderer's objects alone.
    ///
    /// Wrong `samples` or `stencil_bits` give wrong pixels or an error, not
    /// undefined behaviour.
    #[allow(unsafe_code)] // the declaration; the body has no unsafe operation
    pub unsafe fn with_loader(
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
            kept: None,
            context,
            samples,
            stencil_bits,
            device_scale: checked_scale(device_scale)?,
            errors: Vec::new(),
            pool: OffscreenPool::new(),
            meter: None,
            readbacks: 0,
            last_finish: Default::default(),
        })
    }

    /// Re-wrap the default framebuffer after the host resized the drawable,
    /// keeping the GL context and Skia's caches (glyph atlas, programs).
    pub fn resize(&mut self, width: u32, height: u32, device_scale: f64) -> Result<(), GlError> {
        let device_scale = checked_scale(device_scale)?;
        let resized = width != self.width() || height != self.height();
        if resized || device_scale != self.device_scale {
            self.kept = None;
        }
        self.device_scale = device_scale;
        if resized {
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
        self.kept = None;
        self.surface.canvas().clear(Color::from_argb(a, r, g, b));
    }

    /// Count the work of later passes in `meter`, or stop with `None` (the
    /// default). Every painter lent is a replay of the whole
    /// surface; [GlSurface::offscreen] is counted apart.
    pub fn set_meter(&mut self, meter: Option<WorkMeter>) {
        self.meter = meter;
    }

    /// Like [GlSurface::set_meter], for the images [GlSurface::offscreen]
    /// draws.
    pub fn set_offscreen_meter(&mut self, meter: Option<WorkMeter>) {
        self.pool.set_meter(meter);
    }

    /// Bring the framebuffer up to date, on `backdrop` and in logical units:
    /// `draw` draws the whole view, of which `damage` changed since the last
    /// frame. Returns the pixels repainted (up to two areas, perhaps none).
    ///
    /// A presented framebuffer may hold anything, so this relies on nothing
    /// in it. It keeps a copy of the frame in GPU memory instead: a partial
    /// repaint draws only what can touch the damage, copies the damaged
    /// pixels to the kept frame and puts that back whole. The pixels are
    /// those of a full frame.
    ///
    /// # When a partial frame helps
    ///
    /// **Pass [Damage::All] unless you have measured that a part is cheaper.**
    /// It draws the whole view and keeps no copy. A partial frame saves
    /// drawing but adds copies: the damaged pixels once and the whole frame
    /// once.
    ///
    /// - It can help when the view has costly content that is not retained,
    ///   and the damage is small beside it.
    /// - It does not help when the content is an image or
    ///   [Tiles](stavro_graphics::Tiles) already: a full frame then draws a
    ///   few textures. On the one graphics card this was measured on, a blinking
    ///   caret over such a page took 80 microseconds whole and 126 in part at
    ///   1024 x 768, and 204 and 386 at 3840 x 2160; a sliding page took 202
    ///   and 3074 there. Integrated graphics and browsers were not timed.
    /// - It takes `width * height * 4` bytes of graphics memory while partial
    ///   frames go on, 32 MiB at 3840 x 2160, and what the driver adds.
    ///
    /// Either way keep the content in an image or tiles: a caret then blinks
    /// over it without any of its drawing code running.
    ///
    /// # When the whole view is drawn
    ///
    /// For [Damage::All]. It is also drawn
    /// whole for the first partial damage after that, after
    /// [GlSurface::painter] or [GlSurface::clear], at a new size, scale or
    /// backdrop, and if the copy does not fit the resource cache's limit.
    ///
    /// `draw` may be called twice, if the GPU refuses a copy. After an error
    /// the framebuffer is not a whole frame and the next one is drawn whole.
    pub fn paint(
        &mut self,
        backdrop: Rgba,
        fonts: &FontBook,
        damage: Damage,
        mut draw: impl FnMut(&mut dyn Painter),
    ) -> Result<[PixelRect; 2], Vec<PaintError>> {
        let size = (self.width(), self.height());
        let scale = self.device_scale;
        let full = PixelRect::full(size.0, size.1);
        // Not kept while drawing, so an error or a panic leaves no frame.
        let kept = self.kept.take().filter(|k| k.1 == backdrop);
        let areas = repaint_areas(damage, kept.is_some(), scale, size);
        if let Some((mut frame, _)) = kept.filter(|_| areas[0] != full) {
            if areas.iter().any(|a| !a.is_empty()) {
                count_pass(self.meter.as_ref(), damage, areas, scale, size);
                for a in areas.into_iter().filter(|a| !a.is_empty()) {
                    fill(&mut self.surface, a, backdrop);
                }
                let canvas = self.surface.canvas();
                let painter = SkiaPainter::new(canvas, fonts, &mut self.errors, scale)
                    .with_meter(self.meter.clone());
                draw(&mut painter.with_cull(Cull::to(areas)));
                self.check()?;
            }
            if self.keep(&mut frame, areas) {
                self.put_back(&mut frame);
                self.kept = Some((frame, backdrop));
                return Ok(areas);
            }
        }
        let areas = [full, PixelRect::default()];
        count_pass(self.meter.as_ref(), damage, areas, scale, size);
        fill(&mut self.surface, full, backdrop);
        draw(
            &mut SkiaPainter::new(self.surface.canvas(), fonts, &mut self.errors, scale)
                .with_meter(self.meter.clone()),
        );
        self.check()?;
        if damage != Damage::All {
            if let Some(mut frame) = self.new_kept(size) {
                if self.keep(&mut frame, areas) {
                    self.kept = Some((frame, backdrop));
                }
            }
        }
        Ok(areas)
    }

    fn check(&mut self) -> Result<(), Vec<PaintError>> {
        match self.take_errors() {
            e if e.is_empty() => Ok(()),
            e => Err(e),
        }
    }

    /// A texture for a frame, if it fits the resource cache beside what is
    /// in use there.
    fn new_kept(&mut self, (w, h): (u32, u32)) -> Option<skia_safe::Surface> {
        let used = self.gpu_resource_bytes();
        let used = used.saturating_sub(self.context.resource_cache_purgeable_bytes());
        let bytes = w as usize * h as usize * 4;
        if used + bytes > self.context.resource_cache_limit() {
            return None;
        }
        let info = ImageInfo::new(
            (w as i32, h as i32),
            ColorType::RGBA8888,
            AlphaType::Premul,
            None,
        );
        gpu::surfaces::render_target(
            &mut self.context,
            gpu::Budgeted::Yes,
            &info,
            None,
            SurfaceOrigin::BottomLeft,
            None,
            false,
            false,
        )
    }

    /// Copy `areas` of the framebuffer into `frame`, in bands so that the
    /// textures in between stay small.
    fn keep(&mut self, frame: &mut skia_safe::Surface, areas: [PixelRect; 2]) -> bool {
        const BAND: u32 = 256;
        for a in areas.into_iter().filter(|a| !a.is_empty()) {
            for y in (a.y..a.y + a.h).step_by(BAND as usize) {
                let h = BAND.min(a.y + a.h - y);
                let (x, y, w, h) = (a.x as i32, y as i32, a.w as i32, h as i32);
                let band = IRect::from_xywh(x, y, w, h);
                let Some(image) = self.surface.image_snapshot_with_bounds(band) else {
                    return false;
                };
                frame.canvas().draw_image(image, (x, y), Some(&copy()));
            }
            self.count_copy(a);
        }
        true
    }

    /// Fill the framebuffer from `frame`.
    fn put_back(&mut self, frame: &mut skia_safe::Surface) {
        let image = frame.image_snapshot();
        self.surface
            .canvas()
            .draw_image(image, (0, 0), Some(&copy()));
        self.count_copy(PixelRect::full(self.width(), self.height()));
    }

    fn count_copy(&self, r: PixelRect) {
        if let Some(m) = &self.meter {
            m.record(|w| w.copied_pixels += r.area());
        }
    }

    /// Borrow a painter for one draw pass, in logical units.
    pub fn painter<'a>(&'a mut self, fonts: &'a FontBook) -> impl Painter + 'a {
        let scale = self.device_scale;
        self.kept = None;
        crate::raster::whole_pass(self.meter.as_ref(), self.width(), self.height());
        SkiaPainter::new(self.surface.canvas(), fonts, &mut self.errors, scale)
            .with_meter(self.meter.clone())
    }

    /// Errors collected since the last check. Call after each pass.
    pub fn take_errors(&mut self) -> Vec<PaintError> {
        std::mem::take(&mut self.errors)
    }

    /// Send the pass to GL without waiting for the GPU. The host presents
    /// afterwards (a browser composites the canvas when the frame callback
    /// returns). Returns false if Skia reported a failed flush or submit.
    pub fn flush(&mut self) -> bool {
        let ok = self.context.flush_and_submit().is_ok();
        if !ok {
            self.kept = None;
        }
        ok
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
            self.kept = None;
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
        self.kept = None;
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

/// Fill the pixels of `r` only.
fn fill(surface: &mut skia_safe::Surface, r: PixelRect, [cr, g, b, a]: Rgba) {
    let canvas = surface.canvas();
    let r = skia_safe::Rect::from_xywh(r.x as f32, r.y as f32, r.w as f32, r.h as f32);
    canvas.save();
    canvas.clip_rect(r, ClipOp::Intersect, false);
    canvas.clear(Color::from_argb(a, cr, g, b));
    canvas.restore();
}

/// Replace pixels one for one.
fn copy() -> Paint {
    let mut p = Paint::default();
    p.set_blend_mode(BlendMode::Src);
    p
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

/// [GlSurface::with_loader] cannot be called from safe code:
///
/// ```compile_fail
/// use stavro_graphics_skia::GlSurface;
/// let _ = GlSurface::with_loader(|_| std::ptr::null(), 64, 64, 0, 8, 1.);
/// ```
///
/// The control, which differs only in the `unsafe` block:
///
/// ```
/// use stavro_graphics_skia::GlSurface;
/// // SAFETY: the loader returns only null.
/// let _ = unsafe { GlSurface::with_loader(|_| std::ptr::null(), 64, 64, 0, 8, 1.) };
/// ```
#[cfg(doctest)]
struct WithLoaderIsUnsafe;

/// Nor can [GlSurface::new_current]:
///
/// ```compile_fail
/// use stavro_graphics_skia::GlSurface;
/// let _ = GlSurface::new_current(64, 64, 8, 1.);
/// ```
///
/// The control:
///
/// ```
/// use stavro_graphics_skia::GlSurface;
/// // SAFETY: no context is current, and none is made.
/// let _ = unsafe { GlSurface::new_current(64, 64, 8, 1.) };
/// ```
#[cfg(doctest)]
struct NewCurrentIsUnsafe;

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
        // SAFETY: the loader returns only null, so there is nothing to call
        // and no surface is made.
        #[allow(unsafe_code)]
        let made = unsafe { GlSurface::with_loader(load, 64, 64, 4, 8, 1.) };
        assert_eq!(made.err(), Some(GlError::NoInterface));
        assert!(asked > 0, "the loader was never asked");
    }
}
