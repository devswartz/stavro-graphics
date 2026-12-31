//! M11: the native application shell around [ChartArea] (the default
//! window on Windows; `--shell-smoke` on every window build).
//!
//! One winit window per document window, each with its own drawing area.
//! On Windows and Linux a window draws with Skia Ganesh over OpenGL
//! (`GlWindow`: a window surface on the one glutin context all windows
//! share, the area's caches as GPU render targets, nothing read back). If
//! that context is lost, every window moves to a new one with its document
//! as it was ([App::recover]); the CPU path (Skia raster presented with
//! softbuffer) is the fallback: `--renderer=cpu`, any GPU set-up failure
//! under the default `--renderer=auto`, also after a loss (later windows then
//! open on the CPU at once), and macOS. `--renderer=gpu` fails instead
//! (docs/DESKTOP-GPU.md). Around it:
//!
//! - **Commands.** Every row of the menu table ([commands]) runs through
//!   [App::run_item]: a catalog row calls [ChartArea::command], the code
//!   its shortcut runs; the File rows (New Window, Close, Export PDF, Exit)
//!   are the window's own. With the opt-in `native-menu` feature (Windows)
//!   the rows are a Win32 menu bar and a right-click menu; without it the
//!   drawn ink strip stays above the area and every command keeps its key.
//! - **Keys.** A key goes to the area only while its window has focus. A key
//!   the area leaves unhandled (and that is not an OS repeat) falls through
//!   to the File shortcuts ([commands::window_shortcut]).
//! - **Input methods.** While the area has a text target, winit's IME events
//!   become portable text edits ([stavro_graphics_demo::ime]) and the
//!   candidate window follows the caret.
//! - **Focus.** Window focus is area focus: losing it cancels every contact.
//! - **Accessibility (Windows).** AccessKit's UI Automation adapter, fed the
//!   area's own tree ([access::tree]) after every paint and on request;
//!   assistive-technology actions run [ChartArea::access_action].
//! - **Display changes.** A scale change sets the area's scale; a resize
//!   re-wraps the page. Closing a window disposes its area and checks that
//!   the process's live resources ([area::live]) went with it.

pub mod access;
pub mod commands;
#[cfg(all(windows, feature = "native-menu"))]
mod menu;
mod smoke;

use commands::{Item, WindowCommand};
use stavro_application::{
    Event, Modifiers, PointerId, PointerKind, PointerPhase, PointerSample, Reply,
};
#[cfg(any(windows, target_os = "linux"))]
use stavro_graphics::{Affine, Rect, Transform};
use stavro_graphics::{Damage, Point, WorkMeter};
use stavro_graphics_demo::area::{ChartArea, DisposeReport, BACKDROP};
use stavro_graphics_demo::commands::{Command, CommandInfo};
use stavro_graphics_demo::create_steps::{Create, Laps};
use stavro_graphics_demo::ime::WindowIme;
use stavro_graphics_demo::ink::{PALETTE, WIDTHS};
use stavro_graphics_demo::launch::Launch;
use stavro_graphics_demo::present::{Contents, Part, Presenter};
use stavro_graphics_demo::toolbar::{self, Toolbar};
use stavro_graphics_demo::window::Renderer;
use stavro_graphics_skia::{fonts::bundled, FontBook, PixelRect, RetainedFrame};
#[cfg(any(windows, target_os = "linux"))]
use stavro_graphics_skia::{GlShare, GlWindow};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, Force, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

pub const TITLE: &str = "Stavro Graphics M0";
const WHEEL_ZOOM_STEP: f64 = 1.1;
const WHEEL_PAN_LINE: f64 = 24.;
/// The lap around [GlShare::window], which times its own steps.
const GL_WINDOW: &str = "gl_window";
const EXPORT_NAME: &str = "stavro-graphics-m0.pdf";

/// Events from outside winit: AccessKit requests and menu choices.
#[derive(Debug)]
pub enum UserEvent {
    #[cfg(windows)]
    Access(accesskit_winit::Event),
    #[cfg(all(windows, feature = "native-menu"))]
    Menu(muda::MenuEvent),
}

#[cfg(windows)]
impl From<accesskit_winit::Event> for UserEvent {
    fn from(e: accesskit_winit::Event) -> Self {
        UserEvent::Access(e)
    }
}

/// Open the shell (`smoke`: `Some(dir)` runs the scripted check instead,
/// writing its JSON to `dir` if given). Returns the exit code.
/// `launch`: when `main` began (for the report).
pub fn run(
    smoke: Option<Option<PathBuf>>,
    renderer: Renderer,
    launch: Launch,
) -> Result<i32, String> {
    let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|e| format!("event loop: {e}"))?;
    let proxy = event_loop.create_proxy();
    #[cfg(all(windows, feature = "native-menu"))]
    {
        let p = std::sync::Mutex::new(proxy.clone());
        muda::MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e| {
            if let Ok(p) = p.lock() {
                let _ = p.send_event(UserEvent::Menu(e));
            }
        })));
    }
    let mut app = App::new(book, proxy, smoke, launch)?;
    app.renderer = renderer;
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("event loop: {e}"))?;
    #[cfg(all(windows, feature = "native-menu"))]
    muda::MenuEvent::set_event_handler(None);
    match app.error {
        Some(e) => Err(e),
        None => Ok(app.exit_code),
    }
}

/// One document window. Fields drop in order: the menu (detached while the
/// window lives), the accessibility adapter, the area (its GPU images go
/// before the context that made them), the frame target, then the window.
pub(crate) struct Pane {
    /// Names the window in menu ids.
    #[cfg_attr(not(all(windows, feature = "native-menu")), allow(dead_code))]
    seq: u64,
    #[cfg(all(windows, feature = "native-menu"))]
    menu: Option<menu::PaneMenu>,
    /// Taken out briefly while the tree is built from the pane.
    #[cfg(windows)]
    adapter: Option<accesskit_winit::Adapter>,
    area: Option<ChartArea>,
    target: Target,
    window: Rc<Window>,
    /// The drawn ink strip is shown (no native menus).
    strip: bool,
    focused: bool,
    cursor: Point,
    mouse_down: bool,
    mods: ModifiersState,
    ime: WindowIme,
    touches: Vec<(u64, PointerKind)>,
    /// The menu an assistive technology expanded in the tree.
    access_menu: Option<usize>,
    /// Paints presented.
    paints: u64,
    /// The strip as last drawn: its buttons' look.
    look: Vec<(bool, bool)>,
}

