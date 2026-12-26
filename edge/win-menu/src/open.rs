//! The open menu as UI Automation sees it.
//!
//! An open drop-down or context menu is a window of its own, of the system
//! class `#32768`. UI Automation asks it for a provider, gets none, and
//! reports an unnamed pane as the focus while the arrow keys move. Here that
//! window gets a provider: an AccessKit adapter with the menu's rows, whose
//! focus is the row Windows highlights.
//!
//! - The owner window is subclassed for `WM_ENTERIDLE`. The menu loop sends
//!   it, with the popup's HWND, each time it has handled its input.
//! - The popup is subclassed for `WM_GETOBJECT`, only for UI Automation's
//!   own object id. MSAA keeps the system's menu object.
//!
//! Windows runs the menu: nothing here moves the highlight or picks a row.

use crate::tree::{tree, Kind, Row};
use accesskit::{ActionHandler, ActionRequest, ActivationHandler, Rect, TreeUpdate};
use accesskit_windows::Adapter;
use muda::{ContextMenu, Menu, MenuId, MenuItemKind};
use std::cell::RefCell;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Accessibility::UiaRootObjectId;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetMenu, GetMenuItemRect, GetMenuState, GetSubMenu, SendMessageW, HMENU,
    MF_BYPOSITION, MF_HILITE, MN_GETHMENU, MSGF_MENU, WM_ENTERIDLE, WM_GETOBJECT, WM_NCDESTROY,
};

