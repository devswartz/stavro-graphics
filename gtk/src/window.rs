//! The application window: a header bar (previous and next card, the card
//! dropdown, undo and redo, zoom, the primary menu), a toolbar row with the
//! pen settings, and the drawing area. Every control is a `win.` action
//! named after its `commands::CATALOG` id (`navigate.gallery` is
//! `win.navigate-gallery`), so a button, a menu item and a shortcut run the
//! same command; check and radio entries are boolean-state actions whose
//! state and enabled flag come from `ChartArea::command_state`.
//!
//! Shortcuts. GTK runs application accelerators in the window's *capture*
//! phase, before the focused widget sees the key. Catalog shortcuts with
//! Ctrl are registered with `set_accels_for_action`; while the area's text
//! card has focus, every accelerator the area says it takes
//! (`ChartArea::takes_shortcut`: Ctrl+Z, Ctrl+Shift+Z, Ctrl+Y, …) is
//! withdrawn so the text gets it, and restored when the text loses focus.
//! Plain-key shortcuts (g, p, 1…4, s, +, …) are the area's own keys: the
//! area handles them while it has keyboard focus, and the menu only
//! displays them. A key typed while a toolbar control has focus therefore
//! never reaches the area.

use crate::area::StavroArea;
use gtk::prelude::*;
use gtk::{gio, glib};
use stavro_graphics_chart::commands::{
    Card, Command, CommandInfo, Group, Kind, Shortcut, ALTERNATE_SHORTCUTS, CATALOG,
};
use stavro_graphics_chart::ink::{Tool, PALETTE, WIDTHS};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

pub const TITLE: &str = "Stavro Graphics M0";

/// The cards the dropdown offers, in order.
pub const CARDS: [Card; 8] = [
    Card::Chart,
    Card::Gallery,
    Card::Board,
    Card::Desk,
    Card::Book,
    Card::Text,
    Card::Page,
    Card::Document,
];

/// The widgets a window holds that the smoke run drives.
#[derive(Clone)]
pub struct Built {
    pub window: gtk::ApplicationWindow,
    pub area: StavroArea,
    pub previous: gtk::Button,
    pub next: gtk::Button,
    pub cards: gtk::DropDown,
    pub zoom_out: gtk::Button,
    pub zoom_label: gtk::Label,
    pub zoom_in: gtk::Button,
    pub actual: gtk::Button,
    pub undo: gtk::Button,
    pub redo: gtk::Button,
    pub menu: gtk::MenuButton,
    pub tools: Vec<gtk::ToggleButton>,
    pub colours: Vec<gtk::ToggleButton>,
    pub width: gtk::DropDown,
    pub smoothing: gtk::ToggleButton,
    pub clear: gtk::Button,
}

thread_local! {
    static WINDOWS: RefCell<Vec<Built>> = const { RefCell::new(Vec::new()) };
}

/// Open windows (built and not yet closed).
pub fn windows() -> Vec<Built> {
    WINDOWS.with(|w| w.borrow().clone())
}

/// The built-in light theme's frame for a header-bar window on an X server
/// without a compositor (`window.solid-csd`), drawn with border and outline
/// nodes instead of two window-sized inset box shadows.
///
/// The theme paints the frame's 4 px padding ring as
/// `inset 0 0 0 4px #cdc7c2, inset 0 0 0 3px white` (plus a 1 px highlight
/// that is white on white). GSK draws an inset shadow as a quad over the whole
/// window, so every frame that damages the drawing area shaded every damaged
/// pixel twice more under the opaque area (on a software GL such as
/// llvmpipe, fragment shading is most of GSK's time). Here the white ring is the window's outline
/// (offset into the padding) and the inner 1 px ring is the content box's
/// border (with a -1 px margin, as the theme's header bar has), so the pixels
/// and the layout are unchanged.
///
/// The window's own background fill is dropped too: the header bar, the
/// toolbar (`.toolbar` has the same `#f6f5f4` background) and the opaque
/// drawing area cover every pixel inside the frame, so it was a third
/// window-sized pass under the area that nothing showed.
///
/// GTK takes the surface's opaque region from that fill, so without it the
/// host declares the area's own (`declare_opaque`).
///
/// Unfocused (`:backdrop`) windows keep the theme's box shadows; maximized,
/// tiled and fullscreen windows, other themes and the dark and
/// high-contrast variants keep all of the theme's own rules.
const SOLID_CSD_CSS: &str = "
window.solid-csd:not(:backdrop):not(.maximized):not(.fullscreen):not(.tiled):not(.tiled-top):not(.tiled-left):not(.tiled-right):not(.tiled-bottom) {
  box-shadow: none;
  outline: 3px solid white;
  outline-offset: -4px;
}
window.solid-csd:not(.maximized):not(.fullscreen):not(.tiled):not(.tiled-top):not(.tiled-left):not(.tiled-right):not(.tiled-bottom) > box.stavro-content {
  margin: 0 -1px -1px -1px;
  border-style: solid;
  border-color: #cdc7c2;
  border-width: 0 1px 1px 1px;
}
window.solid-csd:not(.maximized):not(.fullscreen):not(.tiled):not(.tiled-top):not(.tiled-left):not(.tiled-right):not(.tiled-bottom) {
  background: none;
}
";

