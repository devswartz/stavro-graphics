//! The application window: a header bar with navigation, zoom, undo/redo and
//! the primary menu, a toolbar row with the pen settings, and the drawing
//! area. Every control is a `win.` action from the catalog, so a button, a
//! menu item and a shortcut run the same command.
//!
//! Shortcuts. GTK runs the application's accelerators in the window's
//! *capture* phase, before the focused widget sees the key. Modifier
//! shortcuts (Ctrl+Z, Ctrl+P, Alt+Left, …) are registered with
//! `set_accels_for_action`, and are withdrawn while the area's text card has
//! focus for the keys that card edits with (Ctrl+Z, Ctrl+Shift+Z), so the
//! focused text takes them. Single-key shortcuts (g, p, 1…4, s, …) are the
//! area's own keys: the area handles them while it has keyboard focus, and
//! the menu only displays them. A key typed while a toolbar control has
//! focus therefore never reaches the area.

use crate::area::StavroArea;
use crate::catalog::{self, parse_tool, tool_id, Card, Command, Entry, COLOUR_NAMES, TOOLS};
use crate::core::ControlState;
use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const TITLE: &str = "Stavro Graphics M0";

/// The widgets a window holds that the smoke run drives.
#[derive(Clone)]
pub struct Built {
    pub window: gtk::ApplicationWindow,
    pub area: StavroArea,
    pub back: gtk::Button,
    pub forward: gtk::Button,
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

/// Open windows (built and not yet destroyed).
pub fn windows() -> Vec<Built> {
    WINDOWS.with(|w| w.borrow().clone())
}

/// Labels and tooltips name the shortcut the catalog gives a command.
fn tip(label: &str, entry: Option<&Entry>) -> String {
    match entry.and_then(|e| e.shortcut) {
        Some(s) => {
            let shown = gtk::accelerator_parse(s)
                .map(|(k, m)| gtk::accelerator_get_label(k, m).to_string())
                .unwrap_or_else(|| s.to_owned());
            format!("{label} ({shown})")
        }
        None => label.to_owned(),
    }
}

fn detailed(command: Command) -> String {
    let (name, target) = command.action();
    match target {
        Some(t) => format!("win.{name}::{t}"),
        None => format!("win.{name}"),
    }
}

fn is_modifier_accel(s: &str) -> bool {
    s.starts_with('<')
}

/// Register the modifier accelerators of the catalog on the application.
pub fn install_accels(app: &gtk::Application) {
    for e in catalog::catalog() {
        if let Some(s) = e.shortcut.filter(|s| is_modifier_accel(s)) {
            app.set_accels_for_action(&detailed(e.command), &[s]);
        }
    }
    app.set_accels_for_action("app.new-window", &["<Control>n"]);
    app.set_accels_for_action("win.close", &["<Control>w"]);
    app.set_accels_for_action("app.quit", &["<Control>q"]);
}

/// While the text card has focus it edits with these; give them back after.
fn text_accels(app: &gtk::Application, text_focused: bool) {
    for e in catalog::catalog() {
        if matches!(e.command, Command::Undo | Command::Redo) {
            let accels: Vec<&str> = if text_focused {
                Vec::new()
            } else {
                e.shortcut.into_iter().collect()
            };
            app.set_accels_for_action(&detailed(e.command), &accels);
        }
    }
}

fn primary_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let file = gio::Menu::new();
    file.append(Some("New Window"), Some("app.new-window"));
    file.append(Some("Close Window"), Some("win.close"));
    menu.append_section(None, &file);
    let entries = catalog::catalog();
    for group in ["Go", "View", "Pen", "Edit"] {
        let sub = gio::Menu::new();
        for e in entries.iter().filter(|e| e.group == group) {
            let item = gio::MenuItem::new(Some(&e.label), Some(&detailed(e.command)));
            if let Some(s) = e.shortcut {
                // Displayed; single keys are the area's own (see above).
                item.set_attribute_value("accel", Some(&s.to_variant()));
            }
            sub.append_item(&item);
        }
        menu.append_submenu(Some(group), &sub);
    }
    let quit = gio::Menu::new();
    quit.append(Some("Quit"), Some("app.quit"));
    menu.append_section(None, &quit);
    menu
}

