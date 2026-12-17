//! The shell's menu table: the window commands of the File menu plus every
//! entry of the shared catalog ([CATALOG]), in the order the menus show
//! them. The native menus (opt-in `native-menu`), the context menu, the
//! accelerator lookup and the smoke test read this one table, so a menu
//! item and its shortcut cannot drift apart: a catalog item runs
//! [DrawingArea::command], the same code as its key.

// Labels, titles and the context menu feed the native menus (Windows).
#![cfg_attr(not(all(windows, feature = "native-menu")), allow(dead_code))]

use stavro_graphics::Modifiers;
use stavro_graphics_demo::area::DrawingArea;
use stavro_graphics_demo::commands::{CommandInfo, Group, Kind, Shortcut, CATALOG};

/// A command only the window (not the area) can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowCommand {
    NewWindow,
    CloseWindow,
    ExportPdf,
    Exit,
}

/// One window command and its File menu row.
pub struct WindowItem {
    pub id: &'static str,
    pub label: &'static str,
    /// Ctrl + this key (None: no shortcut).
    pub key: Option<&'static str>,
    pub command: WindowCommand,
}

pub static FILE: &[WindowItem] = &[
    WindowItem {
        id: "file.new-window",
        label: "New Window",
        key: Some("n"),
        command: WindowCommand::NewWindow,
    },
    WindowItem {
        id: "file.close",
        label: "Close Window",
        key: Some("w"),
        command: WindowCommand::CloseWindow,
    },
    WindowItem {
        id: "file.export-pdf",
        label: "Export PDF...",
        key: Some("e"),
        command: WindowCommand::ExportPdf,
    },
    WindowItem {
        id: "file.exit",
        label: "Exit",
        key: None,
        command: WindowCommand::Exit,
    },
];

/// A menu row: a window command or a catalog command.
#[derive(Clone, Copy)]
pub enum Item {
    Window(&'static WindowItem),
    Catalog(&'static CommandInfo),
}

impl Item {
    pub fn id(self) -> &'static str {
        match self {
            Item::Window(w) => w.id,
            Item::Catalog(c) => c.id,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Item::Window(w) => w.label,
            Item::Catalog(c) => c.label,
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Item::Window(_) => Kind::Action,
            Item::Catalog(c) => c.kind,
        }
    }

    /// The shortcut a menu shows next to the label (`Ctrl+N`, `G`, `+`).
    pub fn shortcut_text(self) -> Option<String> {
        match self {
            Item::Window(w) => w.key.map(|k| format!("Ctrl+{}", k.to_ascii_uppercase())),
            Item::Catalog(c) => c.shortcut.map(shortcut_text),
        }
    }

    /// Whether the row can run and whether it is checked, for `area`.
    pub fn state(self, area: &DrawingArea) -> (bool, bool) {
        match self {
            Item::Window(_) => (true, false),
            Item::Catalog(c) => {
                let s = area.command_state(c.command);
                (s.enabled, s.checked)
            }
        }
    }
}

pub fn shortcut_text(s: Shortcut) -> String {
    let mut t = String::new();
    if s.modifiers.command {
        t.push_str("Ctrl+");
    }
    if s.modifiers.alt {
        t.push_str("Alt+");
    }
    if s.modifiers.shift {
        t.push_str("Shift+");
    }
    t.push_str(&s.key.to_ascii_uppercase());
    t
}

/// The menus in menu-bar order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    File,
    Catalog(Group),
}

pub const MENUS: [Menu; 5] = [
    Menu::File,
    Menu::Catalog(Group::Edit),
    Menu::Catalog(Group::View),
    Menu::Catalog(Group::Navigate),
    Menu::Catalog(Group::Pen),
];

