//! The desktop window's GPU Surface (feature `desktop-gl`, Windows and
//! Linux): a winit window, an OpenGL context and window surface from
//! glutin, and a [GlSurface] (Skia Ganesh) over the window's default
//! framebuffer.
//!
//! This module holds the crate's **only first-party unsafe code**: the two
//! glutin calls that create the GL context and the window surface from the
//! window's raw handle ([create_context_and_surface]). glutin marks them
//! `unsafe` because the handle must stay valid for as long as the context
//! and surface exist. [GlWindow] guarantees that by owning the window and
//! dropping it last (see the struct's field order). Everything else here
//! (config selection, making the context current, Skia's GL interface from
//! glutin's `get_proc_address`, presenting) is safe API. The CPU path
//! (`RasterSurface` and softbuffer in the demo) does not depend on this
//! module. Rationale and the list of unsafe sites: `docs/DESKTOP-GPU.md`.

use crate::{GlError, GlSurface};
use glutin::config::{Config, ConfigTemplateBuilder, GlConfig};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, NotCurrentContext, PossiblyCurrentContext,
};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::prelude::{GlContext, NotCurrentGlContext, PossiblyCurrentGlContext};
use glutin::surface::{
    GlSurface as _, Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface,
};
use glutin_winit::DisplayBuilder;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use skia_safe::gpu::gl::Interface;
use std::num::NonZeroU32;
use std::rc::Rc;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes};

/// A winit window drawn by Skia over OpenGL.
///
/// **Field order is drop order** (Rust drops fields top to bottom), and it
/// is load-bearing:
/// 1. `skia` releases Skia's GPU objects while the context still exists
///    and is current;
/// 2. `surface` and 3. `context` are destroyed while the window whose raw
///    handle they were created from still exists (the safety condition of
///    the two unsafe calls);
/// 4. `window` goes last. The host may hold more `Rc` clones of it, which
///    only extends its life.
///
/// Rust offers no way to test drop order, so the order is pinned by this
/// comment and by review; do not reorder the fields.
pub struct GlWindow {
    skia: GlSurface,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    window: Rc<Window>,
    info: GlInfo,
}

/// What the host reports about the context it got.
#[derive(Debug, Clone, PartialEq)]
pub struct GlInfo {
    /// The platform API that made the context: `"EGL"`, `"GLX"` or `"WGL"`.
    pub platform: &'static str,
    /// `"OpenGL"` or `"OpenGL ES"`.
    pub api: &'static str,
    /// The platform's version string (for EGL it includes the vendor).
    pub version: String,
    /// Multisampling of the default framebuffer (0: none).
    pub samples: u8,
    /// Stencil bits per pixel.
    pub stencil_bits: u8,
    /// The swap waits for vertical sync.
    pub vsync: bool,
}

impl GlWindow {
    /// Create the window with an OpenGL context and wrap its default
    /// framebuffer in a [GlSurface] at the window's scale factor. Any
    /// failure is returned as text: the host then falls back to the CPU
    /// path (in a fresh window: the window made here is dropped).
    ///
    /// `vsync`: swap on vertical sync (the interactive default), or swap at
    /// once (the smoke run, so its timings measure drawing, not the display).
    pub fn new(
        event_loop: &ActiveEventLoop,
        attrs: WindowAttributes,
        vsync: bool,
    ) -> Result<Self, String> {
        let template = ConfigTemplateBuilder::new()
            .with_alpha_size(8)
            .with_stencil_size(8);
        let (window, config) = DisplayBuilder::new()
            .with_window_attributes(Some(attrs))
            .build(event_loop, template, pick_config)
            .map_err(|e| format!("GL display: {e}"))?;
        let window = Rc::new(window.ok_or("GL display made no window")?);
        let raw = window
            .window_handle()
            .map_err(|e| format!("window handle: {e}"))?
            .as_raw();
        let size = window.inner_size();
        let (context, surface) = create_context_and_surface(&config, raw, size.width, size.height)?;
        let context = context
            .make_current(&surface)
            .map_err(|e| format!("make GL context current: {e}"))?;
        let interval = if vsync {
            SwapInterval::Wait(NonZeroU32::MIN)
        } else {
            SwapInterval::DontWait
        };
        // Not every platform lets the interval change; the default is fine.
        let vsync = surface.set_swap_interval(&context, interval).is_ok() && vsync;
        let display = config.display();
        // GLX and WGL hand out a pointer for any name, so Skia would call a
        // bogus `eglGetCurrentDisplay` and crash listing EGL extensions;
        // only an EGL display may answer that one (as skia-safe's example).
        let egl = matches!(display, glutin::display::Display::Egl(_));
        let interface = Interface::new_load_with_cstr(|name| {
            if !egl && name.to_bytes().starts_with(b"egl") {
                return std::ptr::null();
            }
            display.get_proc_address(name)
        })
        .ok_or(GlError::NoInterface)
        .map_err(|e| e.to_string())?;
        let stencil_bits = config.stencil_size();
        let samples = config.num_samples();
        let skia = GlSurface::with_interface(
            interface,
            size.width.max(1),
            size.height.max(1),
            usize::from(samples),
            usize::from(stencil_bits),
            window.scale_factor(),
        )
        .map_err(|e| e.to_string())?;
        let info = GlInfo {
            platform: platform_name(&display),
            api: match context.context_api() {
                ContextApi::Gles(_) => "OpenGL ES",
                ContextApi::OpenGl(_) => "OpenGL",
            },
            version: display.version_string(),
            samples,
            stencil_bits,
            vsync,
        };
        Ok(Self {
            skia,
            surface,
            context,
            window,
            info,
        })
    }