/// True if `display` uses GTK's built-in light theme (`SOLID_CSD_CSS`'s colours).
fn builtin_light_theme(settings: &gtk::Settings) -> bool {
    let builtin = |n: &str| matches!(n, "Default" | "Adwaita");
    let env_ok = std::env::var("GTK_THEME").map_or(true, |t| builtin(&t));
    let name = settings.gtk_theme_name().unwrap_or_default();
    env_ok
        && (name.is_empty() || builtin(&name))
        && !settings.is_gtk_application_prefer_dark_theme()
}

thread_local! {
    /// `SOLID_CSD_CSS` is installed on the display.
    static SOLID_CSD: Cell<bool> = const { Cell::new(false) };
}

/// Tell GDK that the drawing area at `area` (logical surface coordinates) is
/// opaque, where `SOLID_CSD_CSS` dropped the window fill GTK would have
/// known it from.
///
/// Without an opaque region GSK clears the damage before it draws each
/// frame: one more pass over the whole area, under pixels the area then
/// covers. GTK resets the region whenever it allocates or restyles the
/// window, so the area calls this from every `snapshot`, which runs after
/// both and before GSK renders; an equal region costs nothing. Everywhere
/// else (a compositor, another theme, a maximized window) the theme's fill is
/// still there and GTK's own, larger region stands.
pub fn declare_opaque(window: &gtk::Window, area: (f64, f64, f64, f64)) {
    const KEEPS_FILL: [&str; 7] = [
        "maximized",
        "fullscreen",
        "tiled",
        "tiled-top",
        "tiled-left",
        "tiled-right",
        "tiled-bottom",
    ];
    if !SOLID_CSD.get()
        || !window.has_css_class("solid-csd")
        || KEEPS_FILL.iter().any(|c| window.has_css_class(c))
    {
        return;
    }
    let Some(surface) = window.surface() else {
        return;
    };
    let (x, y, w, h) = area;
    let (left, top) = (x.ceil() as i32, y.ceil() as i32);
    let (right, bottom) = ((x + w).floor() as i32, (y + h).floor() as i32);
    if right > left && bottom > top {
        let rect = gtk::cairo::RectangleInt::new(left, top, right - left, bottom - top);
        surface.set_opaque_region(Some(&gtk::cairo::Region::create_rectangle(&rect)));
    }
}

