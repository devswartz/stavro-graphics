//! `--perf-check` in the demo's real window: the M10 suite ([crate::perf_check])
//! on a winit window presenting through softbuffer: the CPU path, which is
//! the interactive window's `--renderer=cpu` and fallback path. With
//! `--renderer=gpu` (Windows, Linux) the same suite runs on the window's
//! shared GL context instead (`GpuHost`), judged against the same row. The window is
//! created at the workload's view size and every frame the suite asks for is
//! rasterised at the window's scale factor into a surface kept between frames
//! and copied to the window.
//!
//! - **Resize**: the window is asked for the new size (`request_inner_size`)
//!   and the surface is recreated at it; the suite does not wait for the
//!   window manager to confirm, so the timed frame is the host's own work.
//! - **Loss**: the CPU path has no device to lose. The host drops its
//!   softbuffer context and surface (not on macOS, see
//!   `RECREATE_WINDOW_SURFACE`), its raster surface and the offscreen
//!   pool, and recreates them, which is what a lost window surface costs.
//!   The readback buffer is plain host memory and is kept: freeing and
//!   reallocating it per loss raised glibc's dynamic mmap threshold, after
//!   which frame-sized allocations stayed in the heap (+25 MB RSS at run 3
//!   on Linux).

use crate::chart::FixtureChart;
use crate::os_peak;
use crate::perf_check::{self, Loss, Memory, PerfHost, Target, BACKDROP, VIEW};
use crate::window::{Renderer, TITLE};
use serde_json::Value;
use stavro_application::View;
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

/// The suite on the desktop GL window: the interactive renderer of the shell
/// and the demo window on Windows and Linux. A frame ends when the GPU has
/// finished it and the buffers are swapped (no vertical sync), so the time is
/// the work and not only its submission. Each loss gives up the shared
/// context ([stavro_graphics_skia::GlShare::lose]) and makes a new one.
#[cfg(any(windows, target_os = "linux"))]
mod gpu {
    use super::*;
    use crate::gpu_targets;
    use stavro_graphics_skia::{GlShare, GlWindow};
    use std::time::{Duration, Instant};

