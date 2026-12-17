//! The demo's application commands (M11): one catalog every native host
//! turns into its own menus, toolbars and accelerators.
//!
//! A host builds its menus from [CATALOG] (ids, labels, groups, kinds and
//! shortcuts), runs a chosen entry with
//! [DrawingArea::command](crate::area::DrawingArea::command) and reads the
//! checked and enabled state back from
//! [DrawingArea::command_state](crate::area::DrawingArea::command_state).
//! A command and its shortcut give identical state and draw ops: the area
//! runs the same code for both (checked by `--integration-check`).
//!
//! Commands live in the application, not the library: the portable
//! [View](stavro_graphics::View) has no `on_command`.

use crate::ink::{Tool, PALETTE, WIDTHS};
use stavro_graphics::Modifiers;

/// A place in the chart the user can go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Card {
    /// The M0 chart page itself, at 100 %.
    Chart,
    /// M4 paths and gradients.
    Gallery,
    /// M5 images.
    Board,
    /// M6 nested views.
    Desk,
    /// M7 page curl.
    Book,
    /// M8 rich text.
    Text,
    /// M9 annotated page.
    Page,
    /// M10 100-page document (modal, opened and closed by its command).
    Document,
}

impl Card {
    /// The cards in page order (the order [Command::Next] walks), the
    /// document excluded.
    pub const PAGE_ORDER: [Card; 7] = [
        Card::Chart,
        Card::Gallery,
        Card::Board,
        Card::Desk,
        Card::Book,
        Card::Text,
        Card::Page,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Card::Chart => "chart",
            Card::Gallery => "gallery",
            Card::Board => "board",
            Card::Desk => "desk",
            Card::Book => "book",
            Card::Text => "text",
            Card::Page => "page",
            Card::Document => "document",
        }
    }
}

/// One thing a host's menu, toolbar or shortcut can ask the area to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    /// Ease to a card at 100 % (for [Card::Document]: open or close it).
    Show(Card),
    /// The next card in page order after the one in view.
    Next,
    /// The previous card in page order before the one in view.
    Previous,
    ZoomIn,
    ZoomOut,
    /// Back to the chart at 100 % (key `0`).
    ZoomActual,
    /// Toggle between 100 % and 125 % in place (key `Z`).
    Zoom125,
    /// Eased or immediate zoom and scroll (key `I`).
    Eased,
    /// Open or close the print preview (Ctrl/Cmd+P).
    PrintPreview,
    Tool(Tool),
    /// A pen colour, an index into [PALETTE].
    Color(usize),
    /// A width, an index into [WIDTHS].
    Width(usize),
    /// One width narrower (key `[`).
    Narrower,
    /// One width wider (key `]`).
    Wider,
    /// Toggle stroke smoothing (key `S`).
    Smoothing,
    /// Undo the last ink change, or the focused text's last edit.
    Undo,
    Redo,
    /// Remove every stroke (undoable).
    Clear,
}

/// Where a command sits in a host's menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Navigate,
    View,
    Pen,
    Edit,
}

impl Group {
    pub fn name(self) -> &'static str {
        match self {
            Group::Navigate => "Navigate",
            Group::View => "View",
            Group::Pen => "Pen",
            Group::Edit => "Edit",
        }
    }
}

/// How a host presents a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A plain menu item or button.
    Action,
    /// One of a set (tool, colour, width); `checked` marks the current one.
    Radio,
    /// An on/off item; `checked` is its state.
    Check,
}

/// A key and the modifiers held, in the portable key names the area's
/// [key](crate::area::DrawingArea::key) takes (`"z"`, `"+"`, `"["`).
/// `command` is Ctrl on Windows and Linux and Cmd on Apple platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub key: &'static str,
    pub modifiers: Modifiers,
}

const fn plain(key: &'static str) -> Option<Shortcut> {
    Some(Shortcut {
        key,
        modifiers: Modifiers::NONE,
    })
}

const fn cmd(key: &'static str, shift: bool) -> Option<Shortcut> {
    Some(Shortcut {
        key,
        modifiers: Modifiers {
            shift,
            alt: false,
            command: true,
        },
    })
}

/// One catalog entry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CommandInfo {
    /// Stable id (`"view.zoom-in"`), for host menu tables and tests.
    pub id: &'static str,
    /// Menu label in title case, without an ellipsis or accelerator.
    pub label: &'static str,
    pub group: Group,
    /// The key that runs the same command when the area has focus, if any.
    pub shortcut: Option<Shortcut>,
    pub kind: Kind,
    pub command: Command,
}