    /// The winit window.
    pub fn window(&self) -> &Rc<Window> {
        &self.window
    }

    /// The GL implementation behind the window.
    pub fn info(&self) -> &GlInfo {
        &self.info
    }

    /// The Skia Surface: lend a painter or an offscreen renderer for a pass.
    pub fn surface(&mut self) -> &mut GlSurface {
        &mut self.skia
    }

    /// The surface, to read its size and counters.
    pub fn surface_ref(&self) -> &GlSurface {
        &self.skia
    }

    /// Follow the window's size (device pixels) and scale factor. Keeps the
    /// context, Skia's glyph atlas and programs, and the offscreen pool.
    pub fn resize(&mut self, width: u32, height: u32, scale: f64) -> Result<(), String> {
        let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Ok(());
        };
        if w.get() != self.skia.width() || h.get() != self.skia.height() {
            self.surface.resize(&self.context, w, h);
        }
        self.skia
            .resize(w.get(), h.get(), scale)
            .map_err(|e| e.to_string())
    }

    /// Make this window's context current on this thread. A host with
    /// several `GlWindow`s (the M11 shell opens one per document window)
    /// calls it before each window's pass and before dropping anything that
    /// holds this window's GPU images.
    pub fn make_current(&self) -> Result<(), String> {
        self.context
            .make_current(&self.surface)
            .map_err(|e| format!("make GL context current: {e}"))
    }

    /// Send the pass to GL and swap buffers. Nothing is read back.
    pub fn present(&mut self) -> Result<(), String> {
        if !self.skia.flush() {
            return Err("Skia could not flush to GL".into());
        }
        self.surface
            .swap_buffers(&self.context)
            .map_err(|e| format!("swap buffers: {e}"))
    }
}

impl Drop for GlWindow {
    /// Make the context current so Skia frees its GPU objects in this
    /// window's context even when another window's was current; then the
    /// fields drop in their documented order.
    fn drop(&mut self) {
        let _ = self.make_current();
    }
}

/// Prefer a single-sampled config with a stencil buffer (Skia needs stencil
/// for some path fills; MSAA would only change edge pixels against the CPU
/// raster). Otherwise take the one with the fewest samples.
fn pick_config(configs: Box<dyn Iterator<Item = Config> + '_>) -> Config {
    configs
        .min_by_key(|c| (c.stencil_size() < 8, c.num_samples()))
        .expect("glutin offers at least one config")
}

fn platform_name(display: &glutin::display::Display) -> &'static str {
    #[allow(unreachable_patterns)]
    match display {
        glutin::display::Display::Egl(_) => "EGL",
        #[cfg(target_os = "linux")]
        glutin::display::Display::Glx(_) => "GLX",
        #[cfg(windows)]
        glutin::display::Display::Wgl(_) => "WGL",
        _ => "GL",
    }
}

/// The module's only unsafe code: create the GL context (desktop OpenGL,
/// else OpenGL ES) and the window surface for `raw`.
#[allow(unsafe_code)]
fn create_context_and_surface(
    config: &Config,
    raw: RawWindowHandle,
    width: u32,
    height: u32,
) -> Result<(NotCurrentContext, Surface<WindowSurface>), String> {
    let display = config.display();
    let desktop = ContextAttributesBuilder::new().build(Some(raw));
    let gles = ContextAttributesBuilder::new()
        .with_context_api(ContextApi::Gles(None))
        .build(Some(raw));
    let surface_attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(
        raw,
        NonZeroU32::new(width).unwrap_or(NonZeroU32::MIN),
        NonZeroU32::new(height).unwrap_or(NonZeroU32::MIN),
    );
    // SAFETY: `raw` is the handle of a live window that the caller
    // (`GlWindow::new`) moves into the returned `GlWindow`, whose field order
    // drops this context before that window. `config` came from the same
    // display, so the context is compatible with it.
    let context = unsafe { display.create_context(config, &desktop) }
        .or_else(|_| unsafe { display.create_context(config, &gles) })
        .map_err(|e| format!("GL context: {e}"))?;
    // SAFETY: as above: the surface is created for the same live window and
    // is dropped (as a `GlWindow` field) before that window.
    let surface = unsafe { display.create_window_surface(config, &surface_attrs) }
        .map_err(|e| format!("GL window surface: {e}"))?;
    Ok((context, surface))
}
