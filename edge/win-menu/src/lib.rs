//! A native Win32 menu bar and context menu for a winit window, through
//! `muda`.
//!
//! muda attaches a menu to a window by its `HWND`, and those calls are
//! `unsafe fn` because muda cannot check that the handle names a live
//! window. `NativeMenu` makes them safe by owning an `Rc<Window>`: winit
//! destroys a window's `HWND` only when the last `Window` is dropped (a
//! close request is just an event), so while a `NativeMenu` exists its
//! `HWND` is valid. Its `Drop` detaches the menu (muda removes its window
//! subclass and calls `SetMenu(hwnd, NULL)`) before that `Rc` is released.
//!
//! This is the only first-party `unsafe` in the Windows host, in one
//! audited module: three calls (`attach`, `NativeMenu::popup` and `Drop`). The crate
//! denies `unsafe_code` everywhere else. On every other platform it is empty.
#![deny(unsafe_code)]
#![warn(missing_docs)]

// The one allowance: this module holds the three muda calls that take a raw
// HWND (attach, popup, detach), each with its SAFETY argument.
#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use muda::{ContextMenu, Menu};
    use std::rc::Rc;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::Window;

    /// Why a menu could not be attached.
    #[derive(Debug)]
    pub enum Error {
        /// The window has no Win32 handle (it is not a Win32 window).
        NoHwnd,
        /// muda refused to attach the menu.
        Muda(muda::Error),
    }

    impl std::fmt::Display for Error {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Error::NoHwnd => f.write_str("the window has no Win32 handle"),
                Error::Muda(e) => write!(f, "muda: {e}"),
            }
        }
    }

    impl std::error::Error for Error {}

    /// A menu bar attached to a window. Dropping it detaches the menu while
    /// the window still exists; the window itself is released afterwards.
    pub struct NativeMenu {
        menu: Menu,
        hwnd: isize,
        // Declared last: dropped after `Drop::drop` has detached the menu.
        window: Rc<Window>,
    }

    fn hwnd_of(window: &Window) -> Result<isize, Error> {
        match window.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => Ok(h.hwnd.get()),
            _ => Err(Error::NoHwnd),
        }
    }

    /// Attach `menu` as `window`'s menu bar.
    pub fn attach(menu: Menu, window: Rc<Window>) -> Result<NativeMenu, Error> {
        let hwnd = hwnd_of(&window)?;
        // SAFETY: `hwnd` comes from winit's raw-window-handle for `window`,
        // and `window` (an `Rc`) is moved into the returned `NativeMenu`, so
        // the HWND stays valid until `NativeMenu::drop` detaches the menu.
        // On error nothing is kept attached (muda only records the window
        // after a successful attach).
        unsafe {
            menu.init_for_hwnd(hwnd).map_err(Error::Muda)?;
        }
        Ok(NativeMenu { menu, hwnd, window })
    }

    impl NativeMenu {
        /// The attached menu.
        pub fn menu(&self) -> &Menu {
            &self.menu
        }

        /// The window the menu is attached to.
        pub fn window(&self) -> &Rc<Window> {
            &self.window
        }

        /// Show `items` as a context menu at `at` (physical pixels from the
        /// window's top-left), or at the cursor. Blocks in the system's menu
        /// loop; returns true if an item was chosen (its `MenuEvent` is
        /// delivered through muda's receiver as usual).
        pub fn popup(&self, items: &dyn ContextMenu, at: Option<(i32, i32)>) -> bool {
            let position = at.map(|(x, y)| muda::dpi::PhysicalPosition::new(x, y).into());
            // SAFETY: `self.hwnd` is the HWND of `self.window`, which this
            // value keeps alive (see `attach`).
            unsafe { items.show_context_menu_for_hwnd(self.hwnd, position) }
        }
    }

    impl Drop for NativeMenu {
        fn drop(&mut self) {
            // SAFETY: `self.window` is still alive here (fields drop after
            // this body), so `self.hwnd` names a live window.
            unsafe {
                let _ = self.menu.remove_for_hwnd(self.hwnd);
            }
        }
    }
}

#[cfg(windows)]
pub use win::{attach, Error, NativeMenu};
