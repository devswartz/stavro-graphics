//! A GLFW window whose OpenGL context the SDK draws with.
#![forbid(unsafe_code)]

use glfw::{Context, Glfw, PWindow, WindowEvent, WindowHint, WindowMode};
use stavro_graphics_sdk::GlSurface;
use std::ffi::{c_void, CStr};

/// The size a window opens with.
pub const WIDTH: u32 = 720;
pub const HEIGHT: u32 = 460;

/// The window and its surface. Drop images made with it first.
pub struct GlfwWindow {
    // Field order: the surface goes before the context.
    pub surface: GlSurface,
    pub window: PWindow,
    _events: glfw::GlfwReceiver<(f64, WindowEvent)>,
}

impl GlfwWindow {
    /// A window of its own or, with `share`, one whose context shares that
    /// window's objects.
    pub fn open(glfw: &mut Glfw, title: &str, share: Option<&Self>) -> Self {
        glfw.window_hint(WindowHint::AlphaBits(Some(8)));
        glfw.window_hint(WindowHint::StencilBits(Some(8)));
        glfw.window_hint(WindowHint::Samples(Some(0)));
        let mode = WindowMode::Windowed;
        let made = match share {
            None => glfw.create_window(WIDTH, HEIGHT, title, mode),
            Some(with) => with.window.create_shared(WIDTH, HEIGHT, title, mode),
        };
        let (mut window, events) = made.expect("a window with an OpenGL context");
        window.make_current();
        let (w, h) = window.get_framebuffer_size();
        // GLFW's context is a WGL or GLX one, and GLX answers any name.
        let load = |name: &CStr| match name.to_str() {
            Ok(name) if !name.starts_with("egl") => window
                .get_proc_address(name)
                .map_or(std::ptr::null(), |f| f as *const c_void),
            _ => std::ptr::null(),
        };
        let surface = GlSurface::with_loader(load, w as u32, h as u32, 0, 8, 1.);
        GlfwWindow {
            surface: surface.expect("a surface on the window"),
            window,
            _events: events,
        }
    }
}

impl Drop for GlfwWindow {
    fn drop(&mut self) {
        self.window.make_current();
    }
}
