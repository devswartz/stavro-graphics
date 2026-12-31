//! The SDK's OpenGL checks (`sdk/tests/gpu`) with the compiled SDK. The files are
//! the repository's own: packaging/bundle-consumer.py puts them in ../probes/tests.
// One block allows it: opening the windows.
#![deny(unsafe_code)]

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

use glfw::Glfw;
use stavro_graphics_sdk::GlSurface;
use stavro_graphics_window::GlfwWindow;

struct Target(GlfwWindow);

impl checks::Target for Target {
    fn current(&mut self, width: u32, height: u32, scale: f64) -> &mut GlSurface {
        let surface = self.0.surface();
        surface.resize(width, height, scale).expect("a size");
        surface
    }
    fn present(&mut self) {
        self.0.present();
    }
}

/// Two windows, each with its own context.
fn open(glfw: &mut Glfw) -> [Target; 2] {
    let title = "Stavro Graphics GPU probes";
    // SAFETY: the checks reach a surface only through `Target::current`, for one
    // pass at a time, and leave it in its window. A scene's images go while its
    // own window is current (`Stage::current`), and before the windows do.
    // Nothing else here calls GL.
    #[allow(unsafe_code)]
    let windows = unsafe { [GlfwWindow::open(glfw, title), GlfwWindow::open(glfw, title)] };
    windows.map(Target)
}

fn main() {
    let glfw = glfw::init_no_callbacks().expect("a display");
    let windows = open(&mut glfw.clone());
    checks::all(windows, |mut old| {
        for Target(w) in &mut old {
            w.surface().abandon();
        }
        drop(old);
        open(&mut glfw.clone())
    });
    println!("gpu probes ok");
}