fn button(icon: &str, action: &str, tooltip: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.set_action_name(Some(action));
    b.set_tooltip_text(Some(tooltip));
    b.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    b
}

fn swatch(rgba: [u8; 4]) -> gtk::DrawingArea {
    let d = gtk::DrawingArea::new();
    d.set_content_width(16);
    d.set_content_height(16);
    d.set_draw_func(move |_, cr, w, h| {
        cr.set_source_rgba(
            f64::from(rgba[0]) / 255.,
            f64::from(rgba[1]) / 255.,
            f64::from(rgba[2]) / 255.,
            f64::from(rgba[3]) / 255.,
        );
        cr.rectangle(0., 0., f64::from(w), f64::from(h));
        let _ = cr.fill();
    });
    d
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
    let entries = catalog::catalog();
    let entry = |c: Command| entries.iter().find(|e| e.command == c);

    // Actions.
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
    let simple = |name: &str, c: Command| {
        let a = gio::SimpleAction::new(name, None);
        let run = run.clone();
        a.connect_activate(move |_, _| run(c));
        window.add_action(&a);
    };
    simple("back", Command::Back);
    simple("forward", Command::Forward);
    simple("zoom-in", Command::ZoomIn);
    simple("zoom-out", Command::ZoomOut);
    simple("actual-size", Command::ActualSize);
    simple("print-preview", Command::PrintPreview);
    simple("undo", Command::Undo);
    simple("redo", Command::Redo);
    simple("clear", Command::Clear);
    let radio = |name: &str, initial: &str, parse: Box<dyn Fn(&str) -> Option<Command>>| {
        let a = gio::SimpleAction::new_stateful(
            name,
            Some(glib::VariantTy::STRING),
            &initial.to_variant(),
        );
        let run = run.clone();
        a.connect_activate(move |a, p| {
            if let Some(c) = p.and_then(|p| p.str()).and_then(|s| parse(s)) {
                run(c);
                // The state follows the area (synced on "changed").
                let _ = a;
            }
        });
        window.add_action(&a);
    };
    radio(
        "card",
        Card::Chart.id(),
        Box::new(|s| Card::parse(s).map(Command::Card)),
    );
    radio(
        "tool",
        tool_id(stavro_graphics_demo::ink::Tool::Select),
        Box::new(|s| parse_tool(s).map(Command::Tool)),
    );
    radio(
        "colour",
        "0",
        Box::new(|s| s.parse::<usize>().ok().filter(|i| *i < 4).map(Command::Colour)),
    );
    radio(
        "width",
        "2",
        Box::new(|s| s.parse::<f64>().ok().map(Command::Width)),
    );
    let smoothing = gio::SimpleAction::new_stateful("smoothing", None, &false.to_variant());
    {
        let run = run.clone();
        smoothing.connect_activate(move |_, _| run(Command::Smoothing));
    }
    window.add_action(&smoothing);
    let close = gio::SimpleAction::new("close", None);
    close.connect_activate(glib::clone!(
        #[weak]
        window,
        move |_, _| window.close()
    ));
    window.add_action(&close);

    // Header bar.
    let header = gtk::HeaderBar::new();
    let back = button("go-previous-symbolic", "win.back", &tip("Back", entry(Command::Back)));
    let forward = button(
        "go-next-symbolic",
        "win.forward",
        &tip("Forward", entry(Command::Forward)),
    );
    let card_names: Vec<&str> = Card::ALL.iter().map(|c| c.label()).collect();
    let cards = gtk::DropDown::from_strings(&card_names);
    cards.set_tooltip_text(Some("Card"));
    cards.update_property(&[gtk::accessible::Property::Label("Card")]);
    {
        let syncing = syncing.clone();
        let run = run.clone();
        cards.connect_selected_notify(move |d| {
            if syncing.get() {
                return;
            }
            if let Some(c) = Card::ALL.get(d.selected() as usize) {
                run(Command::Card(*c));
            }
        });
    }
    let nav = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    nav.add_css_class("linked");
    nav.append(&back);
    nav.append(&forward);
    header.pack_start(&nav);
    header.pack_start(&cards);

    let menu = gtk::MenuButton::new();
    menu.set_icon_name("open-menu-symbolic");
    menu.set_menu_model(Some(&primary_menu()));
    menu.set_primary(true);
    menu.set_tooltip_text(Some("Main menu (F10)"));
    menu.update_property(&[gtk::accessible::Property::Label("Main menu")]);
    header.pack_end(&menu);

    let zoom_out = button(
        "zoom-out-symbolic",
        "win.zoom-out",
        &tip("Zoom out", entry(Command::ZoomOut)),
    );
    let zoom_label = gtk::Label::new(Some("100%"));
    zoom_label.set_width_chars(5);
    zoom_label.set_tooltip_text(Some("Zoom"));
    zoom_label.update_property(&[gtk::accessible::Property::Label("Zoom level")]);
    let zoom_in = button(
        "zoom-in-symbolic",
        "win.zoom-in",
        &tip("Zoom in", entry(Command::ZoomIn)),
    );
    let actual = button(
        "zoom-original-symbolic",
        "win.actual-size",
        &tip("Actual size", entry(Command::ActualSize)),
    );
    let zoom = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    zoom.add_css_class("linked");
    zoom.append(&zoom_out);
    zoom.append(&zoom_label);
    zoom.append(&zoom_in);
    zoom.append(&actual);
    header.pack_end(&zoom);

    let undo = button("edit-undo-symbolic", "win.undo", &tip("Undo", entry(Command::Undo)));
    let redo = button("edit-redo-symbolic", "win.redo", &tip("Redo", entry(Command::Redo)));
    let edit = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    edit.add_css_class("linked");
    edit.append(&undo);
    edit.append(&redo);
    header.pack_end(&edit);
    window.set_titlebar(Some(&header));

    // Pen toolbar.
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("toolbar");
    bar.update_property(&[gtk::accessible::Property::Label("Pen settings")]);
    let icons = [
        "edit-select-symbolic",
        "document-edit-symbolic",
        "format-text-highlight-symbolic",
        "edit-clear-symbolic",
    ];
    let mut tools = Vec::new();
    let tool_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tool_box.add_css_class("linked");
    for (t, icon) in TOOLS.into_iter().zip(icons) {
        let b = gtk::ToggleButton::new();
        b.set_icon_name(icon);
        b.set_action_name(Some("win.tool"));
        b.set_action_target_value(Some(&tool_id(t).to_variant()));
        let label = tip(catalog::tool_label(t), entry(Command::Tool(t)));
        b.set_tooltip_text(Some(&label));
        b.update_property(&[gtk::accessible::Property::Label(catalog::tool_label(t))]);
        tool_box.append(&b);
        tools.push(b);
    }
    bar.append(&tool_box);
    let mut colours = Vec::new();
    let colour_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    colour_box.add_css_class("linked");
    for (i, rgba) in stavro_graphics_demo::ink::PALETTE.into_iter().enumerate() {
        let b = gtk::ToggleButton::new();
        b.set_child(Some(&swatch(rgba)));
        b.set_action_name(Some("win.colour"));
        b.set_action_target_value(Some(&i.to_string().to_variant()));
        let name = format!("Colour {}", COLOUR_NAMES[i]);
        b.set_tooltip_text(Some(&tip(&name, entry(Command::Colour(i)))));
        b.update_property(&[gtk::accessible::Property::Label(&name)]);
        colour_box.append(&b);
        colours.push(b);
    }
    bar.append(&colour_box);
    let width_names: Vec<String> = stavro_graphics_demo::ink::WIDTHS
        .iter()
        .map(|w| format!("{w} pt"))
        .collect();
    let width_refs: Vec<&str> = width_names.iter().map(String::as_str).collect();
    let width = gtk::DropDown::from_strings(&width_refs);
    width.set_tooltip_text(Some("Pen width ([ and ])"));
    width.update_property(&[gtk::accessible::Property::Label("Pen width")]);
    {
        let syncing = syncing.clone();
        let run = run.clone();
        width.connect_selected_notify(move |d| {
            if syncing.get() {
                return;
            }
            if let Some(w) = stavro_graphics_demo::ink::WIDTHS.get(d.selected() as usize) {
                run(Command::Width(*w));
            }
        });
    }
    bar.append(&width);
    let smoothing_button = gtk::ToggleButton::with_label("Smoothing");
    smoothing_button.set_action_name(Some("win.smoothing"));
    smoothing_button.set_tooltip_text(Some(&tip("Smoothing", entry(Command::Smoothing))));
    bar.append(&smoothing_button);
    let clear = button("edit-delete-symbolic", "win.clear", "Clear ink");
    bar.append(&clear);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&bar);
    content.append(&area);
    window.set_child(Some(&content));

    let built = Built {
        window: window.clone(),
        area: area.clone(),
        back,
        forward,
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
        smoothing: smoothing_button,
        clear,
    };

    // Keep the controls in step with the area.
    let text_focused = Rc::new(Cell::new(false));
    {
        let b = built.clone_weak();
        let syncing = syncing.clone();
        let app = app.downgrade();
        let text_focused = text_focused.clone();
        area.connect_local("changed", false, move |_| {
            let (Some(b), Some(app)) = (b.upgrade(), app.upgrade()) else {
                return None;
            };
            if let Some(s) = b.area.controls() {
                syncing.set(true);
                sync(&b, &s);
                syncing.set(false);
                if s.text_focused != text_focused.get() {
                    text_focused.set(s.text_focused);
                    text_accels(&app, s.text_focused);
                }
            }
            None
        });
    }
    if let Some(s) = area.controls() {
        syncing.set(true);
        sync(&built, &s);
        syncing.set(false);
    }

    WINDOWS.with(|w| w.borrow_mut().push(built.clone()));
    window.connect_destroy(|w| {
        WINDOWS.with(|ws| ws.borrow_mut().retain(|b| &b.window != w));
    });
    // Closing the window disposes its area: unparent everything now rather
    // than at the next idle, so live counts are exact after a close.
    window.connect_close_request(|w| {
        WINDOWS.with(|ws| ws.borrow_mut().retain(|b| &b.window != w));
        glib::Propagation::Proceed
    });
    area.grab_focus();
    Ok(built)
}

