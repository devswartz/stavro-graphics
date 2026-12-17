//! `--perf-check` in the demo's real window: the M10 suite ([crate::perf_check])
//! on a winit window presenting through softbuffer: the CPU path, which is
//! the interactive window's `--renderer=cpu` and fallback path (the GPU path
//! is not measured here; see docs/DESKTOP-GPU.md). The window is created at the workload's view
//! size and every frame the suite asks for is rasterised at the window's
//! scale factor into a surface kept between frames and copied to the window.
//!
//! - **Resize**: the window is asked for the new size (`request_inner_size`)
//!   and the surface is recreated at it; the suite does not wait for the
//!   window manager to confirm, so the timed frame is the host's own work.
//! - **Loss**: the CPU path has no device to lose. The host drops its
//!   softbuffer context and surface (not on macOS, see
//!   [RECREATE_WINDOW_SURFACE]), its raster surface and the offscreen
//!   pool, and recreates them, which is what a lost window surface costs.
//!   The readback buffer is plain host memory and is kept: freeing and
//!   reallocating it per loss raised glibc's dynamic mmap threshold, after
//!   which frame-sized allocations stayed in the heap (+25 MB RSS at run 3
//!   on Linux).

use crate::chart::FixtureChart;
use crate::perf_check::{self, Loss, Memory, PerfHost, Target, BACKDROP, VIEW};
use crate::window::TITLE;
use serde_json::Value;
use stavro_graphics::View;
use stavro_graphics_skia::{
    fonts::bundled, FontBook, OffscreenPool, OffscreenStats, Pixels, RasterSurface,
};
use std::num::NonZeroU32;
use std::rc::Rc;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

type SoftSurface = softbuffer::Surface<Rc<Window>, Rc<Window>>;

struct WindowHost {
    book: FontBook,
    window: Rc<Window>,
    surface: SoftSurface,
    raster: Option<RasterSurface>,
    pool: OffscreenPool,
    size: (f64, f64),
    scale: f64,
    /// Window surfaces created (resizes and losses recreate them).
    surfaces: u64,
    /// The frame's pixels, read back into one buffer kept between frames.
    pixels: Vec<u8>,
}

fn soft_surface(window: &Rc<Window>) -> Result<SoftSurface, String> {
    softbuffer::Context::new(window.clone())
        .and_then(|ctx| softbuffer::Surface::new(&ctx, window.clone()))
        .map_err(|e| format!("softbuffer: {e}"))
}

impl WindowHost {
    fn px(&self) -> (u32, u32) {
        (
            ((self.size.0 * self.scale).round() as u32).max(1),
            ((self.size.1 * self.scale).round() as u32).max(1),
        )
    }

    fn draw(&mut self, chart: &mut FixtureChart) -> Result<(), String> {
        chart
            .refresh_caches(&mut self.pool.raster(&self.book), self.scale)
            .map_err(|e| format!("offscreen: {e}"))?;
        let (w, h) = self.px();
        if !matches!(&self.raster, Some(r) if r.width() == w && r.height() == h) {
            self.raster = None;
            self.raster = Some(
                RasterSurface::new(w, h, self.scale)
                    .ok_or_else(|| format!("cannot allocate a {w} x {h} surface"))?,
            );
            self.surfaces += 1;
        }
        let raster = self.raster.as_mut().ok_or("no surface")?;
        raster.clear(BACKDROP);
        chart.render(&mut raster.painter(&self.book));
        let errors = raster.take_errors();
        if !errors.is_empty() {
            return Err(format!("paint errors: {errors:?}"));
        }
        raster.read_rgba_into(&mut self.pixels);
        let pixels = &self.pixels;
        if perf_check::skip_present() {
            std::hint::black_box(pixels);
            return Ok(());
        }
        let (Some(nw), Some(nh)) = (NonZeroU32::new(w), NonZeroU32::new(h)) else {
            return Err("empty window".into());
        };
        let surface = &mut self.surface;
        drain_autoreleased(|| {
            surface
                .resize(nw, nh)
                .map_err(|e| format!("resize surface: {e}"))?;
            let mut buffer = surface.buffer_mut().map_err(|e| format!("buffer: {e}"))?;
            for (dst, px) in buffer.iter_mut().zip(pixels.as_chunks::<4>().0) {
                *dst = (u32::from(px[0]) << 16) | (u32::from(px[1]) << 8) | u32::from(px[2]);
            }
            buffer.present().map_err(|e| format!("present: {e}"))?;
            commit_to_compositor();
            Ok(())
        })
    }
}

