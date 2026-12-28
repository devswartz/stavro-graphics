//! The desktop window's GPU Surface (feature `desktop-gl`, Windows and
//! Linux): winit windows, one OpenGL context from glutin that they share,
//! a window surface each, and a [GlSurface] (Skia Ganesh) over each
//! window's default framebuffer.
//!
//! [GlShare] owns nothing by itself: it finds or makes the shared context.
//! Every [GlWindow] holds the context, so it goes with the last window. A
//! second window therefore costs a window surface, not a context: Skia's
//! programs, glyph atlas and resource cache are already warm.
//!
//! [GlShare::preloading] has the GL driver loaded on another thread while
//! the host does its other start-up work (Windows).
//!
//! This module holds the crate's **only first-party unsafe code**, in four
//! functions. Two make glutin calls that create the GL context
//! ([create_context]) and a window surface ([create_window_surface]) from a
//! window's raw handle. glutin marks them `unsafe` because the handle must
//! stay valid for as long as the context or surface exists. `Shared` and
//! [GlWindow] guarantee that by owning the window and dropping it last (see
//! their field order). The third ([Shared::ask_driver]) asks the driver
//! whether it was reset, through a function pointer of the current context.
//! The fourth ([find_wgl_config], Windows only) opens the GL display and
//! asks for a pixel format, which glutin marks `unsafe` for the same reason.
//! Everything else here (config selection, making the context current,
//! Skia's GL interface from glutin's `get_proc_address`, presenting) is
//! safe API. The CPU path (`RasterSurface` and softbuffer in the demo) does
//! not depend on this module. Rationale and the list of unsafe sites:
//! `docs/DESKTOP-GPU.md`.

use crate::{GlError, GlSurface};
use glutin::config::{Config, ConfigTemplateBuilder, GlConfig};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, NotCurrentContext, PossiblyCurrentContext, Robustness,
};
#[cfg(windows)]
use glutin::display::{Display, DisplayApiPreference};
use glutin::display::{DisplayFeatures, GetGlDisplay, GlDisplay};
use glutin::prelude::{GlContext, NotCurrentGlContext, PossiblyCurrentGlContext};
use glutin::surface::{
    GlSurface as _, Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface,
};
#[cfg(not(windows))]
use glutin_winit::DisplayBuilder;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(windows)]
use raw_window_handle::{RawDisplayHandle, WindowsDisplayHandle};
use skia_safe::gpu::gl::Interface;
use skia_safe::gpu::{direct_contexts, DirectContext};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{c_void, CStr};
use std::num::NonZeroU32;
use std::rc::{Rc, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes};

/// Skia's GPU resource cache on the shared context, as on the web page: room
/// for the document's page images (64 MiB) with their mipmaps, the glyph
/// atlases and buffers. Skia's default of 256 MiB kept textures of pages
/// long gone. What a frame uses is never dropped, only what could be reused.
const GPU_CACHE_LIMIT: usize = 96 << 20;

/// The GL context, and Skia's context over it, that a host's windows share.
///
/// Clone it freely: clones name the same context. It is made by the first
/// window and destroyed with the last one (or at [GlShare::lose]), and the
/// next window after that makes a new one.
#[derive(Clone, Default)]
pub struct GlShare(Rc<Slot>);

#[derive(Default)]
struct Slot {
    /// Weak: the windows keep the context alive, not the host's handle.
    shared: RefCell<Weak<Shared>>,
    made: Cell<u64>,
    refuse: RefCell<Option<String>>,
    resets: Rc<Resets>,
    /// Of the last window made or attached ([GlShare::create_steps]).
    steps: Cell<Option<Steps>>,
    /// The thread of [GlShare::preloading], until the first context waits
    /// for it.
    loading: RefCell<Option<JoinHandle<Result<GlPreload, String>>>>,
    /// What that thread did, once waited for.
    preload: RefCell<Option<Result<GlPreload, String>>>,
}