impl Drop for Pane {
    /// The area's cached images may be textures of the shared context: free
    /// them with it current.
    fn drop(&mut self) {
        if self.area.is_some() {
            let _ = self.target.make_current();
            self.area = None;
        }
    }
}

/// Where a pane's frames go. Each variant keeps its own `Rc` of the window.
enum Target {
    /// Skia Ganesh over the OpenGL context all windows share (boxed: it
    /// holds Skia's GPU state).
    #[cfg(any(windows, target_os = "linux"))]
    Gpu(Box<GlWindow>),
    /// Skia CPU raster: the strip and the area's frame are copied into a
    /// softbuffer buffer.
    Cpu(Box<CpuPane>),
    /// Between a lost GL context and its replacement ([App::recover]).
    #[cfg(any(windows, target_os = "linux"))]
    Lost,
}

struct CpuPane {
    presenter: Presenter,
    /// The strip as last drawn.
    strip: RetainedFrame,
}

impl Target {
    fn name(&self) -> &'static str {
        match self {
            #[cfg(any(windows, target_os = "linux"))]
            Target::Gpu(_) => "gpu",
            Target::Cpu(_) => "cpu",
            #[cfg(any(windows, target_os = "linux"))]
            Target::Lost => "lost",
        }
    }

    /// Make the shared GL context current on this pane's window. Nothing to
    /// do on the CPU.
    fn make_current(&self) -> Result<(), String> {
        match self {
            #[cfg(any(windows, target_os = "linux"))]
            Target::Gpu(gl) => gl.make_current(),
            Target::Cpu(_) => Ok(()),
            #[cfg(any(windows, target_os = "linux"))]
            Target::Lost => Ok(()),
        }
    }

    /// The pane draws on a GL context that is gone.
    #[cfg(any(windows, target_os = "linux"))]
    fn is_lost(&self) -> bool {
        match self {
            Target::Gpu(gl) => gl.is_lost(),
            Target::Cpu(_) => false,
            Target::Lost => true,
        }
    }
}

impl Pane {
    fn area(&self) -> &ChartArea {
        self.area.as_ref().expect("live pane")
    }

    fn area_mut(&mut self) -> &mut ChartArea {
        self.area.as_mut().expect("live pane")
    }

    fn scale(&self) -> f64 {
        self.window.scale_factor()
    }

    /// Top of the area in the client area, logical units.
    fn top(&self) -> f64 {
        if self.strip {
            toolbar::HEIGHT
        } else {
            0.
        }
    }

    /// Logical size of the client area.
    fn client(&self) -> (f64, f64) {
        let s = self.window.inner_size();
        let k = self.scale();
        (f64::from(s.width) / k, f64::from(s.height) / k)
    }

    fn area_size(&self) -> (f64, f64) {
        let (w, h) = self.client();
        (w, (h - self.top()).max(1.))
    }

    fn logical(&self, p: PhysicalPosition<f64>) -> Point {
        let s = self.scale();
        Point(p.x / s, p.y / s)
    }

    fn area_point(&self, p: Point) -> Point {
        Point(p.0, p.1 - self.top())
    }

    fn modifiers(&self) -> Modifiers {
        Modifiers {
            shift: self.mods.shift_key(),
            alt: self.mods.alt_key(),
            command: self.mods.control_key(),
        }
    }

    /// Turn the input method on while the area wants text and keep its
    /// candidate window beside the caret.
    fn sync_ime(&mut self) {
        let origin = Point(0., self.top());
        let target = self.area().text_target();
        self.ime.sync(&self.window, target.as_ref(), origin);
    }

    /// Ask for a paint if the area changed or animates.
    fn schedule(&mut self) {
        let area = self.area_mut();
        let redraw = area.take_redraw() | area.wants_frame();
        if redraw {
            self.window.request_redraw();
        }
    }
}

/// What a key press did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyOutcome {
    /// The window does not have focus: nothing saw the key.
    Unfocused,
    Area(Reply),
    Window(WindowCommand),
}

/// The key path shared by the window and the smoke run: the area first
/// (OS repeats only for named keys), then the File shortcuts.
pub fn route_key(
    area: &mut ChartArea,
    focused: bool,
    key: &str,
    named: bool,
    repeat: bool,
    m: Modifiers,
    now: Duration,
) -> KeyOutcome {
    if !focused {
        return KeyOutcome::Unfocused;
    }
    if repeat && !named {
        return KeyOutcome::Area(Reply::default());
    }
    let reply = area.key(key, m, now);
    if !reply.handled && !repeat {
        if let Some(c) = commands::window_shortcut(key, m) {
            return KeyOutcome::Window(c);
        }
    }
    KeyOutcome::Area(reply)
}

/// A catalog row, as a menu or the context menu runs it.
pub fn run_catalog(area: &mut ChartArea, info: &CommandInfo, now: Duration) -> Reply {
    area.command(info.command, now)
}

/// The catalog command a drawn strip button runs.
pub fn strip_command(item: toolbar::Item) -> Option<Command> {
    Some(match item {
        toolbar::Item::Tool(t) => Command::Tool(t),
        toolbar::Item::Color(c) => Command::Color(PALETTE.iter().position(|p| *p == c)?),
        toolbar::Item::Width(w) => Command::Width(WIDTHS.iter().position(|x| *x == w)?),
        toolbar::Item::Smoothing => Command::Smoothing,
        toolbar::Item::Undo => Command::Undo,
        toolbar::Item::Redo => Command::Redo,
        toolbar::Item::Clear => Command::Clear,
    })
}