/// Install `SOLID_CSD_CSS` on `display` once, while its theme is the
/// built-in light one.
fn solid_csd_frame(display: &gtk::gdk::Display) {
    thread_local! {
        static INSTALLED: Cell<bool> = const { Cell::new(false) };
    }
    if INSTALLED.replace(true) {
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(SOLID_CSD_CSS);
    let settings = gtk::Settings::for_display(display);
    let display = display.clone();
    let sync = move |s: &gtk::Settings| {
        let want = builtin_light_theme(s);
        if want != SOLID_CSD.replace(want) {
            if want {
                gtk::style_context_add_provider_for_display(
                    &display,
                    &provider,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
            } else {
                gtk::style_context_remove_provider_for_display(&display, &provider);
            }
        }
    };
    sync(&settings);
    let sync = Rc::new(sync);
    for prop in ["gtk-theme-name", "gtk-application-prefer-dark-theme"] {
        let sync = sync.clone();
        settings.connect_notify_local(Some(prop), move |s, _| sync(s));
    }
}

/// `navigate.gallery` → `navigate-gallery` (GAction names have no dots).
pub fn action_name(id: &str) -> String {
    id.replace('.', "-")
}

pub fn detailed(id: &str) -> String {
    format!("win.{}", action_name(id))
}

fn info(c: Command) -> &'static CommandInfo {
    c.info()
        .expect("every command used by the window is in the catalog")
}

/// GTK accelerator syntax for a portable shortcut.
pub fn accel(s: &Shortcut) -> Option<String> {
    let mut ch = s.key.chars();
    let c = ch.next()?;
    let name = if ch.next().is_none() {
        match c {
            '[' => "bracketleft".to_owned(),
            ']' => "bracketright".to_owned(),
            '+' => "plus".to_owned(),
            '-' | '−' => "minus".to_owned(),
            '=' => "equal".to_owned(),
            '_' => "underscore".to_owned(),
            c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase().to_string(),
            _ => return None,
        }
    } else {
        s.key.to_owned()
    };
    let mut out = String::new();
    if s.modifiers.command {
        out += "<Control>";
    }
    if s.modifiers.shift {
        out += "<Shift>";
    }
    if s.modifiers.alt {
        out += "<Alt>";
    }
    out += &name;
    Some(out)
}

fn is_accelerator(s: &Shortcut) -> bool {
    s.modifiers.command || s.modifiers.alt
}

fn shortcut_label(s: &Shortcut) -> Option<String> {
    let a = accel(s)?;
    let (k, m) = gtk::accelerator_parse(&a)?;
    Some(gtk::accelerator_get_label(k, m).to_string())
}

fn tip(label: &str, c: Command) -> String {
    match info(c).shortcut.as_ref().and_then(shortcut_label) {
        Some(s) => format!("{label} ({s})"),
        None => label.to_owned(),
    }
}

/// Every accelerator (catalog Ctrl shortcuts and their alternates) by id.
fn accelerators() -> Vec<(&'static str, Shortcut)> {
    let mut v: Vec<(&str, Shortcut)> = CATALOG
        .iter()
        .filter_map(|c| c.shortcut.filter(is_accelerator).map(|s| (c.id, s)))
        .collect();
    v.extend(
        ALTERNATE_SHORTCUTS
            .iter()
            .filter(|(s, _)| is_accelerator(s))
            .map(|(s, id)| (*id, *s)),
    );
    v
}

/// Register accelerators, leaving out the shortcuts in `withdrawn`.
fn set_accels(app: &gtk::Application, withdrawn: &BTreeSet<String>) {
    let all = accelerators();
    let ids: BTreeSet<&str> = all.iter().map(|(id, _)| *id).collect();
    for id in ids {
        let list: Vec<String> = all
            .iter()
            .filter(|(i, _)| *i == id)
            .filter_map(|(_, s)| accel(s))
            .filter(|a| !withdrawn.contains(a))
            .collect();
        let refs: Vec<&str> = list.iter().map(String::as_str).collect();
        app.set_accels_for_action(&detailed(id), &refs);
    }
}

/// Register the application's accelerators (once, at startup).
pub fn install_accels(app: &gtk::Application) {
    set_accels(app, &BTreeSet::new());
    app.set_accels_for_action("app.new-window", &["<Control>n"]);
    app.set_accels_for_action("win.close", &["<Control>w"]);
    app.set_accels_for_action("app.quit", &["<Control>q"]);
}

/// The accelerators the focused area takes right now.
fn taken(area: &StavroArea) -> BTreeSet<String> {
    accelerators()
        .into_iter()
        .filter(|(_, s)| area.takes_shortcut(s.key, s.modifiers))
        .filter_map(|(_, s)| accel(&s))
        .collect()
}

pub fn primary_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let file = gio::Menu::new();
    file.append(Some("New Window"), Some("app.new-window"));
    file.append(Some("Close Window"), Some("win.close"));
    menu.append_section(None, &file);
    for group in [Group::Navigate, Group::View, Group::Pen, Group::Edit] {
        let sub = gio::Menu::new();
        for c in CATALOG.iter().filter(|c| c.group == group) {
            let item = gio::MenuItem::new(Some(c.label), Some(&detailed(c.id)));
            if let Some(a) = c.shortcut.as_ref().and_then(accel) {
                // Displayed; a plain key is the area's own (see above).
                item.set_attribute_value("accel", Some(&a.to_variant()));
            }
            sub.append_item(&item);
        }
        menu.append_submenu(Some(group.name()), &sub);
    }
    let quit = gio::Menu::new();
    quit.append(Some("Quit"), Some("app.quit"));
    menu.append_section(None, &quit);
    menu
}

fn labelled<W: IsA<gtk::Widget> + IsA<gtk::Accessible>>(w: &W, label: &str, tooltip: &str) {
    w.set_tooltip_text(Some(tooltip));
    w.update_property(&[gtk::accessible::Property::Label(label)]);
}

fn button(icon: &str, c: Command, label: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.set_action_name(Some(&detailed(info(c).id)));
    labelled(&b, label, &tip(label, c));
    b
}