/// What the thread of [GlShare::preloading] did (a diagnostic).
#[derive(Debug, Clone, PartialEq)]
pub struct GlPreload {
    /// When its work began.
    pub began: Instant,
    /// How long each step took, in the order they ran, without gaps. The
    /// names are for people, as in [GlShare::create_steps].
    pub steps: Vec<(&'static str, Duration)>,
}

/// The first window on Windows, with a driver to wait for, has the most.
const MAX_STEPS: usize = 12;

/// Where the time of one [GlShare::window] or [GlShare::attach] went: each
/// step runs from the end of the one before, so none overlap. Clock reads
/// into a fixed array, nothing else.
#[derive(Clone, Copy)]
struct Steps {
    last: Instant,
    done: [(&'static str, Duration); MAX_STEPS],
    len: usize,
}

impl Steps {
    fn start() -> Self {
        Self {
            last: Instant::now(),
            done: [("", Duration::ZERO); MAX_STEPS],
            len: 0,
        }
    }

    /// The step `name` ends now.
    fn done(&mut self, name: &'static str) {
        let now = Instant::now();
        if let Some(slot) = self.done.get_mut(self.len) {
            *slot = (name, now.saturating_duration_since(self.last));
            self.len += 1;
        }
        self.last = now;
    }
}

/// What a share's contexts, one after the other, record about the driver's
/// reset status.
#[derive(Default)]
struct Resets {
    /// Answers of the driver so far.
    asked: Cell<u64>,
    /// Statuses for the next frames to find ([GlShare::pretend_reset]).
    pretend: RefCell<VecDeque<u32>>,
}

/// `glGetGraphicsResetStatus` of one context, under the name its driver
/// has it.
struct ResetQuery {
    name: &'static CStr,
    /// Never null.
    function: *const c_void,
}

/// The shared context. It is made from a small window of its own that is
/// never shown (the anchor), not from the first document window: any
/// document window can then close first, and there is always a surface to
/// make current when one has.
///
/// **Field order is drop order** and load-bearing, as in [GlWindow]:
/// `skia` frees its GPU objects while the context exists (and is current,
/// see `Drop`), then the anchor's surface and the context go while the
/// anchor window they were created from still exists.
struct Shared {
    skia: RefCell<DirectContext>,
    anchor_surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    config: Config,
    _anchor: Window,
    /// The [GlWindow] whose surface is current (0: the anchor's).
    current: Cell<u64>,
    next_id: Cell<u64>,
    lost: Cell<bool>,
    /// Or why this context cannot be asked.
    reset_query: Result<ResetQuery, &'static str>,
    resets: Rc<Resets>,
}

/// A winit window drawn by Skia over OpenGL.
///
/// **Field order is drop order** (Rust drops fields top to bottom), and it
/// is load-bearing:
/// 1. `skia` releases this window's Skia surface while the context exists;
/// 2. `surface` is destroyed while the window whose raw handle it was
///    created from still exists (the safety condition of the unsafe call);
/// 3. `window` follows. The host may hold more `Rc` clones of it, which
///    only extends its life;
/// 4. `shared` goes last: with the final window it destroys the context.
///
/// Rust offers no way to test drop order, so the order is pinned by this
/// comment and by review; do not reorder the fields.
pub struct GlWindow {
    skia: GlSurface,
    surface: Surface<WindowSurface>,
    window: Rc<Window>,
    info: GlInfo,
    id: u64,
    shared: Rc<Shared>,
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

impl GlShare {
    /// A share with no context yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// A share with no context yet, whose GL driver is being loaded on
    /// another thread from now on. For a host that is about to do other
    /// start-up work (fonts, the event loop) before its first window. On
    /// Windows the driver is loaded by the first question about pixel
    /// formats, and with a real card that can take longer than everything
    /// else a window needs; here the two overlap.
    ///
    /// The first [GlShare::window] waits for the thread before it touches GL
    /// itself, so the driver is never called from two threads at once. A
    /// thread that fails, or panics, changes nothing: that window then does
    /// the work, or reports why it cannot, as with [GlShare::new].
    ///
    /// Only Windows has this. Elsewhere it is [GlShare::new].
    pub fn preloading() -> Self {
        #[cfg(windows)]
        return Self::loading(load_driver);
        #[cfg(not(windows))]
        Self::new()
    }

    /// Start `load` on a thread. Without a thread there is nothing to wait
    /// for, and the first window does all the work.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    fn loading(load: impl FnOnce(&mut Steps) -> Result<(), String> + Send + 'static) -> Self {
        let share = Self::new();
        let thread = std::thread::Builder::new().name("gl-driver".into());
        let work = move || {
            let mut steps = Steps::start();
            let began = steps.last;
            load(&mut steps)?;
            Ok(GlPreload {
                began,
                steps: steps.done[..steps.len].to_vec(),
            })
        };
        *share.0.loading.borrow_mut() = thread.spawn(work).ok();
        share
    }

    /// Wait for the thread of [GlShare::preloading], the first time. The
    /// wait is a step of its own, however short.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    fn wait_for_driver(&self, steps: &mut Steps) {
        let Some(thread) = self.0.loading.take() else {
            return;
        };
        let done = thread.join();
        let done = done.unwrap_or_else(|_| Err("the thread panicked".into()));
        *self.0.preload.borrow_mut() = Some(done);
        steps.done("wait_for_driver");
    }

    /// Diagnostic: what the thread of [GlShare::preloading] did, or why it
    /// failed. `None` until a window has waited for it, and always where no
    /// thread was started.
    pub fn preload(&self) -> Option<Result<GlPreload, String>> {
        self.0.preload.borrow().clone()
    }

    /// Create a window that draws with the shared context, making the
    /// context if this is the first. Any failure is returned as text: the
    /// host then falls back to the CPU path (in a fresh window: the window
    /// made here is dropped).
    ///
    /// `vsync`: swap on vertical sync (the interactive default), or swap at
    /// once (the smoke run, so its timings measure drawing, not the display).
    ///
    /// The context belongs to a hidden window of its own, whose events
    /// (with an id the host does not know) reach the host's event handler:
    /// ignore events of unknown windows.
    pub fn window(
        &self,
        event_loop: &ActiveEventLoop,
        attrs: WindowAttributes,
        vsync: bool,
    ) -> Result<GlWindow, String> {
        self.timed(|steps| {
            let shared = self.shared(event_loop, steps)?;
            let window = glutin_winit::finalize_window(event_loop, attrs, &shared.config)
                .map_err(|e| format!("GL window: {e}"))?;
            steps.done("window");
            GlWindow::on(shared, Rc::new(window), vsync, steps)
        })
    }

    /// Draw an existing window with the shared context: how a host gets a
    /// window back after its context was lost. The window must have been
    /// made by [GlShare::window], and its old [GlWindow] dropped.
    pub fn attach(
        &self,
        event_loop: &ActiveEventLoop,
        window: Rc<Window>,
        vsync: bool,
    ) -> Result<GlWindow, String> {
        self.timed(|steps| GlWindow::on(self.shared(event_loop, steps)?, window, vsync, steps))
    }

    /// Diagnostic: how long each step of the last completed
    /// [GlShare::window] or [GlShare::attach] took, in the order they ran.
    /// Steps do not overlap, and together they take no longer than the call
    /// (a little of it belongs to no step). The steps that make the shared
    /// context are there only if that call made one. Empty before the first
    /// call and after one that failed, never an earlier window's times.
    ///
    /// The names are for people reading a report, not a stable contract:
    /// they and the split may change in any version.
    pub fn create_steps(&self) -> Vec<(&'static str, Duration)> {
        let steps = self.0.steps.get();
        steps.map_or_else(Vec::new, |s| s.done[..s.len].to_vec())
    }

    /// Run `make`, keeping its steps only if it succeeds.
    fn timed<T>(&self, make: impl FnOnce(&mut Steps) -> Result<T, String>) -> Result<T, String> {
        self.0.steps.set(None);
        let mut steps = Steps::start();
        let made = make(&mut steps)?;
        self.0.steps.set(Some(steps));
        Ok(made)
    }

    /// Give the context up: Skia drops its GPU objects without touching GL,
    /// every window of this context reports [GlWindow::is_lost], and the
    /// next [GlShare::window] or [GlShare::attach] makes a new context. For
    /// a host that found its context lost, and for tests of that path.
    pub fn lose(&self) {
        if let Some(s) = self.0.shared.take().upgrade() {
            s.lose();
        }
    }

    /// For tests of a host's fallback: while `reason` is set, making a new
    /// context fails with it, as on a machine without usable GL. A context
    /// that is alive stays.
    pub fn refuse(&self, reason: Option<String>) {
        *self.0.refuse.borrow_mut() = reason;
    }

    /// For tests of a host's recovery: each of the next presents finds the
    /// next of these GL reset statuses, as if the driver had answered it
    /// (`0`, `GL_NO_ERROR`, is a present like any other). What follows is
    /// what follows the driver's own answer. It works where
    /// [GlWindow::reset_check] is unavailable too.
    pub fn pretend_reset(&self, statuses: &[u32]) {
        *self.0.resets.pretend.borrow_mut() = statuses.iter().copied().collect();
    }

    /// How often a driver has answered whether it was reset: once per
    /// present where [GlWindow::reset_check] is available, else 0.
    pub fn reset_queries(&self) -> u64 {
        self.0.resets.asked.get()
    }

    /// Contexts made so far: 1 however many windows were opened, plus one
    /// for each time the context was lost or the last window closed.
    pub fn contexts_made(&self) -> u64 {
        self.0.made.get()
    }

    /// Windows drawing with the shared context now.
    pub fn windows(&self) -> usize {
        self.0.shared.borrow().strong_count()
    }

    fn shared(
        &self,
        event_loop: &ActiveEventLoop,
        steps: &mut Steps,
    ) -> Result<Rc<Shared>, String> {
        let live = self.0.shared.borrow().upgrade();
        if let Some(s) = live.filter(|s| !s.is_lost()) {
            return Ok(s);
        }
        if let Some(reason) = self.0.refuse.borrow().clone() {
            return Err(reason);
        }
        let s = Rc::new(Shared::new(event_loop, self, steps)?);
        self.0.made.set(self.0.made.get() + 1);
        *self.0.shared.borrow_mut() = Rc::downgrade(&s);
        Ok(s)
    }
}

impl Shared {
    fn new(
        event_loop: &ActiveEventLoop,
        share: &GlShare,
        steps: &mut Steps,
    ) -> Result<Self, String> {
        let attrs = Window::default_attributes()
            .with_title("")
            .with_visible(false)
            .with_decorations(false)
            .with_inner_size(PhysicalSize::new(16, 16));
        let (anchor, config) = anchor_and_config(event_loop, attrs, share, steps)?;
        let (context, robust) = create_context(&config, raw_handle(&anchor)?)?;
        steps.done("gl_context");
        let size = anchor.inner_size();
        let anchor_surface =
            create_window_surface(&config, raw_handle(&anchor)?, size.width, size.height)?;
        let context = context
            .make_current(&anchor_surface)
            .map_err(|e| format!("make GL context current: {e}"))?;
        steps.done("gl_hidden_surface_and_make_current");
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
        steps.done("skia_gl_interface");
        let reset_query = if robust {
            let gles = matches!(context.context_api(), ContextApi::Gles(_));
            // The extension decides, not the pointer: see the stubs above.
            reset_function(gles, |e| interface.has_extension(e))
                .map(|name| ResetQuery {
                    name,
                    function: display.get_proc_address(name),
                })
                .filter(|q| !q.function.is_null())
                .ok_or("the driver has no robustness extension")
        } else {
            Err("no context with reset notification")
        };
        steps.done("reset_check_lookup");
        let mut skia = direct_contexts::make_gl(interface, None)
            .ok_or(GlError::NoContext)
            .map_err(|e| e.to_string())?;
        skia.set_resource_cache_limit(GPU_CACHE_LIMIT);
        steps.done("skia_context");
        Ok(Self {
            skia: RefCell::new(skia),
            anchor_surface,
            context,
            config,
            _anchor: anchor,
            current: Cell::new(0),
            next_id: Cell::new(1),
            lost: Cell::new(false),
            reset_query,
            resets: share.0.resets.clone(),
        })
    }