const fn entry(
    id: &'static str,
    label: &'static str,
    group: Group,
    shortcut: Option<Shortcut>,
    kind: Kind,
    command: Command,
) -> CommandInfo {
    CommandInfo {
        id,
        label,
        group,
        shortcut,
        kind,
        command,
    }
}

use Group::{Edit, Navigate, Pen, View};
use Kind::{Action, Check, Radio};

/// Every command, in menu order within each group.
pub static CATALOG: &[CommandInfo] = &[
    entry(
        "navigate.chart",
        "Chart",
        Navigate,
        None,
        Action,
        Command::Show(Card::Chart),
    ),
    entry(
        "navigate.gallery",
        "Paths Gallery",
        Navigate,
        plain("g"),
        Action,
        Command::Show(Card::Gallery),
    ),
    entry(
        "navigate.board",
        "Images Board",
        Navigate,
        plain("j"),
        Action,
        Command::Show(Card::Board),
    ),
    entry(
        "navigate.desk",
        "Nested Views Desk",
        Navigate,
        plain("d"),
        Action,
        Command::Show(Card::Desk),
    ),
    entry(
        "navigate.book",
        "Page Curl Book",
        Navigate,
        plain("k"),
        Action,
        Command::Show(Card::Book),
    ),
    entry(
        "navigate.text",
        "Rich Text",
        Navigate,
        plain("8"),
        Action,
        Command::Show(Card::Text),
    ),
    entry(
        "navigate.page",
        "Annotated Page",
        Navigate,
        plain("9"),
        Action,
        Command::Show(Card::Page),
    ),
    entry(
        "navigate.document",
        "100-Page Document",
        Navigate,
        plain("7"),
        Check,
        Command::Show(Card::Document),
    ),
    entry(
        "navigate.previous",
        "Previous Card",
        Navigate,
        cmd("[", false),
        Action,
        Command::Previous,
    ),
    entry(
        "navigate.next",
        "Next Card",
        Navigate,
        cmd("]", false),
        Action,
        Command::Next,
    ),
    entry(
        "view.zoom-in",
        "Zoom In",
        View,
        plain("+"),
        Action,
        Command::ZoomIn,
    ),
    entry(
        "view.zoom-out",
        "Zoom Out",
        View,
        plain("-"),
        Action,
        Command::ZoomOut,
    ),
    entry(
        "view.zoom-actual",
        "Actual Size",
        View,
        plain("0"),
        Action,
        Command::ZoomActual,
    ),
    entry(
        "view.zoom-125",
        "Zoom 125%",
        View,
        plain("z"),
        Check,
        Command::Zoom125,
    ),
    entry(
        "view.eased",
        "Smooth Zoom and Scroll",
        View,
        plain("i"),
        Check,
        Command::Eased,
    ),
    entry(
        "view.print-preview",
        "Print Preview",
        View,
        cmd("p", false),
        Check,
        Command::PrintPreview,
    ),
    entry(
        "pen.select",
        "Select",
        Pen,
        plain("v"),
        Radio,
        Command::Tool(Tool::Select),
    ),
    entry(
        "pen.pen",
        "Pen",
        Pen,
        plain("p"),
        Radio,
        Command::Tool(Tool::Pen),
    ),
    entry(
        "pen.highlighter",
        "Highlighter",
        Pen,
        plain("h"),
        Radio,
        Command::Tool(Tool::Highlighter),
    ),
    entry(
        "pen.eraser",
        "Eraser",
        Pen,
        plain("e"),
        Radio,
        Command::Tool(Tool::Eraser),
    ),
    entry(
        "pen.color-red",
        "Red",
        Pen,
        plain("1"),
        Radio,
        Command::Color(0),
    ),
    entry(
        "pen.color-blue",
        "Blue",
        Pen,
        plain("2"),
        Radio,
        Command::Color(1),
    ),
    entry(
        "pen.color-black",
        "Black",
        Pen,
        plain("3"),
        Radio,
        Command::Color(2),
    ),
    entry(
        "pen.color-green",
        "Green",
        Pen,
        plain("4"),
        Radio,
        Command::Color(3),
    ),
    entry(
        "pen.width-thin",
        "Thin",
        Pen,
        None,
        Radio,
        Command::Width(0),
    ),
    entry(
        "pen.width-medium",
        "Medium",
        Pen,
        None,
        Radio,
        Command::Width(1),
    ),
    entry(
        "pen.width-thick",
        "Thick",
        Pen,
        None,
        Radio,
        Command::Width(2),
    ),
    entry(
        "pen.narrower",
        "Narrower",
        Pen,
        plain("["),
        Action,
        Command::Narrower,
    ),
    entry(
        "pen.wider",
        "Wider",
        Pen,
        plain("]"),
        Action,
        Command::Wider,
    ),
    entry(
        "pen.smoothing",
        "Smoothing",
        Pen,
        plain("s"),
        Check,
        Command::Smoothing,
    ),
    entry(
        "edit.undo",
        "Undo",
        Edit,
        cmd("z", false),
        Action,
        Command::Undo,
    ),
    entry(
        "edit.redo",
        "Redo",
        Edit,
        cmd("z", true),
        Action,
        Command::Redo,
    ),
    entry(
        "edit.clear",
        "Clear Ink",
        Edit,
        None,
        Action,
        Command::Clear,
    ),
];

