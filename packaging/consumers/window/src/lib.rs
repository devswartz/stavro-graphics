//! A GLFW window whose OpenGL context the SDK draws with.
// One function allows it: `GlfwWindow::open`, whose caller has a rule to keep.
#![deny(unsafe_code, unsafe_op_in_unsafe_fn)]

use glfw::{Context, Glfw, PWindow, WindowEvent, WindowHint, WindowMode};
use stavro_graphics_sdk::GlSurface;
use std::ffi::{c_void, CStr};

/// The size a window opens with.
pub const WIDTH: u32 = 720;
pub const HEIGHT: u32 = 460;

/// The window and its surface, to be used as [GlfwWindow::open] says.
pub struct GlfwWindow {
    // Field order: the surface goes before the context.
    surface: GlSurface,
    window: PWindow,
    _events: glfw::GlfwReceiver<(f64, WindowEvent)>,
}

impl GlfwWindow {
    /// A window with its own OpenGL context.
    ///
    /// # Safety
    ///
    /// [GlfwWindow::surface] makes the window's context current, and dropping
    /// the window does so for its surface. The rest is the caller's part of
    /// `GlSurface::with_loader`:
    ///
    /// - Use a surface only until another window is opened or dropped, another
    ///   window's surface is asked for, or another context is made current.
    /// - Leave each surface in its window: do not swap or replace it.
    /// - Drop the images made with a surface before its window, and draw or
    ///   drop them only while that window's context is the current one.
    /// - Your own GL calls restore the state they change and leave the
    ///   renderer's objects alone.
    #[allow(unsafe_code)]
    pub unsafe fn open(glfw: &mut Glfw, title: &str) -> Self {
        glfw.window_hint(WindowHint::AlphaBits(Some(8)));
        glfw.window_hint(WindowHint::StencilBits(Some(8)));
        glfw.window_hint(WindowHint::Samples(Some(0)));
        let made = glfw.create_window(WIDTH, HEIGHT, title, WindowMode::Windowed);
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
        // SAFETY: the window's context is current, and `load` returns what GLFW
        // finds for it, or null. Both fields are private: `surface` and `drop`
        // make the context current first, and the surface drops before the window
        // that owns the context. The caller keeps the rest.
        let surface = unsafe { GlSurface::with_loader(load, w as u32, h as u32, 0, 8, 1.) };
        GlfwWindow {
            surface: surface.expect("a surface on the window"),
            window,
            _events: events,
        }
    }

    /// The surface, with the window's context made current.
    pub fn surface(&mut self) -> &mut GlSurface {
        self.window.make_current();
        &mut self.surface
    }

    /// The size in device pixels; 0 for a minimized window.
    pub fn size(&self) -> (i32, i32) {
        self.window.get_framebuffer_size()
    }

    /// Show the frame.
    pub fn present(&mut self) {
        self.window.swap_buffers();
    }

    pub fn should_close(&self) -> bool {
        self.window.should_close()
    }
}

impl Drop for GlfwWindow {
    fn drop(&mut self) {
        self.window.make_current();
    }
}