fn set_state(window: &gtk::ApplicationWindow, name: &str, v: glib::Variant) {
    if let Some(a) = window
        .lookup_action(name)
        .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
    {
        if a.state().as_ref() != Some(&v) {
            a.set_state(&v);
        }
    }
}

fn set_enabled(window: &gtk::ApplicationWindow, name: &str, on: bool) {
    if let Some(a) = window
        .lookup_action(name)
        .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
    {
        a.set_enabled(on);
    }
}

fn sync(b: &Built, s: &ControlState) {
    let w = &b.window;
    set_state(w, "card", s.card.id().to_variant());
    set_state(w, "tool", tool_id(s.tool).to_variant());
    set_state(w, "colour", s.colour.to_string().to_variant());
    set_state(w, "width", format!("{}", s.width).to_variant());
    set_state(w, "smoothing", s.smoothing.to_variant());
    set_enabled(w, "undo", s.can_undo);
    set_enabled(w, "redo", s.can_redo);
    set_enabled(w, "back", s.can_back);
    set_enabled(w, "forward", s.can_forward);
    let pos = Card::ALL.iter().position(|c| *c == s.card).unwrap_or(0) as u32;
    if b.cards.selected() != pos {
        b.cards.set_selected(pos);
    }
    if let Some(i) = stavro_graphics_demo::ink::WIDTHS
        .iter()
        .position(|x| *x == s.width)
    {
        if b.width.selected() != i as u32 {
            b.width.set_selected(i as u32);
        }
    }
    let pct = format!("{:.0}%", s.zoom * 100.);
    if b.zoom_label.text() != pct {
        b.zoom_label.set_text(&pct);
    }
}

/// A weak handle (the "changed" closure must not keep the window alive):
/// the window, resolved through the registry of open windows.
struct WeakBuilt(glib::WeakRef<gtk::ApplicationWindow>);

impl Built {
    fn clone_weak(&self) -> WeakBuilt {
        WeakBuilt(self.window.downgrade())
    }
}

impl WeakBuilt {
    fn upgrade(&self) -> Option<Built> {
        let window = self.0.upgrade()?;
        WINDOWS.with(|w| w.borrow().iter().find(|b| b.window == window).cloned())
    }
}