/// The DOM-style name of a winit key, and whether it is a named key.
fn key_name(key: &Key) -> Option<(String, bool)> {
    match key {
        Key::Named(n) => {
            let s = match n {
                NamedKey::ArrowUp => "ArrowUp",
                NamedKey::ArrowDown => "ArrowDown",
                NamedKey::ArrowLeft => "ArrowLeft",
                NamedKey::ArrowRight => "ArrowRight",
                NamedKey::Escape => "Escape",
                NamedKey::Backspace => "Backspace",
                NamedKey::Delete => "Delete",
                NamedKey::Enter => "Enter",
                NamedKey::Home => "Home",
                NamedKey::End => "End",
                NamedKey::Tab => "Tab",
                NamedKey::PageUp => "PageUp",
                NamedKey::PageDown => "PageDown",
                NamedKey::Space => return Some((" ".into(), false)),
                _ => return None,
            };
            Some((s.into(), true))
        }
        Key::Character(c) => Some((c.to_string(), false)),
        _ => None,
    }
}

pub(crate) struct App {
    book: FontBook,
    toolbar: Toolbar,
    panes: Vec<Pane>,
    start: Instant,
    /// When `main` began, and the first create (report only).
    launch: Launch,
    first_open: Option<Instant>,
    #[cfg_attr(not(windows), allow(dead_code))]
    proxy: EventLoopProxy<UserEvent>,
    seq: u64,
    started: bool,
    smoke: Option<smoke::Smoke>,
    error: Option<String>,
    exit_code: i32,
    /// Wall time of every paint (render, blit and present), microseconds.
    paint_us: Vec<u64>,
    /// What those paints cost, and what the areas' cached images did.
    work: (WorkMeter, WorkMeter),
    /// Create to first frame of every window, microseconds.
    open_us: Vec<u64>,
    /// The same creates by step (report only).
    pub(crate) open_steps: Vec<Create>,
    /// Runs during a create, else off.
    laps: Laps,
    /// The renderer asked for (`--renderer=`), and why the CPU runs when
    /// it does (`None` while every window is on the GPU).
    pub(crate) renderer: Renderer,
    pub(crate) renderer_why: Option<String>,
    /// The first GPU window's context (smoke report).
    pub(crate) gpu_info: Option<serde_json::Value>,
    /// The GL context every window draws with.
    #[cfg(any(windows, target_os = "linux"))]
    share: GlShare,
    /// Repaint only the damage on the GPU too. Off: a whole frame of what is
    /// retained costs less (`GlSurface::paint`). The smoke run turns it on to
    /// check it.
    #[cfg(any(windows, target_os = "linux"))]
    partial_gpu: bool,
}

impl App {
    fn new(
        book: FontBook,
        proxy: EventLoopProxy<UserEvent>,
        smoke: Option<Option<PathBuf>>,
        launch: Launch,
    ) -> Result<Self, String> {
        let toolbar =
            Toolbar::new(&book, &bundled::TEXT_FALLBACK).map_err(|e| format!("toolbar: {e}"))?;
        Ok(Self {
            book,
            toolbar,
            panes: Vec::new(),
            start: Instant::now(),
            launch,
            first_open: None,
            proxy,
            seq: 0,
            started: false,
            smoke: smoke.map(smoke::Smoke::new),
            error: None,
            exit_code: 0,
            paint_us: Vec::new(),
            work: Default::default(),
            open_us: Vec::new(),
            open_steps: Vec::new(),
            laps: Laps::default(),
            renderer: Renderer::Auto,
            renderer_why: None,
            gpu_info: None,
            #[cfg(any(windows, target_os = "linux"))]
            share: GlShare::new(),
            #[cfg(any(windows, target_os = "linux"))]
            partial_gpu: false,
        })
    }

    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn find(&self, id: WindowId) -> Option<usize> {
        self.panes.iter().position(|p| p.window.id() == id)
    }

    #[cfg_attr(not(all(windows, feature = "native-menu")), allow(dead_code))]
    fn find_seq(&self, seq: u64) -> Option<usize> {
        self.panes.iter().position(|p| p.seq == seq)
    }

    fn fail(&mut self, e: String) {
        eprintln!("stavro-graphics-demo: {e}");
        self.error.get_or_insert(e);
    }

    /// Open a window with its own drawing area and present its first frame.
    /// Returns the pane's index.
    fn open_window(&mut self, el: &ActiveEventLoop) -> Result<usize, String> {
        let began = Instant::now();
        self.first_open.get_or_insert(began);
        self.laps = Laps::start(began);
        let opened = self.open_pane(el);
        let took = began.elapsed().as_micros() as u64;
        // Off again: only creates are timed by step.
        let laps = std::mem::take(&mut self.laps);
        let i = opened?;
        self.open_us.push(took);
        #[cfg(any(windows, target_os = "linux"))]
        let inside = self.share.create_steps();
        #[cfg(not(any(windows, target_os = "linux")))]
        let inside = [];
        self.open_steps
            .push(Create::new(took, &laps, GL_WINDOW, &inside));
        Ok(i)
    }

    fn open_pane(&mut self, el: &ActiveEventLoop) -> Result<usize, String> {
        let pane = self.new_pane(el, None)?;
        self.panes.push(pane);
        let i = self.panes.len() - 1;
        // The window may have come up at another size or scale.
        self.sync_geometry(i);
        self.laps.mark("geometry");
        self.paint(i)?;
        Ok(i)
    }