    /// Make `surface` (of window `id`; 0: the anchor) current. Skia's
    /// pending work for the surface current until now is sent first:
    /// framebuffer 0 means whichever surface is current when GL runs.
    fn make_current(&self, id: u64, surface: &Surface<WindowSurface>) -> Result<(), String> {
        if self.current.get() == id && self.context.is_current() {
            return Ok(());
        }
        if self.context.is_current() && !self.is_lost() {
            // A failed flush shows up as a lost device or a failed present.
            let _ = self.skia.borrow_mut().flush_and_submit();
        }
        if let Err(e) = self.context.make_current(surface) {
            self.lose();
            return Err(format!("make GL context current: {e}"));
        }
        self.current.set(id);
        Ok(())
    }

    /// Fails if the driver was reset, and with it this context lost. The
    /// driver may tell only once; `lose` keeps it.
    fn check_reset(&self) -> Result<(), String> {
        let answer = self.ask_driver();
        if answer.is_some() {
            self.resets.asked.set(self.resets.asked.get() + 1);
        }
        let pretend = self.resets.pretend.borrow_mut().pop_front();
        let found = [answer, pretend].into_iter().flatten().find_map(reset_loss);
        match found {
            None => Ok(()),
            Some(why) => {
                self.lose();
                Err(why)
            }
        }
    }