impl PerfHost for WindowHost {
    fn target(&self) -> Option<Target> {
        Target::native_demo().filter(|_| perf_check::present_override().is_none())
    }
    fn description(&self) -> String {
        format!(
            "stavro-graphics-demo window (winit + softbuffer, Skia CPU raster, {}){}",
            std::env::consts::OS,
            if perf_check::skip_present() {
                ", present skipped (diagnostic, unbudgeted)"
            } else {
                ""
            }
        )
    }
    fn device_scale(&self) -> f64 {
        self.scale
    }
    fn resize(&mut self, w: f64, h: f64) -> Result<(), String> {
        if (w, h) != self.size {
            let _ = self.window.request_inner_size(LogicalSize::new(w, h));
        }
        self.size = (w, h);
        Ok(())
    }
    fn present(&mut self, chart: &mut FixtureChart) -> Result<(), String> {
        self.draw(chart)
    }
    fn capture(&mut self, chart: &mut FixtureChart) -> Result<Pixels, String> {
        self.draw(chart)?;
        Ok(self.raster.as_mut().ok_or("no surface")?.pixels())
    }
    fn lose(&mut self) -> Result<Loss, String> {
        self.raster = None;
        self.pool = OffscreenPool::new();
        if RECREATE_WINDOW_SURFACE {
            self.surface = soft_surface(&self.window)?;
        }
        Ok(Loss::Recovered)
    }
    fn memory(&mut self) -> Memory {
        Memory {
            process_mb: memory_stats::memory_stats().map(|m| m.physical_mem as f64 / 1_048_576.),
            gpu_bytes: None,
            gpu_count: None,
        }
    }
    fn offscreen_stats(&self) -> OffscreenStats {
        self.pool.stats()
    }
}

/// Whether a loss recreates the softbuffer surface. Not on macOS: there
/// softbuffer's surface adds a sublayer to the view's layer when created and
/// never removes it when dropped, so every recreated surface left the old
/// layer in the window holding its last frame (+3 MB of Core Animation
/// memory per loss, one loss per run: the growth M10 measured). The macOS
/// loss still drops and recreates the raster target and the offscreen
/// pool.
const RECREATE_WINDOW_SURFACE: bool = !cfg!(target_os = "macos");

/// Run one present inside an autorelease pool on macOS. softbuffer's
/// present makes a `CGImage` and a Core Animation transaction each frame;
/// the suite runs inside one winit callback, so without a pool of its own
/// they would live until the suite returned and show up as growth between
/// runs (the macOS app does the same in `LayerPerfPresenter`).
#[cfg(target_os = "macos")]
fn drain_autoreleased<T>(f: impl FnOnce() -> T) -> T {
    objc2::rc::autoreleasepool(|_| f())
}

#[cfg(not(target_os = "macos"))]
fn drain_autoreleased<T>(f: impl FnOnce() -> T) -> T {
    f()
}

/// Send the presented frame to the window server now. softbuffer commits
/// its own transaction, but inside one long winit callback that transaction
/// is nested in the run loop's implicit one, which only commits when the
/// callback returns; until then every frame's image is kept. The macOS app
/// flushes the same way in `LayerPerfPresenter`.
#[cfg(target_os = "macos")]
fn commit_to_compositor() {
    objc2_quartz_core::CATransaction::flush();
}

#[cfg(not(target_os = "macos"))]
fn commit_to_compositor() {}

struct App {
    report: Option<Result<Value, String>>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.report.is_some() {
            return;
        }
        let run = || -> Result<Value, String> {
            let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
            let attrs = Window::default_attributes()
                .with_title(format!("{TITLE} (M10 perf check)"))
                .with_inner_size(LogicalSize::new(VIEW.0, VIEW.1))
                .with_resizable(true);
            let window = Rc::new(
                event_loop
                    .create_window(attrs)
                    .map_err(|e| format!("create window: {e}"))?,
            );
            let surface = soft_surface(&window)?;
            let scale = window.scale_factor();
            let mut host = WindowHost {
                book: book.clone(),
                window,
                surface,
                raster: None,
                pool: OffscreenPool::new(),
                size: VIEW,
                scale,
                surfaces: 0,
                pixels: Vec::new(),
            };
            let mut v = perf_check::run(&mut host, &book, perf_check::runs_from_env())?;
            v["window_surfaces_created"] = host.surfaces.into();
            Ok(v)
        };
        self.report = Some(run());
        event_loop.exit();
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

/// Run the suite in a window; the report, or why it could not run.
pub fn run() -> Result<Value, String> {
    let event_loop = EventLoop::new().map_err(|e| format!("event loop: {e}"))?;
    let mut app = App { report: None };
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("event loop: {e}"))?;
    app.report
        .unwrap_or_else(|| Err("the window never opened".into()))
}