// TEMPORARY diagnostic trace, only with STAVRO_MENU_TRACE=<file>.
fn trace(line: std::fmt::Arguments) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("STAVRO_MENU_TRACE") {
        if let Ok(mut f) = std::fs::File::options()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

/// This crate's subclass id (muda uses 200 to 202 with its own procedure).
const SUBCLASS: usize = 0x57A7;

/// A window with native menus.
struct Owner {
    hwnd: HWND,
    bar: Menu,
    /// The context menu while it is open, with its name.
    context: Option<(Menu, String)>,
    is_radio: fn(&MenuId) -> bool,
}

/// The popup menu that is open on this thread. A thread runs one menu loop.
struct Popup {
    hwnd: HWND,
    owner: HWND,
    source: Source,
    adapter: Adapter,
}

/// What a popup shows.
#[derive(Clone)]
struct Source {
    menu: isize,
    name: String,
    items: Vec<MenuItemKind>,
    is_radio: fn(&MenuId) -> bool,
}

// Windows calls a window's procedure on the thread that made the window, so
// both procedures find their state here and no pointer goes through Win32.
// No borrow is held across a call that can send a message.
thread_local! {
    static OWNERS: RefCell<Vec<Owner>> = const { RefCell::new(Vec::new()) };
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

/// The rows have no actions: Windows runs the menu.
struct NoActions;

impl ActionHandler for NoActions {
    fn do_action(&mut self, _: ActionRequest) {}
}

struct Initial(Option<TreeUpdate>);

impl ActivationHandler for Initial {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.take()
    }
}

/// Follow the menus of `hwnd`, a live window of this thread, until
/// [`unwatch`]. False if Windows refused.
pub fn watch(hwnd: isize, bar: Menu, is_radio: fn(&MenuId) -> bool) -> bool {
    let hwnd = HWND(hwnd as _);
    // SAFETY: the caller names a live window of this thread, and `owner_proc`
    // has the signature Windows calls. It uses no reference data, so nothing
    // has to outlive the subclass.
    if !unsafe { SetWindowSubclass(hwnd, Some(owner_proc), SUBCLASS, 0) }.as_bool() {
        return false;
    }
    OWNERS.with_borrow_mut(|o| {
        o.push(Owner {
            hwnd,
            bar,
            context: None,
            is_radio,
        })
    });
    true
}

/// Stop following `hwnd`, which is still alive.
pub fn unwatch(hwnd: isize) {
    let hwnd = HWND(hwnd as _);
    if POPUP.with_borrow(|p| p.as_ref().is_some_and(|p| p.owner == hwnd)) {
        close();
    }
    // SAFETY: the pair `watch` installed, on a window that is still alive.
    unsafe {
        let _ = RemoveWindowSubclass(hwnd, Some(owner_proc), SUBCLASS);
    }
    let gone = OWNERS.with_borrow_mut(|o| {
        let at = o.iter().position(|o| o.hwnd == hwnd)?;
        Some(o.remove(at))
    });
    drop(gone);
}

/// The context menu `hwnd` is about to show, or `None` when it has closed.
pub fn set_context(hwnd: isize, context: Option<(Menu, String)>) {
    let hwnd = HWND(hwnd as _);
    OWNERS.with_borrow_mut(|o| {
        if let Some(o) = o.iter_mut().find(|o| o.hwnd == hwnd) {
            o.context = context;
        }
    });
}

/// The menu with the handle `menu`, if it is one of `owner`'s. The window's
/// system menu is not: it stays as Windows shows it.
///
/// muda keeps two handles for a submenu and tells only one of them, so a
/// submenu is found by its position in the menu that opens it.
fn source(owner: HWND, menu: isize) -> Option<Source> {
    fn find(
        at: HMENU,
        name: String,
        items: Vec<MenuItemKind>,
        menu: isize,
    ) -> Option<(String, Vec<MenuItemKind>)> {
        if at.0 as isize == menu {
            return Some((name, items));
        }
        items.iter().enumerate().find_map(|(i, item)| {
            let MenuItemKind::Submenu(s) = item else {
                return None;
            };
            // SAFETY: reads the handle at one position; for a menu or a row
            // that does not exist it returns null.
            let sub = unsafe { GetSubMenu(at, i as i32) };
            (!sub.is_invalid())
                .then(|| find(sub, s.text(), s.items(), menu))
                .flatten()
        })
    }
    let (root, name, items, is_radio) = OWNERS.with_borrow(|owners| {
        let o = owners.iter().find(|o| o.hwnd == owner)?;
        Some(match &o.context {
            Some((m, name)) => (
                HMENU(m.hpopupmenu() as _),
                name.clone(),
                m.items(),
                o.is_radio,
            ),
            // SAFETY: `owner` is a live window: it is handling a message.
            None => (
                unsafe { GetMenu(owner) },
                String::new(),
                o.bar.items(),
                o.is_radio,
            ),
        })
    })?;
    let (name, items) = find(root, name, items, menu)?;
    Some(Source {
        menu,
        name,
        items,
        is_radio,
    })
}

/// The menu shown by `hwnd`, or `None` if it is not an open popup menu.
fn menu_of(hwnd: HWND) -> Option<isize> {
    let mut class = [0u16; 16];
    // SAFETY: the call only writes into `class`, whose length it is given; a
    // handle that names no window makes it return 0.
    let len = unsafe { GetClassNameW(hwnd, &mut class) };
    if !class[..len.max(0) as usize]
        .iter()
        .copied()
        .eq("#32768".encode_utf16())
    {
        return None;
    }
    // SAFETY: MN_GETHMENU has no arguments and returns the menu's handle, or
    // 0. The class was checked, so the message has this meaning.
    let menu = unsafe { SendMessageW(hwnd, MN_GETHMENU, None, None) }.0;
    (menu != 0).then_some(menu)
}

/// The tree of `source` as the popup `hwnd` shows it now.
fn read(hwnd: HWND, source: &Source) -> TreeUpdate {
    let menu = HMENU(source.menu as _);
    let mut origin = POINT::default();
    // SAFETY: the call only writes into `origin`; it fails for a dead window.
    let placed = unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool();
    let mut highlighted = None;
    let mut rows = Vec::with_capacity(source.items.len());
    for (i, item) in source.items.iter().enumerate() {
        let (text, enabled, kind) = match item {
            MenuItemKind::MenuItem(m) => (m.text(), m.is_enabled(), Kind::Action),
            MenuItemKind::Icon(m) => (m.text(), m.is_enabled(), Kind::Action),
            MenuItemKind::Submenu(m) => (m.text(), m.is_enabled(), Kind::Submenu),
            MenuItemKind::Check(m) if (source.is_radio)(m.id()) => {
                (m.text(), m.is_enabled(), Kind::Radio(m.is_checked()))
            }
            MenuItemKind::Check(m) => (m.text(), m.is_enabled(), Kind::Check(m.is_checked())),
            // The demo's only predefined rows are separators.
            MenuItemKind::Predefined(_) => {
                rows.push(None);
                continue;
            }
        };
        // SAFETY: reads one row by position; for a menu or a row that does
        // not exist it returns -1, which is ruled out below.
        let state = unsafe { GetMenuState(menu, i as u32, MF_BYPOSITION) };
        if state != u32::MAX && state & MF_HILITE.0 != 0 {
            highlighted = Some(i);
        }
        let mut r = RECT::default();
        // SAFETY: the call only writes into `r`, and fails for a menu that is
        // not shown. No window: Windows finds the popup that shows `menu`.
        let shown = unsafe { GetMenuItemRect(None, menu, i as u32, &mut r) }.is_ok();
        rows.push(Some(Row {
            text,
            kind,
            enabled,
            bounds: (placed && shown).then(|| {
                Rect::new(
                    f64::from(r.left - origin.x),
                    f64::from(r.top - origin.y),
                    f64::from(r.right - origin.x),
                    f64::from(r.bottom - origin.y),
                )
            }),
        }));
    }
    tree(&source.name, &rows, highlighted)
}

/// The menu loop of `owner` is idle with `hwnd` open: give the popup its
/// provider, or tell the one it has which row is highlighted now.
fn idle(owner: HWND, hwnd: HWND) {
    let found = menu_of(hwnd);
    trace(format_args!("idle popup={:?} menu={found:x?}", hwnd.0));
    let Some(menu) = found else { return };
    let known = POPUP.with_borrow(|p| {
        p.as_ref()
            .filter(|p| p.hwnd == hwnd && p.source.menu == menu)
            .map(|p| p.source.clone())
    });
    if let Some(source) = known {
        let update = read(hwnd, &source);
        let events = POPUP.with_borrow_mut(|p| p.as_mut()?.adapter.update_if_active(|| update));
        trace(format_args!("update active={}", events.is_some()));
        if let Some(events) = events {
            events.raise();
        }
        return;
    }
    close();
    let found = source(owner, menu);
    trace(format_args!("source={:?}", found.as_ref().map(|s| &s.name)));
    let Some(source) = found else {
        return;
    };
    // The open menu has the keyboard, so its window counts as focused.
    let adapter = Adapter::new(hwnd, true, NoActions);
    POPUP.set(Some(Popup {
        hwnd,
        owner,
        source,
        adapter,
    }));
    // SAFETY: `menu_of` just found `hwnd` alive, and a menu loop's popups
    // belong to the thread of the loop, this one. `popup_proc` has the
    // signature Windows calls, uses no reference data, and removes itself
    // when the window is destroyed.
    let hooked = unsafe { SetWindowSubclass(hwnd, Some(popup_proc), SUBCLASS, 0) }.as_bool();
    trace(format_args!("popup subclassed={hooked}"));
    if !hooked {
        drop(POPUP.take());
    }
}

/// Take the provider off the popup that has it.
fn close() {
    let Some(popup) = POPUP.take() else { return };
    // SAFETY: the pair `idle` installed. `popup_proc` closes the popup at
    // WM_NCDESTROY, so the window is still alive here.
    unsafe {
        let _ = RemoveWindowSubclass(popup.hwnd, Some(popup_proc), SUBCLASS);
    }
}

/// Subclass procedure of a window with menus.
///
/// # Safety
/// Only for `SetWindowSubclass`: Windows calls it on the window's thread with
/// the arguments of a message.
unsafe extern "system" fn owner_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_GETOBJECT && POPUP.with_borrow(|p| p.is_some()) {
        trace(format_args!("owner getobject {}", lparam.0 as i32));
    }
    if msg == WM_ENTERIDLE && wparam.0 == MSGF_MENU as usize {
        idle(hwnd, HWND(lparam.0 as _));
    }
    // SAFETY: the unchanged arguments of the message this procedure is
    // handling, on the thread it was called on.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Subclass procedure of an open popup menu.
///
/// # Safety
/// As for [`owner_proc`].
unsafe extern "system" fn popup_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_GETOBJECT {
        trace(format_args!("popup getobject {}", lparam.0 as i32));
    }
    // The object id is 32 bits; senders differ in how they extend it.
    if msg == WM_GETOBJECT && lparam.0 as i32 == UiaRootObjectId {
        let source = POPUP.with_borrow(|p| {
            let p = p.as_ref().filter(|p| p.hwnd == hwnd)?;
            Some(p.source.clone())
        });
        if let Some(source) = source {
            let mut initial = Initial(Some(read(hwnd, &source)));
            let answer = POPUP.with_borrow_mut(|p| {
                let adapter = &mut p.as_mut()?.adapter;
                adapter.handle_wm_getobject(wparam, lparam, &mut initial)
            });
            // Converted after the borrow: UI Automation can ask again.
            if let Some(answer) = answer {
                let answer: LRESULT = answer.into();
                trace(format_args!("answered {}", answer.0));
                return answer;
            }
        }
    } else if msg == WM_NCDESTROY {
        close();
    }
    // SAFETY: as in `owner_proc`.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