    /// A shown window with a drawing area: a new one, or the one of the
    /// pane this window replaces ([App::recover]), at that pane's place.
    fn new_pane(
        &mut self,
        el: &ActiveEventLoop,
        replaces: Option<(ChartArea, &Window)>,
    ) -> Result<Pane, String> {
        self.seq += 1;
        let seq = self.seq;
        // Invisible until the accessibility adapter is attached (AccessKit
        // must see the window before the OS shows it).
        let mut attrs = Window::default_attributes()
            .with_title(TITLE)
            .with_inner_size(LogicalSize::new(1000., 700.))
            .with_visible(false);
        if let Some((_, old)) = &replaces {
            attrs = attrs
                .with_inner_size(old.inner_size())
                .with_maximized(old.is_maximized());
            // Wayland does not tell.
            if let Ok(at) = old.outer_position() {
                attrs = attrs.with_position(at);
            }
        }
        let (window, target) = self.create_target(el, attrs)?;
        #[cfg(windows)]
        let adapter =
            accesskit_winit::Adapter::with_event_loop_proxy(el, &window, self.proxy.clone());
        #[cfg(windows)]
        self.laps.mark("accessibility_adapter");
        #[cfg(all(windows, feature = "native-menu"))]
        let menu = match menu::PaneMenu::attach(window.clone(), seq) {
            Ok(m) => Some(m),
            Err(e) => {
                eprintln!("stavro-graphics-demo: native menu unavailable ({e}); drawn strip");
                None
            }
        };
        #[cfg(all(windows, feature = "native-menu"))]
        self.laps.mark("native_menu");
        #[cfg(all(windows, feature = "native-menu"))]
        let strip = menu.is_none();
        // The menu bar took its height from the client area. A window that
        // replaces another keeps that one's client size.
        #[cfg(all(windows, feature = "native-menu"))]
        if let Some((_, old)) = &replaces {
            if menu.is_some() && !old.is_maximized() {
                let _ = window.request_inner_size(old.inner_size());
            }
        }
        #[cfg(not(all(windows, feature = "native-menu")))]
        let strip = true;
        let mut pane = Pane {
            seq,
            #[cfg(all(windows, feature = "native-menu"))]
            menu,
            #[cfg(windows)]
            adapter: Some(adapter),
            area: None,
            target,
            window,
            strip,
            focused: false,
            cursor: Point(0., 0.),
            mouse_down: false,
            mods: ModifiersState::empty(),
            ime: WindowIme::default(),
            touches: Vec::new(),
            access_menu: None,
            paints: 0,
            look: Vec::new(),
        };
        let size = pane.area_size();
        pane.area = Some(match replaces {
            Some((area, _)) => area,
            None => ChartArea::new(size, pane.scale(), self.book.clone())
                .map_err(|e| format!("drawing area: {e}"))?,
        });
        self.laps.mark("drawing_area");
        pane.window.set_visible(true);
        self.laps.mark("show_window");
        Ok(pane)
    }