/// Further keys that run a catalog command (alternatives a host may also
/// bind; never shown as the primary shortcut).
pub static ALTERNATE_SHORTCUTS: &[(Shortcut, &str)] = &[
    (
        Shortcut {
            key: "=",
            modifiers: Modifiers::NONE,
        },
        "view.zoom-in",
    ),
    (
        Shortcut {
            key: "_",
            modifiers: Modifiers::NONE,
        },
        "view.zoom-out",
    ),
    (
        Shortcut {
            key: "y",
            modifiers: Modifiers {
                shift: false,
                alt: false,
                command: true,
            },
        },
        "edit.redo",
    ),
];

impl Command {
    /// The catalog entry of this command.
    pub fn info(self) -> Option<&'static CommandInfo> {
        CATALOG.iter().find(|c| c.command == self)
    }

    /// The command with catalog id `id`.
    pub fn from_id(id: &str) -> Option<Command> {
        CATALOG.iter().find(|c| c.id == id).map(|c| c.command)
    }

    pub fn id(self) -> Option<&'static str> {
        self.info().map(|c| c.id)
    }
}

/// The checked and enabled state of one command, for a host's menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CommandState {
    pub enabled: bool,
    /// For [Kind::Radio] and [Kind::Check]; false for actions.
    pub checked: bool,
}

/// True if `index` names a palette colour.
pub(crate) fn color(index: usize) -> Option<stavro_graphics::Rgba> {
    PALETTE.get(index).copied()
}

/// True if `index` names a width.
pub(crate) fn width(index: usize) -> Option<f64> {
    WIDTHS.get(index).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_commands_and_shortcuts_are_unique() {
        let ids: HashSet<_> = CATALOG.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), CATALOG.len());
        for c in CATALOG {
            assert_eq!(Command::from_id(c.id), Some(c.command));
            assert_eq!(c.command.id(), Some(c.id));
            assert!(c.id.starts_with(&c.group.name().to_ascii_lowercase()));
        }
        let keys: Vec<_> = CATALOG
            .iter()
            .filter_map(|c| c.shortcut)
            .chain(ALTERNATE_SHORTCUTS.iter().map(|(s, _)| *s))
            .map(|s| (s.key, s.modifiers))
            .collect();
        let unique: HashSet<_> = keys.iter().collect();
        assert_eq!(unique.len(), keys.len());
        for (_, id) in ALTERNATE_SHORTCUTS {
            assert!(Command::from_id(id).is_some());
        }
    }

    #[test]
    fn every_tool_colour_and_width_has_an_entry() {
        for t in Tool::ALL {
            assert!(Command::Tool(t).info().is_some());
        }
        for i in 0..PALETTE.len() {
            assert!(Command::Color(i).info().is_some());
            assert!(color(i).is_some());
        }
        for i in 0..WIDTHS.len() {
            assert!(Command::Width(i).info().is_some());
            assert!(width(i).is_some());
        }
        assert!(color(PALETTE.len()).is_none() && width(WIDTHS.len()).is_none());
        for card in Card::PAGE_ORDER.into_iter().chain([Card::Document]) {
            assert!(Command::Show(card).info().is_some(), "{card:?}");
        }
    }

    #[test]
    fn groups_are_contiguous_in_menu_order() {
        let mut seen = Vec::new();
        for c in CATALOG {
            if seen.last() != Some(&c.group) {
                assert!(!seen.contains(&c.group), "{:?} split", c.group);
                seen.push(c.group);
            }
        }
        assert_eq!(seen, [Navigate, View, Pen, Edit]);
    }
}
