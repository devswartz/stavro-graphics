//! Provisional command table (replaced by `stavro_graphics_demo::commands`
//! when the shared core lands): one row per command with its label, menu
//! group, shortcut and kind, from which the menus, toolbar and accelerators
//! are built.

use stavro_graphics_demo::ink::Tool;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Card {
    Chart,
    Gallery,
    Board,
    Desk,
    Book,
    Text,
    Page,
    Document,
}

impl Card {
    pub const ALL: [Card; 8] = [
        Card::Chart,
        Card::Gallery,
        Card::Board,
        Card::Desk,
        Card::Book,
        Card::Text,
        Card::Page,
        Card::Document,
    ];
    pub fn id(self) -> &'static str {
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
    pub fn label(self) -> &'static str {
        match self {
            Card::Chart => "Chart (M0)",
            Card::Gallery => "Path gallery (M4)",
            Card::Board => "Image board (M5)",
            Card::Desk => "Nested desk (M6)",
            Card::Book => "Book (M7)",
            Card::Text => "Rich text (M8)",
            Card::Page => "Print page (M9)",
            Card::Document => "100-page document (M10)",
        }
    }
    /// The view's own key for the card.
    pub fn key(self) -> &'static str {
        match self {
            Card::Chart => "0",
            Card::Gallery => "g",
            Card::Board => "j",
            Card::Desk => "d",
            Card::Book => "k",
            Card::Text => "8",
            Card::Page => "9",
            Card::Document => "7",
        }
    }
    pub fn parse(s: &str) -> Option<Card> {
        Card::ALL.into_iter().find(|c| c.id() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Card(Card),
    Back,
    Forward,
    ZoomIn,
    ZoomOut,
    ActualSize,
    PrintPreview,
    Tool(Tool),
    Colour(usize),
    Width(f64),
    Smoothing,
    Undo,
    Redo,
    Clear,
}

impl Command {
    /// The `win.` action and its target (a string for radio actions).
    pub fn action(self) -> (&'static str, Option<String>) {
        match self {
            Command::Card(c) => ("card", Some(c.id().to_owned())),
            Command::Back => ("back", None),
            Command::Forward => ("forward", None),
            Command::ZoomIn => ("zoom-in", None),
            Command::ZoomOut => ("zoom-out", None),
            Command::ActualSize => ("actual-size", None),
            Command::PrintPreview => ("print-preview", None),
            Command::Tool(t) => ("tool", Some(tool_id(t).to_owned())),
            Command::Colour(i) => ("colour", Some(i.to_string())),
            Command::Width(w) => ("width", Some(format!("{w}"))),
            Command::Smoothing => ("smoothing", None),
            Command::Undo => ("undo", None),
            Command::Redo => ("redo", None),
            Command::Clear => ("clear", None),
        }
    }
}

pub const TOOLS: [Tool; 4] = [Tool::Select, Tool::Pen, Tool::Highlighter, Tool::Eraser];

pub fn tool_id(t: Tool) -> &'static str {
    match t {
        Tool::Select => "select",
        Tool::Pen => "pen",
        Tool::Highlighter => "highlighter",
        Tool::Eraser => "eraser",
    }
}

pub fn tool_label(t: Tool) -> &'static str {
    match t {
        Tool::Select => "Select",
        Tool::Pen => "Pen",
        Tool::Highlighter => "Highlighter",
        Tool::Eraser => "Eraser",
    }
}

pub fn parse_tool(s: &str) -> Option<Tool> {
    TOOLS.into_iter().find(|t| tool_id(*t) == s)
}

pub const COLOUR_NAMES: [&str; 4] = ["Red", "Blue", "Ink", "Green"];

/// One catalog row: the command, its menu label and group, and its shortcut
/// in GTK accelerator syntax. A shortcut without a modifier is the area's
/// own key: it works while the area has focus and is only displayed in the
/// menu (see `window.rs`, "Shortcuts").
pub struct Entry {
    pub command: Command,
    pub label: String,
    pub group: &'static str,
    pub shortcut: Option<&'static str>,
}

pub fn catalog() -> Vec<Entry> {
    let mut v = Vec::new();
    let mut add = |command, label: String, group, shortcut| {
        v.push(Entry {
            command,
            label,
            group,
            shortcut,
        })
    };
    for c in Card::ALL {
        add(Command::Card(c), c.label().to_owned(), "Go", Some(card_accel(c)));
    }
    add(Command::Back, "Back".into(), "Go", Some("<Alt>Left"));
    add(Command::Forward, "Forward".into(), "Go", Some("<Alt>Right"));
    add(Command::ZoomIn, "Zoom In".into(), "View", Some("<Control>plus"));
    add(Command::ZoomOut, "Zoom Out".into(), "View", Some("<Control>minus"));
    add(Command::ActualSize, "Actual Size".into(), "View", Some("<Control>0"));
    add(Command::PrintPreview, "Print Preview".into(), "View", Some("<Control>p"));
    let tool_keys = ["v", "p", "h", "e"];
    for (t, k) in TOOLS.into_iter().zip(tool_keys) {
        add(Command::Tool(t), tool_label(t).to_owned(), "Pen", Some(k));
    }
    let colour_keys = ["1", "2", "3", "4"];
    for (i, k) in colour_keys.into_iter().enumerate() {
        add(Command::Colour(i), format!("Colour {}", COLOUR_NAMES[i]), "Pen", Some(k));
    }
    for w in stavro_graphics_demo::ink::WIDTHS {
        add(Command::Width(w), format!("Width {w} pt"), "Pen", None);
    }
    add(Command::Smoothing, "Smoothing".into(), "Pen", Some("s"));
    add(Command::Undo, "Undo".into(), "Edit", Some("<Control>z"));
    add(Command::Redo, "Redo".into(), "Edit", Some("<Control><Shift>z"));
    add(Command::Clear, "Clear Ink".into(), "Edit", None);
    v
}

fn card_accel(c: Card) -> &'static str {
    match c {
        Card::Chart => "0",
        Card::Gallery => "g",
        Card::Board => "j",
        Card::Desk => "d",
        Card::Book => "k",
        Card::Text => "8",
        Card::Page => "9",
        Card::Document => "7",
    }
}
