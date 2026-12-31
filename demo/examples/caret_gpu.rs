//! The SDK's caret fixture (`sdk/tests/caret`) on OpenGL: B01 to B04 and B06.
//!
//! `cargo run -p stavro-graphics-demo --example caret_gpu`
//!
//! It prints the counters of a blink; a failed check panics. A pass on a
//! software driver (Mesa llvmpipe under Xvfb) says nothing about real hardware.
#![forbid(unsafe_code)]

#[cfg(any(windows, target_os = "linux"))]
#[path = "../../sdk/tests/caret/fixture.rs"]
#[allow(dead_code)] // the CPU's stage
mod fixture;

#[cfg(any(windows, target_os = "linux"))]
mod gpu {
    use super::fixture::{self, Meters, Stage, VIEW};
    use stavro_graphics_sdk::fonts::bundled;
    use stavro_graphics_sdk::{Damage, FontBook, Offscreen, Painter};
    use stavro_graphics_skia::{GlShare, GlWindow};
    use std::cell::RefCell;
    use std::rc::Rc;
    use winit::application::ApplicationHandler;
    use winit::dpi::PhysicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowId};

    const SCALES: [f64; 3] = [1., 1.25, 2.];

    /// One window, shared by the stages of a check. Each frame is drawn and
    /// presented whole.
    struct Gpu {
        window: Rc<RefCell<GlWindow>>,
        fonts: FontBook,
        scale: f64,
        screen: Vec<u8>,
        meters: Meters,
    }

    impl Stage for Gpu {
        fn scale(&self) -> f64 {
            self.scale
        }
        fn offscreen(&mut self, use_it: &mut dyn FnMut(&mut dyn Offscreen)) {
            let mut window = self.window.borrow_mut();
            let surface = window.surface();
            surface.set_offscreen_meter(Some(self.meters.document.clone()));
            use_it(&mut surface.offscreen(&self.fonts));
        }
        fn frame(&mut self, _: Damage, draw: &mut dyn FnMut(&mut dyn Painter)) {
            let mut window = self.window.borrow_mut();
            let surface = window.surface();
            surface.set_meter(Some(self.meters.frame.clone()));
            surface.clear([214, 218, 224, 255]);
            draw(&mut surface.painter(&self.fonts));
            assert_eq!(surface.take_errors(), []);
            assert!(surface.finish(), "the GPU finishes the frame");
            let pixels = surface.pixels().expect("the frame can be read");
            window.present().expect("the frame is presented");
            let presented = u64::from(pixels.width) * u64::from(pixels.height);
            self.meters
                .frame
                .record(|w| w.presented_pixels += presented);
            self.screen = pixels.data;
        }
        fn screen(&self) -> &[u8] {
            &self.screen
        }
        fn meters(&self) -> &Meters {
            &self.meters
        }
    }

    fn check(event_loop: &ActiveEventLoop) -> Result<(), String> {
        let attrs = Window::default_attributes()
            .with_title("Stavro Graphics caret checks")
            .with_inner_size(PhysicalSize::new(VIEW.0 * 2., VIEW.1 * 2.));
        let gl = GlShare::new().window(event_loop, attrs, false)?;
        gl.make_current()?;
        println!("GL: {:?}", gl.info());
        let window = Rc::new(RefCell::new(gl));
        let fonts = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
        for scale in SCALES {
            let (w, h) = fixture::pixels(scale);
            window.borrow_mut().resize(w, h, scale)?;
            let stage = || Gpu {
                window: window.clone(),
                fonts: fonts.clone(),
                scale,
                screen: Vec::new(),
                meters: Meters::default(),
            };
            let [warm, control] = fixture::b01(stage);
            println!("scale {scale}: B01 {:?}", warm.frame);
            println!("  document {:?}", warm.document);
            println!("  control {:?}", control.frame);
            fixture::b02(stage);
            // An image is filtered on the GPU, so it is compared with images.
            fixture::b03(stage, false);
            fixture::b04(stage);
            fixture::b06(stage());
            println!("scale {scale}: B01, B02, B03, B04 and B06 pass");
        }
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