impl Menu {
    /// Title with its Alt mnemonic.
    pub fn title(self) -> &'static str {
        match self {
            Menu::File => "&File",
            Menu::Catalog(Group::Edit) => "&Edit",
            Menu::Catalog(Group::View) => "&View",
            Menu::Catalog(Group::Navigate) => "&Navigate",
            Menu::Catalog(Group::Pen) => "&Pen",
        }
    }

    /// The rows of this menu; `true` marks a separator before the row.
    pub fn items(self) -> Vec<(bool, Item)> {
        match self {
            Menu::File => FILE
                .iter()
                .map(|w| (w.command == WindowCommand::Exit, Item::Window(w)))
                .collect(),
            Menu::Catalog(g) => {
                let mut out = Vec::new();
                let mut last: Option<&CommandInfo> = None;
                for c in CATALOG.iter().filter(|c| c.group == g) {
                    let sep = last.is_some_and(|l| family(l) != family(c));
                    out.push((sep, Item::Catalog(c)));
                    last = Some(c);
                }
                out
            }
        }
    }
}

/// Rows of one family sit together; a separator goes between families
/// (tools, colours, widths; actions and toggles).
fn family(c: &CommandInfo) -> (Kind, &str) {
    // Radio ids with a dash share the stem before it (`pen.color-red`); the
    // rest of a menu's radios (the pen tools, the cards) are one set.
    let stem = match c.kind {
        Kind::Radio => c.id.rsplit_once('-').map_or("", |(s, _)| s),
        _ => "",
    };
    (c.kind, stem)
}

/// Every menu row with its id.
pub fn all_items() -> impl Iterator<Item = Item> {
    MENUS
        .into_iter()
        .flat_map(|m| m.items().into_iter().map(|(_, i)| i))
}

pub fn find(id: &str) -> Option<Item> {
    all_items().find(|i| i.id() == id)
}

/// The window command a key the area did not use asks for.
pub fn window_shortcut(key: &str, m: Modifiers) -> Option<WindowCommand> {
    if !m.command || m.alt || m.shift {
        return None;
    }
    FILE.iter()
        .find(|w| w.key.is_some_and(|k| k.eq_ignore_ascii_case(key)))
        .map(|w| w.command)
}

/// The rows of the right-click menu (catalog ids).
pub const CONTEXT: &[&str] = &[
    "view.zoom-in",
    "view.zoom-out",
    "view.zoom-actual",
    "",
    "pen.select",
    "pen.pen",
    "pen.highlighter",
    "pen.eraser",
    "",
    "edit.undo",
    "edit.redo",
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_catalog_command_has_a_menu_row() {
        let ids: Vec<_> = all_items().map(|i| i.id()).collect();
        let unique: HashSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len());
        for c in CATALOG {
            assert!(ids.contains(&c.id), "{}", c.id);
        }
        for id in CONTEXT.iter().filter(|i| !i.is_empty()) {
            assert!(find(id).is_some(), "{id}");
        }
    }

    #[test]
    fn window_shortcuts_need_ctrl_alone() {
        let ctrl = Modifiers {
            command: true,
            ..Modifiers::NONE
        };
        assert_eq!(window_shortcut("n", ctrl), Some(WindowCommand::NewWindow));
        assert_eq!(window_shortcut("W", ctrl), Some(WindowCommand::CloseWindow));
        assert_eq!(window_shortcut("n", Modifiers::NONE), None);
        assert_eq!(window_shortcut("z", ctrl), None, "undo is the area's");
        for c in CATALOG {
            if let Some(s) = c.shortcut {
                assert_eq!(
                    window_shortcut(s.key, s.modifiers),
                    None,
                    "{} clashes",
                    c.id
                );
            }
        }
    }

    #[test]
    fn pen_menu_separates_tools_colours_and_widths() {
        let rows = Menu::Catalog(Group::Pen).items();
        let seps: Vec<_> = rows
            .iter()
            .filter(|(s, _)| *s)
            .map(|(_, i)| i.id())
            .collect();
        assert!(seps.contains(&"pen.color-red"), "{seps:?}");
        assert!(seps.contains(&"pen.width-thin"), "{seps:?}");
    }
}