fn toggle(c: Command, label: &str) -> gtk::ToggleButton {
    let b = gtk::ToggleButton::new();
    b.set_action_name(Some(&detailed(info(c).id)));
    labelled(&b, label, &tip(label, c));
    b
}

fn swatch(rgba: [u8; 4]) -> gtk::DrawingArea {
    let d = gtk::DrawingArea::new();
    d.set_content_width(16);
    d.set_content_height(16);
    d.set_draw_func(move |_, cr, w, h| {
        let [r, g, b, a] = rgba.map(|v| f64::from(v) / 255.);
        cr.set_source_rgba(r, g, b, a);
        cr.rectangle(0., 0., f64::from(w), f64::from(h));
        let _ = cr.fill();
    });
    d
}

fn tool_icon(t: Tool) -> &'static str {
    match t {
        Tool::Select => "edit-select-symbolic",
        Tool::Pen => "document-edit-symbolic",
        Tool::Highlighter => "format-text-highlight-symbolic",
        Tool::Eraser => "edit-clear-symbolic",
    }
}

/// Build one window with its own drawing area.
pub fn build(app: &gtk::Application) -> Result<Built, String> {
    let area = StavroArea::new()?;
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(TITLE)
        .default_width(1000)
        .default_height(720)
        .build();
    solid_csd_frame(&WidgetExt::display(&window));

    // One action per catalog entry.
    let syncing = Rc::new(Cell::new(false));
    let run = {
        let area = area.downgrade();
        let syncing = syncing.clone();
        move |c: Command| {
            if syncing.get() {
                return;
            }
            if let Some(a) = area.upgrade() {
                a.command(c);
            }
        }
    };
    for c in CATALOG {
        let name = action_name(c.id);
        let a = match c.kind {
            Kind::Action => gio::SimpleAction::new(&name, None),
            Kind::Radio | Kind::Check => {
                gio::SimpleAction::new_stateful(&name, None, &false.to_variant())
            }
        };
        let run = run.clone();
        let command = c.command;
        a.connect_activate(move |_, _| run(command));
        window.add_action(&a);
    }
    let close = gio::SimpleAction::new("close", None);
    close.connect_activate(glib::clone!(
        #[weak]
        window,
        move |_, _| window.close()
    ));
    window.add_action(&close);

    // Header bar.
    let header = gtk::HeaderBar::new();
    let previous = button("go-previous-symbolic", Command::Previous, "Previous card");
    let next = button("go-next-symbolic", Command::Next, "Next card");
    let card_names: Vec<&str> = CARDS
        .iter()
        .map(|c| info(Command::Show(*c)).label)
        .collect();
    let cards = gtk::DropDown::from_strings(&card_names);
    labelled(&cards, "Card", "Card");
    {
        let syncing = syncing.clone();
        let run = run.clone();
        cards.connect_selected_notify(move |d| {
            if syncing.get() {
                return;
            }
            if let Some(c) = CARDS.get(d.selected() as usize) {
                run(Command::Show(*c));
            }
        });
    }
    let nav = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    nav.add_css_class("linked");
    nav.append(&previous);
    nav.append(&next);
    header.pack_start(&nav);
    header.pack_start(&cards);

    let menu = gtk::MenuButton::new();
    menu.set_icon_name("open-menu-symbolic");
    // The menu model, and the popover GTK builds from it (most of the
    // window's widget time), are made when the menu first opens.
    menu.set_create_popup_func(|m| m.set_menu_model(Some(&primary_menu())));
    menu.set_primary(true);
    labelled(&menu, "Main menu", "Main menu (F10)");
    header.pack_end(&menu);

    let zoom_out = button("zoom-out-symbolic", Command::ZoomOut, "Zoom out");
    let zoom_label = gtk::Label::new(Some("100%"));
    zoom_label.set_width_chars(5);
    labelled(&zoom_label, "Zoom level", "Zoom level");
    let zoom_in = button("zoom-in-symbolic", Command::ZoomIn, "Zoom in");
    let actual = button("zoom-original-symbolic", Command::ZoomActual, "Actual size");
    let zoom = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    zoom.add_css_class("linked");
    zoom.append(&zoom_out);
    zoom.append(&zoom_label);
    zoom.append(&zoom_in);
    zoom.append(&actual);
    header.pack_end(&zoom);

    let undo = button("edit-undo-symbolic", Command::Undo, "Undo");
    let redo = button("edit-redo-symbolic", Command::Redo, "Redo");
    let edit = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    edit.add_css_class("linked");
    edit.append(&undo);
    edit.append(&redo);
    header.pack_end(&edit);
    window.set_titlebar(Some(&header));

    // Pen toolbar.
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("toolbar");
    bar.set_accessible_role(gtk::AccessibleRole::Toolbar);
    bar.update_property(&[gtk::accessible::Property::Label("Pen settings")]);
    let mut tools = Vec::new();
    let tool_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tool_box.add_css_class("linked");
    for t in Tool::ALL {
        let c = Command::Tool(t);
        let b = toggle(c, info(c).label);
        b.set_icon_name(tool_icon(t));
        tool_box.append(&b);
        tools.push(b);
    }
    bar.append(&tool_box);
    let mut colours = Vec::new();
    let colour_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    colour_box.add_css_class("linked");
    for (i, rgba) in PALETTE.into_iter().enumerate() {
        let c = Command::Color(i);
        let b = toggle(c, &format!("{} pen", info(c).label));
        b.set_child(Some(&swatch(rgba)));
        colour_box.append(&b);
        colours.push(b);
    }
    bar.append(&colour_box);
    let width_names: Vec<String> = (0..WIDTHS.len())
        .map(|i| format!("{} ({} pt)", info(Command::Width(i)).label, WIDTHS[i]))
        .collect();
    let width_refs: Vec<&str> = width_names.iter().map(String::as_str).collect();
    let width = gtk::DropDown::from_strings(&width_refs);
    labelled(&width, "Pen width", "Pen width ([ and ])");
    {
        let syncing = syncing.clone();
        let run = run.clone();
        width.connect_selected_notify(move |d| {
            if syncing.get() {
                return;
            }
            let i = d.selected() as usize;
            if i < WIDTHS.len() {
                run(Command::Width(i));
            }
        });
    }
    bar.append(&width);
    let smoothing = toggle(Command::Smoothing, "Smoothing");
    smoothing.set_label("Smoothing");
    bar.append(&smoothing);
    let clear = button("edit-delete-symbolic", Command::Clear, "Clear ink");
    bar.append(&clear);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.add_css_class("stavro-content");
    content.append(&bar);
    content.append(&area);
    window.set_child(Some(&content));

    let built = Built {
        window: window.clone(),
        area: area.clone(),
        previous,
        next,
        cards,
        zoom_out,
        zoom_label,
        zoom_in,
        actual,
        undo,
        redo,
        menu,
        tools,
        colours,
        width,
        smoothing,
        clear,
    };

    // Keep the controls and accelerators in step with the area.
    let withdrawn = Rc::new(RefCell::new(BTreeSet::<String>::new()));
    {
        let weak = window.downgrade();
        let syncing = syncing.clone();
        let app = app.downgrade();
        area.connect_local("changed", false, move |_| {
            let (Some(window), Some(app)) = (weak.upgrade(), app.upgrade()) else {
                return None;
            };
            let b = WINDOWS.with(|w| w.borrow().iter().find(|b| b.window == window).cloned())?;
            syncing.set(true);
            sync(&b);
            syncing.set(false);
            let now = taken(&b.area);
            if *withdrawn.borrow() != now {
                set_accels(&app, &now);
                withdrawn.replace(now);
            }
            None
        });
    }
    syncing.set(true);
    sync(&built);
    syncing.set(false);

    WINDOWS.with(|w| w.borrow_mut().push(built.clone()));
    window.connect_close_request(|w| {
        WINDOWS.with(|ws| ws.borrow_mut().retain(|b| &b.window != w));
        glib::Propagation::Proceed
    });
    area.grab_focus();
    Ok(built)
}

/// Copy the area's command states and controls onto the actions and
/// widgets (only what differs).
pub fn sync(b: &Built) {
    let w = &b.window;
    for c in CATALOG {
        let Some(state) = b.area.command_state(c.command) else {
            return;
        };
        let Some(a) = w
            .lookup_action(&action_name(c.id))
            .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
        else {
            continue;
        };
        if a.is_enabled() != state.enabled {
            a.set_enabled(state.enabled);
        }
        if c.kind != Kind::Action {
            let v = state.checked.to_variant();
            if a.state().as_ref() != Some(&v) {
                a.set_state(&v);
            }
        }
    }
    let Some(s) = b.area.controls() else { return };
    let pos = CARDS.iter().position(|c| *c == s.card).unwrap_or(0) as u32;
    if b.cards.selected() != pos {
        b.cards.set_selected(pos);
    }
    if let Some(i) = s.width {
        if b.width.selected() != i as u32 {
            b.width.set_selected(i as u32);
        }
    }
    let pct = format!("{:.0}%", s.zoom_percent);
    if b.zoom_label.text() != pct {
        b.zoom_label.set_text(&pct);
    }
}