    /// The driver's reset status, or `None` if it cannot be asked. The
    /// module's third unsafe operation.
    #[allow(unsafe_code)]
    fn ask_driver(&self) -> Option<u32> {
        let query = self.reset_query.as_ref().ok()?;
        if !self.context.is_current() {
            return None;
        }
        // SAFETY: `function` is not null, and the driver gave it for `name`
        // while this very context was current, listing the extension that
        // defines `name` (`Shared::new`, `reset_function`). Every one of
        // those names is `GLenum f(void)` with GL's calling convention,
        // which is `extern "system"`. The pointer is good while its context
        // lives, which `self` owns, and that context is current on this
        // thread (checked above). The function only reads the status.
        unsafe {
            let status: extern "system" fn() -> u32 = std::mem::transmute(query.function);
            Some(status())
        }
    }

    fn lose(&self) {
        self.lost.set(true);
        self.skia.borrow_mut().abandon();
    }

    fn is_lost(&self) -> bool {
        self.lost.get() || self.skia.borrow_mut().is_device_lost()
    }
}

impl Drop for Shared {
    /// Make the context current so Skia can free its GPU objects; then the
    /// fields drop in their documented order.
    fn drop(&mut self) {
        let _ = self.context.make_current(&self.anchor_surface);
    }
}

impl GlWindow {
    /// Create one window with a context of its own: [GlShare::window] on a
    /// share nothing else uses. A host with several windows keeps one
    /// [GlShare] instead. The note there about events applies here too.
    pub fn new(
        event_loop: &ActiveEventLoop,
        attrs: WindowAttributes,
        vsync: bool,
    ) -> Result<Self, String> {
        GlShare::new().window(event_loop, attrs, vsync)
    }

