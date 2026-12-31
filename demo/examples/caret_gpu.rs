//! The SDK's checks on OpenGL (`sdk/tests/gpu`) in the desktop host's windows,
//! which share one context.
//!
//! `cargo run -p stavro-graphics-demo --example caret_gpu`
//!
//! `packaging/consumers/window` runs them with the compiled SDK.
#![forbid(unsafe_code)]

#[cfg(any(windows, target_os = "linux"))]
#[path = "../../sdk/tests/caret/fixture.rs"]
#[allow(dead_code)] // the CPU's stage
mod fixture;

#[cfg(any(windows, target_os = "linux"))]
#[path = "../../sdk/tests/slide/checks.rs"]
mod slide;

#[cfg(any(windows, target_os = "linux"))]
#[path = "../../sdk/tests/recording/checks.rs"]
mod recording;

#[cfg(any(windows, target_os = "linux"))]
#[path = "../../sdk/tests/tiles/checks.rs"]
mod tiles;

#[cfg(any(windows, target_os = "linux"))]
#[path = "../../sdk/tests/gpu/checks.rs"]
mod checks;

#[cfg(any(windows, target_os = "linux"))]
mod gpu {
    use super::checks::{self, Target};
    use super::fixture::VIEW;
    use stavro_graphics_sdk::GlSurface;
    use stavro_graphics_skia::{GlShare, GlWindow};
    use winit::application::ApplicationHandler;
    use winit::dpi::PhysicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowId};

    impl Target for GlWindow {
        fn current(&mut self, width: u32, height: u32, scale: f64) -> &mut GlSurface {
            self.make_current().expect("its context is current");
            self.resize(width, height, scale).expect("a size");
            self.surface()
        }
        fn present(&mut self) {
            GlWindow::present(self).expect("the frame is presented");
        }
    }

    fn check(event_loop: &ActiveEventLoop) -> Result<(), String> {
        let share = GlShare::new();
        let open = || {
            let attrs = Window::default_attributes()
                .with_title("Stavro Graphics caret checks")
                .with_inner_size(PhysicalSize::new(VIEW.0 * 2., VIEW.1 * 2.));
            share.window(event_loop, attrs, false)
        };
        let windows = [open()?, open()?];
        println!("GL: {:?}", windows[0].info());
        // A real loss: both windows get a context of a new share group.
        checks::all(windows, |old| {
            share.lose();
            old.map(|w| w.window().clone())
                .map(|w| share.attach(event_loop, w, false).expect("a new context"))
        });
        Ok(())
    }

    #[derive(Default)]
    struct App(Option<Result<(), String>>);

    impl ApplicationHandler for App {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.0.is_none() {
                self.0 = Some(check(event_loop));
                event_loop.exit();
            }
        }
        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }

    pub fn run() -> Result<(), String> {
        let event_loop = EventLoop::new().map_err(|e| format!("event loop: {e}"))?;
        let mut app = App::default();
        event_loop
            .run_app(&mut app)
            .map_err(|e| format!("event loop: {e}"))?;
        app.0.ok_or("the window never opened")?
    }
}

fn main() -> Result<(), String> {
    #[cfg(any(windows, target_os = "linux"))]
    return gpu::run();
    #[cfg(not(any(windows, target_os = "linux")))]
    Err("the desktop GPU renderer is for Windows and Linux".into())
}