    pub struct GpuHost<'a> {
        pub book: FontBook,
        pub event_loop: &'a ActiveEventLoop,
        pub share: GlShare,
        pub window: Rc<Window>,
        /// Always there except inside [PerfHost::lose].
        pub gl: Option<GlWindow>,
        pub size: (f64, f64),
        pub scale: f64,
        /// The largest memory samples, for the targets.
        pub peaks: gpu_targets::Peaks,
    }

    impl GpuHost<'_> {
        fn px(&self) -> (u32, u32) {
            let px = |v: f64| ((v * self.scale).round() as u32).max(1);
            (px(self.size.0), px(self.size.1))
        }

        fn draw(&mut self, chart: &mut FixtureChart) -> Result<(), String> {
            let (w, h) = self.px();
            let gl = self.gl.as_mut().ok_or("no GL window")?;
            gl.make_current()?;
            if (gl.surface_ref().width(), gl.surface_ref().height()) != (w, h) {
                gl.resize(w, h, self.scale)?;
            }
            let surface = gl.surface();
            chart
                .refresh_caches(&mut surface.offscreen(&self.book), self.scale)
                .map_err(|e| format!("offscreen: {e}"))?;
            surface.clear(BACKDROP);
            chart.render(&mut surface.painter(&self.book));
            let errors = surface.take_errors();
            if !errors.is_empty() {
                return Err(format!("paint errors: {errors:?}"));
            }
            if !surface.finish() {
                return Err("the GPU did not finish the frame".into());
            }
            Ok(())
        }

        /// The window manager applies a size when it gets to it. Reading
        /// the framebuffer back needs the window to really be that large.
        fn wait_for_size(&self) -> Result<(), String> {
            let want = self.px();
            let end = Instant::now() + Duration::from_secs(2);
            loop {
                let have = self.window.inner_size();
                if have.width >= want.0 && have.height >= want.1 {
                    return Ok(());
                }
                if Instant::now() > end {
                    return Err(format!(
                        "the window is {} x {} pixels and the suite needs {} x {}: use a larger screen or a lower display scale",
                        have.width, have.height, want.0, want.1
                    ));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    impl PerfHost for GpuHost<'_> {
        fn target(&self) -> Option<Target> {
            Target::native_demo()
        }
        fn description(&self) -> String {
            let gl = self.gl.as_ref().map(GlWindow::info);
            format!(
                "stavro-graphics-demo window (winit + glutin, Skia Ganesh GL, {}, {})",
                gl.map_or("no context".into(), |i| format!("{} {}", i.api, i.version)),
                std::env::consts::OS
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
            self.draw(chart)?;
            self.gl.as_mut().ok_or("no GL window")?.present()
        }
        fn capture(&mut self, chart: &mut FixtureChart) -> Result<Pixels, String> {
            self.wait_for_size()?;
            // A frame first: the back buffer takes the window's new size at
            // a swap.
            self.present(chart)?;
            self.draw(chart)?;
            let pixels = self.gl.as_mut().and_then(|g| g.surface().pixels());
            pixels.ok_or_else(|| "cannot read the framebuffer back".into())
        }
        fn lose(&mut self) -> Result<Loss, String> {
            self.share.lose();
            self.gl = None;
            self.gl = Some(
                self.share
                    .attach(self.event_loop, self.window.clone(), false)?,
            );
            Ok(Loss::Recovered)
        }
        fn memory(&mut self) -> Memory {
            let s = self.gl.as_ref().map(GlWindow::surface_ref);
            let process = memory_stats::memory_stats().map(|m| m.physical_mem);
            let gpu_bytes = s.map(|s| s.gpu_resource_bytes());
            self.peaks.sample(process, gpu_bytes);
            Memory {
                process_mb: process.map(|b| b as f64 / 1_048_576.),
                gpu_bytes,
                gpu_count: s.map(|s| s.gpu_resource_count()),
            }
        }
        fn offscreen_stats(&self) -> OffscreenStats {
            self.gl
                .as_ref()
                .map(|g| g.surface_ref().offscreen_stats())
                .unwrap_or_default()
        }
    }

    pub fn run(event_loop: &ActiveEventLoop) -> Result<Value, String> {
        let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
        let share = GlShare::new();
        let gl = share
            .window(event_loop, super::attributes(), false)
            .map_err(|e| format!("{}{e}", super::GPU_UNAVAILABLE))?;
        let window = gl.window().clone();
        let scale = window.scale_factor();
        let info = gl.info().clone();
        let reset_check = gl.reset_check().unwrap_or_else(|why| why);
        let mut host = GpuHost {
            book: book.clone(),
            event_loop,
            share,
            window,
            gl: Some(gl),
            size: VIEW,
            scale,
            peaks: gpu_targets::Peaks::default(),
        };
        let mut v = perf_check::run(&mut host, &book, perf_check::runs_from_env())?;
        v["gl"] = serde_json::json!({
            "platform": info.platform, "api": info.api, "version": info.version,
            "contexts_made": host.share.contexts_made(),
            "reset_check": reset_check, "reset_queries": host.share.reset_queries(),
        });
        // After the suite has judged the run.
        gpu_targets::attach(&mut v, host.peaks);
        Ok(v)
    }
}

/// What a GPU run's error starts with when there is no GPU to run on.
pub const GPU_UNAVAILABLE: &str = "GPU unavailable: ";

fn attributes() -> winit::window::WindowAttributes {
    Window::default_attributes()
        .with_title(format!("{TITLE} (M10 perf check)"))
        .with_inner_size(LogicalSize::new(VIEW.0, VIEW.1))
        .with_resizable(true)
}

struct App {
    renderer: Renderer,
    report: Option<Result<Value, String>>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.report.is_some() {
            return;
        }
        let gpu = self.renderer == Renderer::Gpu;
        let run = || -> Result<Value, String> {
            if gpu {
                #[cfg(any(windows, target_os = "linux"))]
                return gpu::run(event_loop);
                #[cfg(not(any(windows, target_os = "linux")))]
                return Err(format!(
                    "{GPU_UNAVAILABLE}this build has no GPU renderer on {}",
                    std::env::consts::OS
                ));
            }
            let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
            let window = Rc::new(
                event_loop
                    .create_window(attributes())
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

/// Run the suite in a window, on the GPU for [Renderer::Gpu] and on the CPU
/// otherwise; the report, or why it could not run.
pub fn run(renderer: Renderer) -> Result<Value, String> {
    let event_loop = EventLoop::new().map_err(|e| format!("event loop: {e}"))?;
    let mut app = App {
        renderer,
        report: None,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("event loop: {e}"))?;
    let mut report = app
        .report
        .unwrap_or_else(|| Err("the window never opened".into()))?;
    // Last of all: reading it starts a process on Windows.
    os_peak::attach(&mut report);
    Ok(report)
}