    fn on(
        shared: Rc<Shared>,
        window: Rc<Window>,
        vsync: bool,
        steps: &mut Steps,
    ) -> Result<Self, String> {
        let config = &shared.config;
        let size = window.inner_size();
        let surface = create_window_surface(config, raw_handle(&window)?, size.width, size.height)?;
        let id = shared.next_id.get();
        shared.next_id.set(id + 1);
        shared.make_current(id, &surface)?;
        let interval = if vsync {
            SwapInterval::Wait(NonZeroU32::MIN)
        } else {
            SwapInterval::DontWait
        };
        // Not every platform lets the interval change; the default is fine.
        let vsync = surface.set_swap_interval(&shared.context, interval).is_ok() && vsync;
        steps.done("gl_window_surface_and_make_current");
        let (samples, stencil_bits) = (config.num_samples(), config.stencil_size());
        let context = shared.skia.borrow().clone();
        let skia = GlSurface::with_context(
            context,
            size.width.max(1),
            size.height.max(1),
            usize::from(samples),
            usize::from(stencil_bits),
            window.scale_factor(),
        );
        let skia = match skia {
            Ok(s) => s,
            Err(e) => {
                // `surface` is about to go: do not leave it current.
                let _ = shared.make_current(0, &shared.anchor_surface);
                return Err(e.to_string());
            }
        };
        steps.done("skia_window_surface");
        let display = config.display();
        let info = GlInfo {
            platform: platform_name(&display),
            api: match shared.context.context_api() {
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
            window,
            info,
            id,
            shared,
        })
    }

    /// The context is gone: making it current, flushing or swapping failed,
    /// Skia noticed a lost device, the driver reported a reset, or the host
    /// called [GlShare::lose].
    /// Nothing drawn here shows any more. Drop this `GlWindow` and every GPU
    /// image made with it, then [GlShare::attach] its window again.
    pub fn is_lost(&self) -> bool {
        self.shared.is_lost()
    }

    /// The winit window.
    pub fn window(&self) -> &Rc<Window> {
        &self.window
    }

    /// The GL implementation behind the window.
    pub fn info(&self) -> &GlInfo {
        &self.info
    }

    /// Whether [GlWindow::present] can ask the driver if it was reset: the
    /// GL function it asks, or why it cannot. Without it a reset shows only
    /// as a failed call.
    pub fn reset_check(&self) -> Result<&'static str, &'static str> {
        match &self.shared.reset_query {
            Ok(q) => Ok(q.name.to_str().unwrap_or("")),
            Err(why) => Err(why),
        }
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
            self.surface.resize(&self.shared.context, w, h);
        }
        self.skia
            .resize(w.get(), h.get(), scale)
            .map_err(|e| e.to_string())
    }

    /// Make the shared context current on this window. A host with several
    /// `GlWindow`s calls it before each window's pass and before dropping
    /// anything that holds GPU images. Work Skia still holds for the
    /// window that was current is sent there first.
    pub fn make_current(&self) -> Result<(), String> {
        self.shared.make_current(self.id, &self.surface)
    }

