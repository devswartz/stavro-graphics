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
//! While one of these menus is open, the module `open` gives its window a UI
//! Automation provider, so a screen reader hears the highlighted row.
//!
//! This is the only first-party `unsafe` in the Windows host, in two audited
//! modules: `win` has muda's three calls (`attach`, `NativeMenu::popup` and
//! `Drop`), `open` the user32 and comctl32 calls that follow an open menu.
//! The crate denies `unsafe_code` everywhere else. On every other platform it
//! is empty.
#![deny(unsafe_code)]
#![warn(missing_docs)]

#[cfg(any(windows, test))]
mod tree;

// Follows an open menu for UI Automation: each call with its SAFETY argument.
#[cfg(windows)]
#[allow(unsafe_code)]
mod open;

// Holds the three muda calls that take a raw HWND (attach, popup, detach),
// each with its SAFETY argument.
#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use crate::open;
    use muda::{ContextMenu, Menu, MenuId};
    use std::rc::Rc;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::Window;

    /// Why a menu could not be attached.
    #[derive(Debug)]
    pub enum Error {
        /// The window has no Win32 handle (it is not a Win32 window).
        NoHwnd,
        /// Windows refused to subclass the window.
        Subclass,
        /// muda refused to attach the menu.
        Muda(muda::Error),
    }

    impl std::fmt::Display for Error {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Error::NoHwnd => f.write_str("the window has no Win32 handle"),
                Error::Subclass => f.write_str("the window cannot be subclassed"),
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

    /// Attach `menu` as `window`'s menu bar. muda has no radio rows, only
    /// check rows; `is_radio` says which of those are radio buttons for
    /// assistive technology. `None` gives open menus no provider and leaves
    /// them to Windows.
    pub fn attach(
        menu: Menu,
        window: Rc<Window>,
        is_radio: Option<fn(&MenuId) -> bool>,
    ) -> Result<NativeMenu, Error> {
        let hwnd = hwnd_of(&window)?;
        // SAFETY: `hwnd` comes from winit's raw-window-handle for `window`,
        // and `window` (an `Rc`) is moved into the returned `NativeMenu`, so
        // the HWND stays valid until `NativeMenu::drop` detaches the menu.
        // On error nothing is kept attached (muda only records the window
        // after a successful attach).
        unsafe {
            menu.init_for_hwnd(hwnd).map_err(Error::Muda)?;
        }
        // From here `Drop` undoes the attachment, on the error path too.
        let native = NativeMenu { menu, hwnd, window };
        if let Some(is_radio) = is_radio {
            if !open::watch(hwnd, native.menu.clone(), is_radio) {
                return Err(Error::Subclass);
            }
        }
        Ok(native)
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

        /// Show `items` as a context menu, called `name` for assistive
        /// technology, at `at` (physical pixels from the window's top-left),
        /// or at the cursor. Blocks in the system's menu loop; returns true if
        /// an item was chosen (its `MenuEvent` is delivered through muda's
        /// receiver as usual).
        pub fn popup(&self, items: &Menu, name: &str, at: Option<(i32, i32)>) -> bool {
            let position = at.map(|(x, y)| muda::dpi::PhysicalPosition::new(x, y).into());
            open::set_context(self.hwnd, Some((items.clone(), name.to_owned())));
            // SAFETY: `self.hwnd` is the HWND of `self.window`, which this
            // value keeps alive (see `attach`).
            let chosen = unsafe { items.show_context_menu_for_hwnd(self.hwnd, position) };
            open::set_context(self.hwnd, None);
            chosen
        }
    }

    impl Drop for NativeMenu {
        fn drop(&mut self) {
            open::unwatch(self.hwnd);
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
