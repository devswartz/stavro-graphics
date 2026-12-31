//! The SDK's OpenGL checks (`sdk/tests/gpu`) with the compiled SDK. The files are
//! the repository's own: packaging/bundle-consumer.py puts them in ../probes/tests.
#![forbid(unsafe_code)]

#[path = "../../../probes/tests/gpu/checks.rs"]
mod checks;
#[path = "../../../probes/tests/caret/fixture.rs"]
#[allow(dead_code)] // the CPU's stage
mod fixture;
#[path = "../../../probes/tests/recording/checks.rs"]
mod recording;
#[path = "../../../probes/tests/slide/checks.rs"]
mod slide;
#[path = "../../../probes/tests/tiles/checks.rs"]
mod tiles;

use glfw::{Context, Glfw};
use stavro_graphics_sdk::GlSurface;
use stavro_graphics_window::GlfwWindow;

struct Target(GlfwWindow);

impl checks::Target for Target {
    fn current(&mut self, width: u32, height: u32, scale: f64) -> &mut GlSurface {
        self.0.window.make_current();
        let surface = &mut self.0.surface;
        surface.resize(width, height, scale).expect("a size");
        surface
    }
    fn present(&mut self) {
        self.0.window.swap_buffers();
    }
}

/// Two windows. Their contexts share objects, because an image may be dropped
/// while the other window's context is current.
fn open(glfw: &mut Glfw) -> [Target; 2] {
    let first = GlfwWindow::open(glfw, "Stavro Graphics GPU probes", None);
    let second = GlfwWindow::open(glfw, "Stavro Graphics GPU probes", Some(&first));
    [Target(first), Target(second)]
}

fn main() {
    let glfw = glfw::init_no_callbacks().expect("a display");
    let windows = open(&mut glfw.clone());
    checks::all(windows, |mut old| {
        for Target(w) in &mut old {
            w.window.make_current();
            w.surface.abandon();
        }
        drop(old);
        open(&mut glfw.clone())
    });
    println!("gpu probes ok");
}
