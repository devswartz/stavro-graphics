//! The native Win32 menu bar and right-click menu (opt-in feature
//! `native-menu`): muda items built from the shell's menu table, attached
//! to the window through the `stavro-win-menu` edge crate (the only place
//! an HWND is handed to muda).
//!
//! Item ids are `<table id>@<window>` so an event names its window. The
//! shortcut text sits after a tab in the label, as Win32 menus show it;
//! the keys themselves are delivered by the window (the area first, then
//! the File shortcuts), so muda's accelerator table is not used.

use super::commands::{find, Item, CONTEXT, MENUS};
use muda::{CheckMenuItem, IsMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use stavro_graphics_demo::area::ChartArea;
use stavro_graphics_demo::commands::Kind;
use std::rc::Rc;
use winit::window::Window;

enum Row {
    Plain(MenuItem),
    Check(CheckMenuItem),
}

impl Row {
    fn sync(&self, enabled: bool, checked: bool) {
        match self {
            Row::Plain(m) => {
                if m.is_enabled() != enabled {
                    m.set_enabled(enabled);
                }
            }
            Row::Check(m) => {
                if m.is_enabled() != enabled {
                    m.set_enabled(enabled);
                }
                if m.is_checked() != checked {
                    m.set_checked(checked);
                }
            }
        }
    }
}

pub struct PaneMenu {
    /// Detaches the bar from the window when dropped (before the window).
    native: stavro_win_menu::NativeMenu,
    context: Menu,
    rows: Vec<(Item, Row)>,
}

fn row(item: Item, window: u64) -> Row {
    let id = MenuId::new(format!("{}@{window}", item.id()));
    let text = match item.shortcut_text() {
        Some(s) => format!("{}\t{s}", item.label()),
        None => item.label().to_owned(),
    };
    match item.kind() {
        Kind::Action => Row::Plain(MenuItem::with_id(id, text, true, None)),
        Kind::Check | Kind::Radio => {
            Row::Check(CheckMenuItem::with_id(id, text, true, false, None))
        }
    }
}

fn as_item(r: &Row) -> &dyn IsMenuItem {
    match r {
        Row::Plain(m) => m,
        Row::Check(m) => m,
    }
}

/// Split `"<id>@<window>"`.
pub fn parse(id: &MenuId) -> Option<(Item, u64)> {
    let (item, window) = id.0.rsplit_once('@')?;
    Some((find(item)?, window.parse().ok()?))
}

/// Whether the row `id` is one of a group (muda draws it as a check row).
fn is_radio(id: &MenuId) -> bool {
    parse(id).is_some_and(|(item, _)| item.kind() == Kind::Radio)
}

impl PaneMenu {
    pub fn attach(window: Rc<Window>, seq: u64) -> Result<Self, String> {
        let bar = Menu::new();
        let mut rows = Vec::new();
        for m in MENUS {
            let sub = Submenu::new(m.title(), true);
            for (sep, item) in m.items() {
                if sep {
                    sub.append(&PredefinedMenuItem::separator())
                        .map_err(|e| e.to_string())?;
                }
                let r = row(item, seq);
                sub.append(as_item(&r)).map_err(|e| e.to_string())?;
                rows.push((item, r));
            }
            bar.append(&sub).map_err(|e| e.to_string())?;
        }
        let context = Menu::new();
        for id in CONTEXT {
            if id.is_empty() {
                context
                    .append(&PredefinedMenuItem::separator())
                    .map_err(|e| e.to_string())?;
                continue;
            }
            let item = find(id).ok_or("context row")?;
            let r = row(item, seq);
            // The same id as the bar's row: one event path for both.
            context.append(as_item(&r)).map_err(|e| e.to_string())?;
            rows.push((item, r));
        }
        // `STAVRO_MENU_UIA=off` leaves open menus to Windows, so that
        // scripts/windows-uia.ps1 can compare with and without the provider.
        let off = std::env::var_os("STAVRO_MENU_UIA").is_some_and(|v| v == "off");
        let native = stavro_win_menu::attach(bar, window, (!off).then_some(is_radio as _))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            native,
            context,
            rows,
        })
    }

    /// Update every row's enabled and checked state from `area`.
    pub fn sync(&self, area: &ChartArea) {
        for (item, r) in &self.rows {
            let (enabled, checked) = item.state(area);
            r.sync(enabled, checked);
        }
    }

    /// Show the right-click menu at the cursor; the chosen row arrives as a
    /// menu event like the bar's.
    pub fn popup(&self) -> bool {
        self.native.popup(&self.context, "Context", None)
    }
}