    /// Send the pass to GL and swap buffers. Nothing is read back. In
    /// between, the driver is asked whether it was reset
    /// ([GlWindow::reset_check]); if so the context is lost.
    pub fn present(&mut self) -> Result<(), String> {
        if self.is_lost() {
            return Err("the GL context was lost".into());
        }
        if !self.skia.flush() {
            self.shared.lose();
            return Err("Skia could not flush to GL".into());
        }
        self.shared.check_reset()?;
        self.surface
            .swap_buffers(&self.shared.context)
            .map_err(|e| {
                self.shared.lose();
                format!("swap buffers: {e}")
            })
    }
}

impl Drop for GlWindow {
    /// Finish what Skia holds for this window, then leave the anchor
    /// current: this window's surface is about to go. The fields then drop
    /// in their documented order.
    fn drop(&mut self) {
        let _ = self.make_current();
        let _ = self.shared.make_current(0, &self.shared.anchor_surface);
    }
}

/// What every config is asked for: alpha and stencil.
fn template() -> ConfigTemplateBuilder {
    ConfigTemplateBuilder::new()
        .with_alpha_size(8)
        .with_stencil_size(8)
}

/// The anchor window and the config all windows share.
#[cfg(not(windows))]
fn anchor_and_config(
    event_loop: &ActiveEventLoop,
    attrs: WindowAttributes,
    _: &GlShare,
    steps: &mut Steps,
) -> Result<(Window, Config), String> {
    let (window, config) = DisplayBuilder::new()
        .with_window_attributes(Some(attrs))
        .build(event_loop, template(), pick_config)
        .map_err(|e| format!("GL display: {e}"))?;
    let anchor = window.ok_or("GL display made no window")?;
    steps.done("gl_display_and_hidden_window");
    Ok((anchor, config))
}

/// The anchor window and the config all windows share: what glutin-winit's
/// `DisplayBuilder` does on Windows, in the same order, with each part timed
/// and the wait for [GlShare::preloading] in between.
#[cfg(windows)]
fn anchor_and_config(
    event_loop: &ActiveEventLoop,
    attrs: WindowAttributes,
    share: &GlShare,
    steps: &mut Steps,
) -> Result<(Window, Config), String> {
    let anchor = event_loop
        .create_window(attrs)
        .map_err(|e| format!("GL display: {e}"))?;
    steps.done("hidden_window");
    share.wait_for_driver(steps);
    let config = find_wgl_config(Some(&anchor), steps)?;
    Ok((anchor, config))
}

/// Have Windows load the GL driver, on whichever thread this is. Without a
/// window glutin only loads `opengl32.dll`, and then asks it for a pixel
/// format for the screen; to answer, `opengl32.dll` loads the graphics
/// card's driver. Both stay loaded: nothing here or in glutin frees them.
/// The format found is of no use to a window and is dropped.
#[cfg(windows)]
fn load_driver(steps: &mut Steps) -> Result<(), String> {
    find_wgl_config(None, steps).map(drop)
}

/// Open the WGL display and pick a config: for `anchor` with the driver's
/// extensions, or without a window for the plain pixel format question. The
/// module's fourth unsafe operation.
#[cfg(windows)]
#[allow(unsafe_code)]
fn find_wgl_config(anchor: Option<&Window>, steps: &mut Steps) -> Result<Config, String> {
    let raw = anchor.map(raw_handle).transpose()?;
    let screen = RawDisplayHandle::Windows(WindowsDisplayHandle::new());
    // As `DisplayBuilder` by default: WGL, or EGL where that fails.
    let preference = DisplayApiPreference::WglThenEgl(raw);
    let mut template = template();
    if let Some(raw) = raw {
        template = template.compatible_with_native_window(raw);
    }
    // SAFETY: Windows' display handle holds no pointer, so it is always
    // valid. `raw`, if any, is the handle of `anchor`, which is borrowed for
    // this whole call; glutin reads it in these two calls only. The config
    // returned keeps no window handle.
    unsafe {
        let display = Display::new(screen, preference).map_err(|e| format!("GL display: {e}"))?;
        steps.done("gl_display");
        let configs = display
            .find_configs(template.build())
            .map_err(|e| format!("GL display: {e}"))?;
        let config = pick_config(configs);
        steps.done("pixel_format");
        Ok(config)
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

fn raw_handle(window: &Window) -> Result<RawWindowHandle, String> {
    Ok(window
        .window_handle()
        .map_err(|e| format!("window handle: {e}"))?
        .as_raw())
}

/// Create the GL context (desktop OpenGL, else OpenGL ES) for the anchor
/// window `raw`. Each is asked for with reset notification first, where the
/// platform offers it, and without if that fails; the `bool` says which it
/// is. One of the module's three unsafe operations.
#[allow(unsafe_code)]
fn create_context(
    config: &Config,
    raw: RawWindowHandle,
) -> Result<(NotCurrentContext, bool), String> {
    let display = config.display();
    let offers = display
        .supported_features()
        .contains(DisplayFeatures::CONTEXT_ROBUSTNESS);
    // SAFETY: `raw` is the handle of a live window that the only caller
    // (`Shared::new`) moves into the returned `Shared`, whose field order
    // drops this context before that window (on an early return the locals
    // drop in reverse order: context first). `config` came from the same
    // display, so the context is compatible with it.
    let create = |attrs| unsafe { display.create_context(config, &attrs) };
    let mut failed = String::new();
    for api in [None, Some(ContextApi::Gles(None))] {
        for robust in [true, false] {
            if robust && !offers {
                continue;
            }
            let mut attrs = ContextAttributesBuilder::new();
            if let Some(api) = api {
                attrs = attrs.with_context_api(api);
            }
            if robust {
                attrs = attrs.with_robustness(Robustness::RobustLoseContextOnReset);
            }
            match create(attrs.build(Some(raw))) {
                Ok(context) => return Ok((context, robust)),
                Err(e) => failed = format!("GL context: {e}"),
            }
        }
    }
    Err(failed)
}

/// The name of `glGetGraphicsResetStatus` in a context with these
/// extensions, if one of them defines it.
fn reset_function(gles: bool, has: impl Fn(&str) -> bool) -> Option<&'static CStr> {
    let names = if gles {
        [
            ("GL_KHR_robustness", c"glGetGraphicsResetStatusKHR"),
            ("GL_EXT_robustness", c"glGetGraphicsResetStatusEXT"),
        ]
    } else {
        [
            ("GL_KHR_robustness", c"glGetGraphicsResetStatus"),
            ("GL_ARB_robustness", c"glGetGraphicsResetStatusARB"),
        ]
    };
    let found = names.into_iter().find(|(extension, _)| has(extension));
    found.map(|(_, name)| name)
}

/// What a reset status says about the context: `None` that it is alive,
/// else why it is lost.
fn reset_loss(status: u32) -> Option<String> {
    let cause = match status {
        0 => return None, // GL_NO_ERROR
        0x8253 => "this context caused it (GL_GUILTY_CONTEXT_RESET)".into(),
        0x8254 => "another context caused it (GL_INNOCENT_CONTEXT_RESET)".into(),
        0x8255 => "cause unknown (GL_UNKNOWN_CONTEXT_RESET)".into(),
        // GL_PURGED_CONTEXT_RESET_NV and anything newer: no context that is
        // well answers anything but GL_NO_ERROR.
        other => format!("status {other:#06x}"),
    };
    Some(format!("the GL driver was reset: {cause}"))
}

/// Create the window surface for `raw`. The module's second unsafe
/// operation.
#[allow(unsafe_code)]
fn create_window_surface(
    config: &Config,
    raw: RawWindowHandle,
    width: u32,
    height: u32,
) -> Result<Surface<WindowSurface>, String> {
    let attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(
        raw,
        NonZeroU32::new(width).unwrap_or(NonZeroU32::MIN),
        NonZeroU32::new(height).unwrap_or(NonZeroU32::MIN),
    );
    // SAFETY: `raw` is the handle of a live window. Both callers own that
    // window and keep it longer than the surface: `Shared::new` (the
    // anchor) and `GlWindow::on` move the two into a struct whose field
    // order drops the surface first, and on an early return the local
    // surface drops before the window, which was bound earlier.
    unsafe { config.display().create_window_surface(config, &attrs) }
        .map_err(|e| format!("GL window surface: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_steps_are_those_of_the_last_completed_call() {
        let share = GlShare::new();
        assert!(share.create_steps().is_empty(), "before any window");
        let pause = || std::thread::sleep(Duration::from_millis(2));
        let began = Instant::now();
        share
            .timed(|steps| {
                pause();
                steps.done("a");
                pause();
                steps.done("b");
                pause(); // in no step
                Ok(())
            })
            .unwrap();
        let call = began.elapsed();
        let steps = share.create_steps();
        let names: Vec<_> = steps.iter().map(|s| s.0).collect();
        assert_eq!(names, ["a", "b"]);
        assert!(steps.iter().all(|s| s.1 >= Duration::from_millis(2)));
        // Overlapping steps would come to more than the call left them.
        let sum: Duration = steps.iter().map(|s| s.1).sum();
        assert!(
            sum + Duration::from_millis(2) <= call,
            "{sum:?} of {call:?}"
        );

        let failed: Result<(), _> = share.timed(|steps| {
            steps.done("a");
            Err("no GL".into())
        });
        assert!(failed.is_err());
        assert!(share.create_steps().is_empty(), "after a failed call");

        // A later, shorter call leaves nothing of an earlier one.
        share
            .timed(|s| {
                s.done("a");
                s.done("b");
                Ok(())
            })
            .unwrap();
        share
            .timed(|s| {
                s.done("c");
                Ok(())
            })
            .unwrap();
        let names: Vec<_> = share.create_steps().iter().map(|s| s.0).collect();
        assert_eq!(names, ["c"]);
    }

    /// Waits as the first window does, after `other` main-thread work.
    fn first_wait(share: &GlShare, other: Duration) -> Vec<(&'static str, Duration)> {
        share
            .timed(|steps| {
                std::thread::sleep(other);
                steps.done("hidden_window");
                share.wait_for_driver(steps);
                steps.done("gl_display");
                Ok(())
            })
            .unwrap();
        share.create_steps()
    }

    fn names(steps: &[(&'static str, Duration)]) -> Vec<&'static str> {
        steps.iter().map(|s| s.0).collect()
    }

    #[test]
    fn the_first_window_waits_for_the_driver_and_says_so() {
        let (go, held) = std::sync::mpsc::channel::<()>();
        let share = GlShare::loading(move |steps| {
            held.recv().map_err(|e| e.to_string())?;
            steps.done("gl_display");
            std::thread::sleep(Duration::from_millis(30));
            steps.done("pixel_format");
            Ok(())
        });
        assert_eq!(share.preload(), None, "nobody has waited yet");
        go.send(()).unwrap();
        let steps = first_wait(&share, Duration::ZERO);
        assert_eq!(
            names(&steps),
            ["hidden_window", "wait_for_driver", "gl_display"]
        );
        // The load had ended before the step after the wait began.
        let load = share.preload().unwrap().unwrap();
        assert_eq!(names(&load.steps), ["gl_display", "pixel_format"]);
        assert!(load.steps[1].1 >= Duration::from_millis(30));

        // Once only: the next context waits for nothing, the figures stay.
        let steps = first_wait(&share, Duration::ZERO);
        assert_eq!(names(&steps), ["hidden_window", "gl_display"]);
        assert_eq!(share.preload(), Some(Ok(load)));
    }

    #[test]
    fn work_on_both_threads_overlaps() {
        let load = Duration::from_millis(400);
        let other = Duration::from_millis(300);
        let began = Instant::now();
        let share = GlShare::loading(move |steps| {
            std::thread::sleep(load);
            steps.done("pixel_format");
            Ok(())
        });
        let steps = first_wait(&share, other);
        let took = began.elapsed();
        assert!(took >= load, "it did wait: {took:?}");
        assert!(took < load + other, "one after the other: {took:?}");
        assert!(steps[1].1 < load, "{steps:?}");
    }

    #[test]
    fn a_driver_thread_that_fails_or_panics_changes_nothing() {
        let failed = GlShare::loading(|_| Err("no opengl32.dll".into()));
        let panicked = GlShare::loading(|_| panic!("on purpose, in a test"));
        for (share, why) in [(failed, "no opengl32.dll"), (panicked, "panicked")] {
            let steps = first_wait(&share, Duration::ZERO);
            assert_eq!(names(&steps).last(), Some(&"gl_display"), "it went on");
            let said = share.preload().unwrap().unwrap_err();
            assert!(said.contains(why), "{said}");
        }
    }

    #[test]
    fn a_share_without_a_driver_thread_waits_for_nothing() {
        let share = GlShare::new();
        let steps = first_wait(&share, Duration::ZERO);
        assert_eq!(names(&steps), ["hidden_window", "gl_display"]);
        assert_eq!(share.preload(), None);
    }

    /// With the machine's own `opengl32.dll`, whatever it is: a window
    /// is not needed, and the thread's work is timed.
    #[cfg(windows)]
    #[test]
    fn windows_loads_its_gl_driver_without_a_window() {
        let share = GlShare::preloading();
        first_wait(&share, Duration::ZERO);
        // Without any pixel format for the screen it says so, no more.
        match share.preload().unwrap() {
            Ok(load) => assert_eq!(names(&load.steps), ["gl_display", "pixel_format"]),
            Err(why) => assert!(why.starts_with("GL display: "), "{why}"),
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn elsewhere_no_driver_thread_is_started() {
        assert!(GlShare::preloading().0.loading.borrow().is_none());
    }

    #[test]
    fn every_reset_status_is_a_loss() {
        for (status, name) in [
            (0x8253, "GL_GUILTY_CONTEXT_RESET"),
            (0x8254, "GL_INNOCENT_CONTEXT_RESET"),
            (0x8255, "GL_UNKNOWN_CONTEXT_RESET"),
            (0x92BB, "0x92bb"), // GL_PURGED_CONTEXT_RESET_NV
            (1, "0x0001"),
        ] {
            let why = reset_loss(status).expect(name);
            assert!(why.contains(name), "{status:#x}: {why}");
        }
    }

    #[test]
    fn no_error_is_not_a_loss() {
        assert_eq!(reset_loss(0), None);
    }

    #[test]
    fn the_reset_function_follows_the_extension() {
        fn named(gles: bool, listed: &[&str]) -> Option<&'static str> {
            reset_function(gles, |e| listed.contains(&e)).map(|n| n.to_str().unwrap())
        }
        let (khr, arb, ext) = (
            "GL_KHR_robustness",
            "GL_ARB_robustness",
            "GL_EXT_robustness",
        );
        let core = Some("glGetGraphicsResetStatus");
        assert_eq!(named(false, &[khr]), core);
        assert_eq!(named(false, &[arb, khr]), core);
        assert_eq!(named(false, &[arb]), Some("glGetGraphicsResetStatusARB"));
        assert_eq!(named(true, &[khr]), Some("glGetGraphicsResetStatusKHR"));
        assert_eq!(named(true, &[ext]), Some("glGetGraphicsResetStatusEXT"));
        // The other API's extension, or none, gives no function to call.
        assert_eq!(named(false, &[ext]), None);
        assert_eq!(named(true, &[arb]), None);
        assert_eq!(named(false, &[]), None);
    }
}