    /// Paint window `i`; if that finds the GL context lost, recover.
    fn paint_or_recover(&mut self, el: &ActiveEventLoop, i: usize) -> Result<(), String> {
        let painted = self.paint(i);
        #[cfg(any(windows, target_os = "linux"))]
        if self.panes[i].target.is_lost() {
            eprintln!(
                "stavro-graphics-demo: {}; making a new GL context",
                painted.err().unwrap_or_else(|| "GL context lost".into())
            );
            return self.recover(el);
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        let _ = el;
        painted
    }

    /// The shared GL context was lost, and with it every window's frame and
    /// cached image: put all of them on a new context, or on the CPU if
    /// there is none to be had. Documents, ink, zoom and undo are not on
    /// the GPU and stay as they are. If a window can have neither, the
    /// program ends with the error.
    #[cfg(any(windows, target_os = "linux"))]
    fn recover(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let done = self.replace_lost(el);
        if let Err(e) = &done {
            self.fail(format!("no renderer after the GL context was lost: {e}"));
            el.exit();
        }
        done
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn replace_lost(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let lost: Vec<usize> = (0..self.panes.len())
            .filter(|&i| self.panes[i].target.is_lost())
            .collect();
        // Everything of the old context goes before the new one is made.
        for &i in &lost {
            let pane = &mut self.panes[i];
            if let Some(area) = &mut pane.area {
                area.chart_mut().drop_caches();
            }
            pane.target = Target::Lost;
        }
        for i in lost {
            if self.renderer_why.is_none() {
                match self.regain_gpu(el, i) {
                    Ok(()) => continue,
                    Err(e) if self.renderer == Renderer::Gpu => {
                        return Err(format!("GPU renderer (--renderer=gpu): {e}"));
                    }
                    Err(e) => {
                        eprintln!(
                            "stavro-graphics-demo: GPU renderer lost ({e}); using the CPU renderer"
                        );
                        self.renderer_why = Some(format!("GPU lost: {e}"));
                    }
                }
            }
            // A window GL has drawn in is not reliable for software frames
            // (on Windows its pixel format is fixed for good), so the area
            // moves to a fresh one.
            let area = self.panes[i].area.take().ok_or("a live pane")?;
            let old = self.panes[i].window.clone();
            let mut pane = self.new_pane(el, Some((area, &old)))?;
            if let Some(area) = &mut pane.area {
                area.chart_mut().drop_caches();
            }
            self.panes[i] = pane;
            self.sync_geometry(i);
            self.paint(i)?;
        }
        // The new context may be lost already, after some windows took it:
        // each of them finds out at its next paint.
        for pane in self.panes.iter().filter(|p| p.target.is_lost()) {
            pane.window.request_redraw();
        }
        Ok(())
    }

    /// Put window `i` on the shared context again and paint it.
    #[cfg(any(windows, target_os = "linux"))]
    fn regain_gpu(&mut self, el: &ActiveEventLoop, i: usize) -> Result<(), String> {
        let window = self.panes[i].window.clone();
        let gl = self.share.attach(el, window, self.smoke.is_none())?;
        self.panes[i].target = Target::Gpu(Box::new(gl));
        self.paint(i)
    }

    /// Make the window and its frame target: the GPU unless the CPU was
    /// asked for or an earlier window fell back, else a window presented
    /// through softbuffer.
    fn create_target(
        &mut self,
        el: &ActiveEventLoop,
        attrs: winit::window::WindowAttributes,
    ) -> Result<(Rc<Window>, Target), String> {
        if self.renderer == Renderer::Cpu {
            self.renderer_why
                .get_or_insert_with(|| "--renderer=cpu".into());
        }
        if self.renderer_why.is_none() {
            let made = self.create_gpu(el, attrs.clone());
            if made.is_err() {
                self.laps.mark("gpu_attempt");
            }
            match made {
                Ok(t) => return Ok(t),
                Err(e) if self.renderer == Renderer::Gpu => {
                    return Err(format!("GPU renderer (--renderer=gpu): {e}"));
                }
                Err(e) => {
                    eprintln!(
                        "stavro-graphics-demo: GPU renderer unavailable ({e}); using the CPU renderer"
                    );
                    self.renderer_why = Some(format!("GPU unavailable: {e}"));
                }
            }
        }
        let window = Rc::new(
            el.create_window(attrs)
                .map_err(|e| format!("create window: {e}"))?,
        );
        self.laps.mark("window");
        let target = Target::Cpu(Box::new(CpuPane {
            presenter: Presenter::new(&window)?,
            strip: RetainedFrame::default(),
        }));
        self.laps.mark("software_presenter");
        Ok((window, target))
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn create_gpu(
        &mut self,
        el: &ActiveEventLoop,
        attrs: winit::window::WindowAttributes,
    ) -> Result<(Rc<Window>, Target), String> {
        // The smoke run swaps without waiting for vertical sync, so its
        // timings measure drawing rather than the display's refresh.
        let gl = self.share.window(el, attrs, self.smoke.is_none())?;
        self.laps.mark(GL_WINDOW);
        if self.gpu_info.is_none() {
            let i = gl.info();
            self.gpu_info = Some(serde_json::json!({
                "backend": "Skia Ganesh GL", "platform": i.platform, "api": i.api,
                "version": i.version, "samples": i.samples,
                "stencil_bits": i.stencil_bits, "vsync": i.vsync,
                "reset_check": gl.reset_check().unwrap_or_else(|why| why),
            }));
            self.laps.mark("gpu_info");
        }
        Ok((gl.window().clone(), Target::Gpu(Box::new(gl))))
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    fn create_gpu(
        &mut self,
        _: &ActiveEventLoop,
        _: winit::window::WindowAttributes,
    ) -> Result<(Rc<Window>, Target), String> {
        Err("this build has no GPU window renderer (macOS: Metal is a later step)".into())
    }

    /// Close window `i`: dispose its area (with the GL context current: its
    /// cached images may be textures there), then drop the window.
    fn close_window(&mut self, i: usize) -> Option<DisposeReport> {
        let mut pane = self.panes.remove(i);
        if let Err(e) = pane.target.make_current() {
            eprintln!("stavro-graphics-demo: close: {e}");
        }
        let report = pane.area.take().map(ChartArea::dispose);
        drop(pane);
        report
    }

    /// Bring the area's size and scale in line with the window.
    fn sync_geometry(&mut self, i: usize) {
        let pane = &mut self.panes[i];
        let scale = pane.scale();
        let (w, h) = pane.area_size();
        let area = pane.area_mut();
        if area.scale() != scale {
            area.set_scale(scale);
        }
        if area.size() != (w, h) {
            if let Err(e) = area.resize(w, h) {
                eprintln!("stavro-graphics-demo: resize: {e}");
            }
        }
        pane.window.request_redraw();
    }

    /// Run a File command for window `i`.
    fn window_command(&mut self, el: &ActiveEventLoop, i: usize, c: WindowCommand) {
        match c {
            WindowCommand::NewWindow => {
                if let Err(e) = self.open_window(el) {
                    eprintln!("stavro-graphics-demo: new window: {e}");
                }
            }
            WindowCommand::CloseWindow => {
                self.close_window(i);
                if self.panes.is_empty() {
                    el.exit();
                }
            }
            WindowCommand::ExportPdf => {
                if let Some(path) = self.export_path(i) {
                    match stavro_graphics_demo::export::export_pdf(&path) {
                        Ok(_) => println!("{}", path.display()),
                        Err(e) => eprintln!("stavro-graphics-demo: export: {e}"),
                    }
                }
            }
            WindowCommand::Exit => {
                while !self.panes.is_empty() {
                    self.close_window(self.panes.len() - 1);
                }
                el.exit();
            }
        }
    }

    /// Where Export PDF writes: the system save dialog on Windows.
    fn export_path(&self, i: usize) -> Option<PathBuf> {
        #[cfg(windows)]
        {
            rfd::FileDialog::new()
                .set_parent(&*self.panes[i].window)
                .set_title("Export PDF")
                .add_filter("PDF", &["pdf"])
                .set_file_name(EXPORT_NAME)
                .save_file()
        }
        #[cfg(not(windows))]
        {
            let _ = i;
            Some(std::env::temp_dir().join(EXPORT_NAME))
        }
    }

    /// Run a menu row (bar, context menu, smoke) for window `i`.
    fn run_item(&mut self, el: &ActiveEventLoop, i: usize, item: Item) {
        match item {
            Item::Window(w) => self.window_command(el, i, w.command),
            Item::Catalog(c) => {
                let now = self.now();
                run_catalog(self.panes[i].area_mut(), c, now);
                self.after(i);
            }
        }
    }

    /// A key press in window `i`.
    fn key(&mut self, el: &ActiveEventLoop, i: usize, key: &str, named: bool, repeat: bool) {
        let now = self.now();
        let pane = &mut self.panes[i];
        let m = pane.modifiers();
        let focused = pane.focused;
        match route_key(pane.area_mut(), focused, key, named, repeat, m, now) {
            KeyOutcome::Window(c) => self.window_command(el, i, c),
            KeyOutcome::Area(_) => self.after(i),
            KeyOutcome::Unfocused => {}
        }
    }

    fn focus(&mut self, i: usize, focused: bool) {
        let now = self.now();
        let pane = &mut self.panes[i];
        pane.focused = focused;
        if !focused {
            pane.mouse_down = false;
            pane.touches.clear();
        }
        pane.area_mut().focus(focused, now);
        self.after(i);
    }

    fn pointer(&mut self, i: usize, s: PointerSample) {
        let now = self.now();
        self.panes[i].area_mut().input(Event::Pointer(s), now);
        self.after(i);
    }

    fn send(&mut self, i: usize, e: Event<'_>) {
        let now = self.now();
        self.panes[i].area_mut().input(e, now);
        self.after(i);
    }

    /// A press on the drawn strip at `at` (strip units).
    fn strip_press(&mut self, i: usize, at: Point) {
        let hit = self
            .toolbar
            .items()
            .find(|(r, _)| r.contains(at))
            .and_then(|(_, item)| strip_command(item));
        if let Some(c) = hit {
            let now = self.now();
            self.panes[i].area_mut().command(c, now);
            self.after(i);
        }
    }

    /// After anything that may change the area: schedule a paint and bring
    /// the native menus' check marks up to date.
    fn after(&mut self, i: usize) {
        let Some(pane) = self.panes.get_mut(i) else {
            return;
        };
        pane.schedule();
        pane.sync_ime();
        #[cfg(all(windows, feature = "native-menu"))]
        if let (Some(m), Some(a)) = (&pane.menu, &pane.area) {
            m.sync(a);
        }
    }

    /// The strip's buttons for the accessibility tree.
    fn strip_buttons(&self, area: &ChartArea) -> Vec<access::StripButton> {
        self.toolbar
            .items()
            .filter_map(|(r, item)| {
                let c = strip_command(item)?;
                let info = c.info()?;
                let s = area.command_state(c);
                Some(access::StripButton {
                    label: info.label.to_owned(),
                    bounds: r,
                    enabled: s.enabled,
                    toggled: (info.kind != stavro_graphics_demo::commands::Kind::Action)
                        .then_some(s.checked),
                })
            })
            .collect()
    }

    /// The window's accessibility tree now.
    fn access_update(&self, i: usize) -> accesskit::TreeUpdate {
        let pane = &self.panes[i];
        let area = pane.area();
        let strip = if pane.strip {
            self.strip_buttons(area)
        } else {
            Vec::new()
        };
        let tree = area.access_tree();
        access::tree(&access::Frame {
            // The drawn strip shows exactly when there is no native bar.
            menus: (!pane.strip).then_some(access::MenuBar {
                area,
                expanded: pane.access_menu,
            }),
            title: TITLE,
            size: pane.client(),
            scale: pane.scale(),
            area_top: pane.top(),
            strip: &strip,
            area: &tree,
            area_focused: pane.focused,
        })
    }

    /// Push the tree to an active screen reader (no work when none is).
    fn push_access(&mut self, i: usize) {
        #[cfg(windows)]
        if let Some(mut adapter) = self.panes[i].adapter.take() {
            adapter.update_if_active(|| self.access_update(i));
            self.panes[i].adapter = Some(adapter);
        }
        #[cfg(not(windows))]
        let _ = i;
    }

    /// An assistive technology's action on node `target` of window `i`.
    fn access_action(
        &mut self,
        el: &ActiveEventLoop,
        i: usize,
        target: accesskit::NodeId,
        action: accesskit::Action,
        data: Option<&accesskit::ActionData>,
    ) {
        use accesskit::Action;
        use stavro_application::access::AccessAction;
        match access::target(target) {
            access::Target::Window => {
                if action == Action::Focus {
                    self.panes[i].window.focus_window();
                }
            }
            access::Target::Strip(n) => {
                if action == Action::Click {
                    let c = self
                        .toolbar
                        .items()
                        .nth(n)
                        .and_then(|(_, item)| strip_command(item));
                    if let Some(c) = c {
                        let now = self.now();
                        self.panes[i].area_mut().command(c, now);
                    }
                }
            }
            access::Target::Menu(m) => {
                let open = &mut self.panes[i].access_menu;
                *open = match action {
                    Action::Click if *open == Some(m) => None,
                    Action::Click | Action::Expand => Some(m),
                    Action::Collapse if *open == Some(m) => None,
                    _ => return,
                };
            }
            access::Target::Row(m, r) => {
                let row = access::menu_row(m, r)
                    .filter(|_| action == Action::Click)
                    .filter(|item| item.state(self.panes[i].area()).0);
                if let Some(item) = row {
                    // A chosen row closes its menu. It may also close the
                    // window, so nothing after this touches pane `i`.
                    self.panes[i].access_menu = None;
                    self.push_access(i);
                    self.run_item(el, i, item);
                    return;
                }
            }
            access::Target::Area(id)
                if matches!(
                    action,
                    Action::SetTextSelection | Action::SetValue | Action::ReplaceSelectedText
                ) =>
            {
                let area = self.panes[i].area();
                let tree = area.access_tree();
                let Some(edit) = access::text_edit(&tree, id, action, data) else {
                    return;
                };
                let focused = tree.focus == Some(id);
                let now = self.now();
                let area = self.panes[i].area_mut();
                if !focused {
                    area.access_action(id, AccessAction::Focus, now);
                }
                area.input(Event::Text(edit.borrow()), now);
            }
            access::Target::Area(id) => {
                let a = match action {
                    Action::Click => AccessAction::Click,
                    Action::Focus => AccessAction::Focus,
                    Action::Increment => AccessAction::Increment,
                    Action::Decrement => AccessAction::Decrement,
                    Action::ScrollIntoView => AccessAction::ScrollIntoView,
                    _ => return,
                };
                let now = self.now();
                self.panes[i].area_mut().access_action(id, a, now);
            }
        }
        self.after(i);
        self.push_access(i);
    }

    /// Draw window `i` (strip and area) and present it, on the GPU or
    /// through the CPU raster.
    fn paint(&mut self, i: usize) -> Result<(), String> {
        let began = Instant::now();
        let book = &self.book;
        let toolbar = &self.toolbar;
        let pane = &mut self.panes[i];
        let size = pane.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        let scale = pane.scale();
        let top = pane.top();
        let Pane {
            target,
            area,
            #[cfg(any(windows, target_os = "linux"))]
            strip,
            look,
            ..
        } = pane;
        let area = area.as_mut().expect("live pane");
        let meter = Some(self.work.0.clone());
        let caches = Some(self.work.1.clone());
        match target {
            #[cfg(any(windows, target_os = "linux"))]
            Target::Gpu(gl) => {
                let size = (w.get(), h.get());
                let surface = gl.surface();
                surface.set_meter(meter);
                surface.set_offscreen_meter(caches);
                let given = (!self.partial_gpu).then_some(Damage::All);
                draw_gpu(
                    gl, book, toolbar, area, *strip, top, size, scale, look, given,
                )?;
                self.laps.mark("first_paint");
                gl.present()?;
                self.work.0.record(|n| {
                    n.presented_pixels += u64::from(size.0) * u64::from(size.1);
                });
                self.laps.mark("first_present");
            }
            #[cfg(any(windows, target_os = "linux"))]
            Target::Lost => return Err("the GL context was lost".into()),
            Target::Cpu(cpu) => {
                // No strip: nothing above the area.
                let top_px = ((top * scale).round() as u32).min(h.get());
                cpu.strip.set_meter(meter.clone());
                area.set_meter(meter);
                area.set_offscreen_meter(caches);
                let presented = paint_cpu(cpu, book, toolbar, area, top_px, (w, h), scale, look)?;
                self.work.0.record(|n| n.presented_pixels += presented);
                self.laps.mark("first_paint_and_present");
            }
        }
        pane.paints += 1;
        self.paint_us.push(began.elapsed().as_micros() as u64);
        self.push_access(i);
        Ok(())
    }

    fn handle_user(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        // Builds with neither event leave `el` unused.
        let _ = el;
        match event {
            #[cfg(windows)]
            UserEvent::Access(e) => {
                let Some(i) = self.find(e.window_id) else {
                    return;
                };
                match e.window_event {
                    accesskit_winit::WindowEvent::InitialTreeRequested => self.push_access(i),
                    accesskit_winit::WindowEvent::ActionRequested(r) => {
                        self.access_action(el, i, r.target_node, r.action, r.data.as_ref())
                    }
                    accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
                }
            }
            #[cfg(all(windows, feature = "native-menu"))]
            UserEvent::Menu(e) => {
                let Some((item, seq)) = menu::parse(&e.id) else {
                    return;
                };
                if let Some(i) = self.find_seq(seq) {
                    self.run_item(el, i, item);
                }
            }
        }
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.started {
            return;
        }
        self.started = true;
        if let Err(e) = self.open_window(el) {
            self.fail(e);
            return el.exit();
        }
        if self.smoke.is_some() {
            smoke::script(self, el);
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        self.handle_user(el, event);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(i) = self.find(id) else { return };
        #[cfg(windows)]
        {
            let pane = &mut self.panes[i];
            if let Some(a) = pane.adapter.as_mut() {
                a.process_event(&pane.window, &event);
            }
        }
        match event {
            WindowEvent::CloseRequested => {
                self.close_window(i);
                if self.panes.is_empty() {
                    el.exit();
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.sync_geometry(i);
                self.push_access(i);
            }
            WindowEvent::RedrawRequested => {
                let now = self.now();
                let area = self.panes[i].area_mut();
                if area.wants_frame() {
                    area.frame(now);
                }
                area.take_redraw();
                if let Err(e) = self.paint_or_recover(el, i) {
                    eprintln!("stavro-graphics-demo: paint: {e}");
                }
                if el.exiting() {
                    return;
                }
                self.panes[i].sync_ime();
                if self.panes[i].area().wants_frame() {
                    self.panes[i].window.request_redraw();
                }
            }
            WindowEvent::Focused(f) => self.focus(i, f),
            WindowEvent::ModifiersChanged(m) => self.panes[i].mods = m.state(),
            WindowEvent::Ime(e) => {
                if let Some(edit) = self.panes[i].ime.edit(&e) {
                    self.send(i, Event::Text(edit));
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed {
                    return;
                }
                if let Some((key, named)) = key_name(&event.logical_key) {
                    self.key(el, i, &key, named, event.repeat);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let pane = &mut self.panes[i];
                pane.cursor = pane.logical(position);
                if pane.mouse_down {
                    let at = pane.area_point(pane.cursor);
                    let m = pane.modifiers();
                    self.pointer(i, mouse(PointerPhase::Move, at).with_modifiers(m));
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let pane = &mut self.panes[i];
                let m = pane.modifiers();
                let at = pane.area_point(pane.cursor);
                match state {
                    // Windows also reports touch and pen contacts as mouse
                    // presses; while a contact is down the mouse is ignored.
                    ElementState::Pressed if !pane.touches.is_empty() => {}
                    ElementState::Pressed if pane.strip && pane.cursor.1 < toolbar::HEIGHT => {
                        let c = pane.cursor;
                        self.strip_press(i, c);
                    }
                    ElementState::Pressed => {
                        pane.mouse_down = true;
                        self.pointer(i, mouse(PointerPhase::Down, at).with_modifiers(m));
                    }
                    ElementState::Released => {
                        if std::mem::take(&mut pane.mouse_down) {
                            self.pointer(i, mouse(PointerPhase::Up, at).with_modifiers(m));
                        }
                    }
                }
            }
            #[cfg(all(windows, feature = "native-menu"))]
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                if let (Some(m), Some(a)) = (&self.panes[i].menu, &self.panes[i].area) {
                    m.sync(a);
                    m.popup();
                }
            }
            WindowEvent::Touch(t) => {
                let pane = &mut self.panes[i];
                let id = t.id + 1;
                let at = pane.area_point(pane.logical(t.location));
                let phase = match t.phase {
                    TouchPhase::Started => PointerPhase::Down,
                    TouchPhase::Moved => PointerPhase::Move,
                    TouchPhase::Ended => PointerPhase::Up,
                    TouchPhase::Cancelled => PointerPhase::Cancel,
                };
                let pressure = t.force.map(|f| match f {
                    Force::Normalized(p) => p,
                    f @ Force::Calibrated { .. } => f.normalized(),
                });
                if phase == PointerPhase::Down {
                    // A press that reports a force on Windows is Windows Ink.
                    let kind = if cfg!(windows) && pressure.is_some() {
                        PointerKind::Pen
                    } else {
                        PointerKind::Touch
                    };
                    pane.touches.retain(|(i, _)| *i != id);
                    pane.touches.push((id, kind));
                }
                let kind = pane
                    .touches
                    .iter()
                    .find(|(i, _)| *i == id)
                    .map_or(PointerKind::Touch, |(_, k)| *k);
                if matches!(phase, PointerPhase::Up | PointerPhase::Cancel) {
                    pane.touches.retain(|(i, _)| *i != id);
                }
                let mut s = PointerSample::new(PointerId(id), kind, phase, at);
                s.pressure = pressure;
                self.pointer(i, s);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let pane = &self.panes[i];
                let cursor = pane.area_point(pane.cursor);
                let scale = pane.scale();
                let (ctrl, shift) = (pane.mods.control_key(), pane.mods.shift_key());
                let step = stavro_graphics_demo::interact::SCROLL_STEP;
                match delta {
                    MouseScrollDelta::LineDelta(x, y) if !ctrl => {
                        let (x, y) = if shift && x == 0. { (y, 0.) } else { (x, y) };
                        self.send(
                            i,
                            Event::Scroll {
                                delta: Point(-f64::from(x) * step, -f64::from(y) * step),
                            },
                        );
                    }
                    MouseScrollDelta::PixelDelta(p) if !ctrl => self.send(
                        i,
                        Event::Pan {
                            delta: Point(p.x / scale, p.y / scale),
                        },
                    ),
                    MouseScrollDelta::LineDelta(_, y) => self.send(
                        i,
                        Event::Zoom {
                            anchor: cursor,
                            factor: WHEEL_ZOOM_STEP.powf(f64::from(y)),
                        },
                    ),
                    MouseScrollDelta::PixelDelta(p) => self.send(
                        i,
                        Event::Zoom {
                            anchor: cursor,
                            factor: WHEEL_ZOOM_STEP.powf(p.y / scale / WHEEL_PAN_LINE),
                        },
                    ),
                }
            }
            WindowEvent::PinchGesture { delta, .. } => {
                let pane = &self.panes[i];
                let anchor = pane.area_point(pane.cursor);
                self.send(
                    i,
                    Event::Zoom {
                        anchor,
                        factor: 1. + delta,
                    },
                );
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.smoke.is_some() {
            smoke::about_to_wait(self, el);
        } else if !self.panes.is_empty() {
            el.set_control_flow(ControlFlow::Wait);
        }
    }
}

/// One frame on the GPU, up to presenting it: make the shared context
/// current on this window, refresh the area's caches as render targets of
/// that context, draw what changed of the strip and of the area (translated
/// below the strip and clipped to it), or `given` in place
/// of the changes the area knows of (a check). `seen` is
/// the strip's look as last drawn.
#[cfg(any(windows, target_os = "linux"))]
#[allow(clippy::too_many_arguments)]
fn draw_gpu(
    gl: &mut GlWindow,
    book: &FontBook,
    toolbar: &Toolbar,
    area: &mut ChartArea,
    strip: bool,
    top: f64,
    (w, h): (u32, u32),
    scale: f64,
    seen: &mut Vec<(bool, bool)>,
    given: Option<Damage>,
) -> Result<(), String> {
    gl.make_current()?;
    gl.resize(w, h, scale)?;
    let surface = gl.surface();
    let cached = surface.offscreen_stats().renders;
    area.refresh_caches(&mut surface.offscreen(book))?;
    let (aw, ah) = area.size();
    let width = f64::from(w) / scale;
    let below = Affine::translate(0., top);
    // Taken once the caches are fresh. If the frame then fails, the surface
    // forgets the one it kept, and draws the next one whole.
    let damage = match given {
        Some(Damage::All) => {
            area.take_damage(); // A whole frame shows it.
            Damage::All
        }
        Some(part) => part,
        None => area.take_damage(),
    };
    let mut damage = damage.mapped(below).within(Rect(0., top, aw, ah));
    if surface.offscreen_stats().renders != cached {
        damage = Damage::All;
    }
    let look = toolbar.look(area.chart().ink());
    if look != *seen {
        *seen = look;
        damage = damage.union(Damage::rect(Rect(0., 0., width, top), 0.));
    }
    surface
        .paint(BACKDROP, book, damage, |p| {
            if strip && top > 0. {
                p.save();
                p.clip(Rect(0., 0., width, top));
                toolbar.render(p, width, area.chart().ink());
                p.restore();
            }
            p.save();
            p.transform(Transform {
                offset: Point(0., top),
                scale: 1.,
            });
            p.clip(Rect(0., 0., aw, ah));
            area.render(p);
            p.restore();
        })
        .map(|_| ())
        .map_err(|e| format!("paint errors: {e:?}"))
}

/// One frame on the CPU: the strip (`top_px` high, redrawn when a button
/// looks different) and what the area changed, copied into the window's
/// softbuffer. Returns the pixels presented.
#[allow(clippy::too_many_arguments)]
fn paint_cpu(
    cpu: &mut CpuPane,
    book: &FontBook,
    toolbar: &Toolbar,
    area: &mut ChartArea,
    top_px: u32,
    size: (NonZeroU32, NonZeroU32),
    scale: f64,
    seen: &mut Vec<(bool, bool)>,
) -> Result<u64, String> {
    let w = size.0.get();
    let mut changed = Vec::new();
    let look = toolbar.look(area.chart().ink());
    if top_px > 0 {
        // Forgotten until the frame was presented.
        let same = std::mem::take(seen) == look;
        let damage = if same { Damage::NONE } else { Damage::All };
        let ink = area.chart().ink();
        let painted = cpu
            .strip
            .paint((w, top_px), scale, BACKDROP, book, damage, |p| {
                toolbar.render(p, f64::from(w) / scale, ink)
            })
            .map_err(|e| format!("strip: {e}"))?;
        changed.extend(painted);
    }
    let frame = area.render_rgba()?;
    changed.extend(frame.painted.map(|r| PixelRect {
        y: r.y + top_px,
        ..r
    }));
    let presented = cpu.presenter.present(&Contents {
        size,
        backdrop: BACKDROP,
        parts: &[
            Part {
                data: cpu.strip.data(),
                size: (w, top_px),
                at: (0, 0),
            },
            Part {
                data: frame.data,
                size: (frame.width, frame.height),
                at: (0, top_px),
            },
        ],
        changed: &changed,
        serial: frame.serial,
    })?;
    *seen = look;
    Ok(presented)
}

fn mouse(phase: PointerPhase, at: Point) -> PointerSample {
    PointerSample::new(PointerId(0), PointerKind::Mouse, phase, at)
}
