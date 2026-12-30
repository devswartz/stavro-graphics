//! The drawing area: a custom `gtk::Widget` that owns one engine area,
//! draws its CPU frame as tiled `gdk::MemoryTexture`s in `snapshot` (only
//! the tiles that changed get a new texture; see `tiles.rs`), translates
//! GTK input into portable events, and asks the frame clock for ticks only
//! while the view wants frames (an idle area has no tick callback).
//!
//! Input:
//! - `GestureDrag` (primary button) for the mouse and touch; a stylus is
//!   left to `GestureStylus`, which reports pressure, tilt and the
//!   coalesced backlog of each motion.
//! - `GestureZoom` (two-finger pinch) with its focal point.
//! - `EventControllerScroll`: a wheel notch (`ScrollUnit::Wheel`) scrolls by
//!   the view's step, or zooms about the pointer with Ctrl; a touchpad
//!   (`ScrollUnit::Surface`) pans by its exact delta and flings on
//!   `decelerate`.
//! - `EventControllerKey` on the area itself, so keys arrive only while the
//!   area has keyboard focus; a key the view does not use propagates, so the
//!   window's accelerators and focus navigation still get it.
//! - `IMMulticontext` (see `ime.rs`), attached to the key controller only
//!   while the view has a text target: typed and composed text, the preedit,
//!   the surrounding text and the candidate window's place.
//! - `EventControllerFocus`: losing focus cancels every captured contact.

use crate::access;
use crate::ime::Ime;
use crate::tiles::{self, Tiles};
use gtk::glib::subclass::Signal;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};
use stavro_application::access::{AccessAction, AccessId};
use stavro_application::area::DisposeReport;
use stavro_application::{
    Event, Modifiers, PointerId, PointerKind, PointerPhase, PointerSample, Reply, Tilt,
};
use stavro_graphics::Point;
use stavro_graphics_chart::area::{AreaLayout, ChartArea, ControlState};
use stavro_graphics_chart::commands::{Command, CommandState};
use stavro_graphics_skia::FontBook;
use std::cell::{Cell, RefCell};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

thread_local! {
    static BOOK: RefCell<Option<FontBook>> = const { RefCell::new(None) };
    static LAST_DISPOSE: RefCell<Option<DisposeReport>> = const { RefCell::new(None) };
    static WIDGETS: Cell<usize> = const { Cell::new(0) };
}

/// The bundled faces, loaded once per process and shared by every area.
pub fn book() -> Result<FontBook, String> {
    BOOK.with(|b| {
        let mut b = b.borrow_mut();
        if b.is_none() {
            *b = Some(
                stavro_graphics_skia::fonts::bundled::book()
                    .map_err(|e| format!("bundled fonts: {e}"))?,
            );
        }
        Ok(b.clone().expect("loaded above"))
    })
}

/// The report of the most recent area disposal on this thread.
pub fn last_dispose() -> Option<DisposeReport> {
    LAST_DISPOSE.with(|d| *d.borrow())
}

/// Area widgets alive (constructed and not yet finalized).
pub fn widgets_alive() -> usize {
    WIDGETS.with(Cell::get)
}

/// One process-wide monotonic origin for every area's `now`.
pub fn now() -> Duration {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed()
}

const WHEEL_ZOOM_STEP: f64 = 1.1;
const WHEEL_PAN_LINE: f64 = 24.;

/// Gestures whose first input is kept with its parts.
const FIRST_INPUTS: usize = 16;

/// One latency sample by part, microseconds: values the frame has read
/// anyway, stored raw. The smoke run formats them after its gestures.
#[derive(Debug, Clone, Copy)]
pub struct InputSample {
    /// The latency: from the input's event time to the after-paint.
    pub total_us: u64,
    /// The frame's time as in `frame_micros`, and Stavro's share of it.
    pub work_us: u64,
    pub own_us: u64,
    /// The input handlers' part of `own_us`.
    pub handlers_us: u64,
    /// The frame's renders: a range of `render_micros`.
    pub renders: (usize, usize),
}

/// A gesture's name ("" before the first one) and its first sample.
#[derive(Debug, Default, Clone, Copy)]
pub struct FirstInput {
    pub name: &'static str,
    pub sample: Option<InputSample>,
}

/// Counters the smoke run reads.
#[derive(Debug, Default, Clone)]
pub struct AreaCounters {
    /// Key presses delivered to the area's key controller.
    pub keys: u64,
    /// Tick callbacks delivered (frames the view asked for).
    pub ticks: u64,
    /// Frames rendered into a texture.
    pub renders: u64,
    /// Wall time of each render (CPU raster plus texture), microseconds.
    pub render_micros: Vec<u64>,
    /// The engine's share of each render (`render_rgba`: raster and read
    /// back into its RGBA buffer), microseconds; the rest is the host's
    /// tiles: comparing them with the frame and rebuilding the changed ones.
    pub raster_micros: Vec<u64>,
    /// Each render's tile update: grid tiles changed, tiles in the grid,
    /// textures made, and whether the frame is now presented as tiles.
    pub tiles: Vec<tiles::Update>,
    /// Pointer samples sent.
    pub pointer_samples: u64,
    /// Tick callbacks installed.
    pub tick_installs: u64,
    /// Frames the frame clock painted after a render of this area.
    pub presents: u64,
    /// When the area was made and when its first frame was presented.
    pub created: Option<Instant>,
    pub first_present: Option<Instant>,
    /// Frame time: from the first work of a frame (input delivery or a
    /// tick) to the frame clock's after-paint, microseconds.
    pub frame_micros: Vec<u64>,
    /// Input latency: (gesture, microseconds) from the input's event time
    /// (the X server's monotonic milliseconds) to the after-paint of the
    /// frame that shows it.
    pub latencies: Vec<(u64, u64)>,
    /// Inputs whose event time was not on the monotonic clock (measured
    /// from delivery instead).
    pub latency_from_delivery: u64,
    /// From the first input (or tick) of a frame to its after-paint,
    /// including the wait for the frame clock (reported, not budgeted).
    pub input_to_present_micros: Vec<u64>,
    /// Stavro's own share of each frame in `frame_micros` (input handlers,
    /// `frame(t)` in the tick, render into the RGBA buffer and the texture),
    /// microseconds; the rest of the frame is GTK/GSK (layout, snapshot,
    /// the GSK renderer and the swap).
    pub frame_own_micros: Vec<u64>,
    /// Stavro's own share of the frame each latency sample closed on,
    /// microseconds (parallel to `latencies`).
    pub latency_own_micros: Vec<u64>,
    /// The first sample of each gesture, by gesture. In place, so that
    /// storing one allocates nothing.
    pub first_inputs: [FirstInput; FIRST_INPUTS],
    /// How many of `render_micros` earlier frames have presented.
    pub renders_presented: usize,
    /// First-frame timeline: area realized, first render began and ended,
    /// the frame clock frame of the first present began.
    pub realized: Option<Instant>,
    pub first_render: Option<(Instant, Instant)>,
    pub first_clock_frame: Option<Instant>,
}

impl AreaCounters {
    /// Record the input a frame showed.
    pub fn close_input(&mut self, gesture: u64, sample: InputSample) {
        self.latencies.push((gesture, sample.total_us));
        self.latency_own_micros.push(sample.own_us);
        if let Some(f) = self.first_inputs.get_mut(gesture as usize) {
            f.sample.get_or_insert(sample);
        }
    }
}

/// Microseconds on the monotonic clock (the X server's time base on Linux).
fn mono_us() -> i64 {
    glib::monotonic_time()
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct StavroArea {
        pub core: RefCell<Option<ChartArea>>,
        pub tiles: RefCell<Tiles>,
        pub stale: Cell<bool>,
        pub tick: RefCell<Option<gtk::TickCallbackId>>,
        pub cursor: Cell<(f64, f64)>,
        pub drag_start: Cell<(f64, f64)>,
        pub drag_kind: Cell<Option<PointerKind>>,
        pub zoom_last: Cell<f64>,
        pub counters: RefCell<AreaCounters>,
        pub error: RefCell<Option<String>>,
        pub access: RefCell<access::Nodes>,
        pub scale_handler: RefCell<Option<(gdk::Surface, glib::SignalHandlerId)>>,
        pub paint_handler: RefCell<Option<(gdk::FrameClock, glib::SignalHandlerId)>>,
        /// The gesture the next inputs belong to (set by the smoke run).
        pub gesture: Cell<u64>,
        /// The oldest input not yet presented (monotonic µs).
        pub pending_input: Cell<Option<i64>>,
        /// The pending input, once rendered (waiting for after-paint).
        pub rendered_input: Cell<Option<(u64, i64)>>,
        pub frame_began: Cell<Option<Instant>>,
        pub rendered: Cell<bool>,
        /// The input handler now running (from delivery to the end of its
        /// reply), and the handler time not yet counted in a frame.
        pub input_began: Cell<Option<Instant>>,
        pub input_work: Cell<Duration>,
        /// Stavro's own work in the current clock frame (tick and render).
        pub own_work: Cell<Duration>,
        /// The frame clock's current frame began (its before-paint phase).
        pub clock_frame: Cell<Option<Instant>>,
        pub update_handler: RefCell<Option<(gdk::FrameClock, Vec<glib::SignalHandlerId>)>>,
        pub ime: std::cell::OnceCell<Ime>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for StavroArea {
        const NAME: &'static str = "StavroArea";
        type Type = super::StavroArea;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("stavro-area");
            klass.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for StavroArea {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            // "changed": the controls' state may have changed.
            SIGNALS.get_or_init(|| vec![Signal::builder("changed").build()])
        }

        fn constructed(&self) {
            self.parent_constructed();
            WIDGETS.with(|w| w.set(w.get() + 1));
            let area = self.obj();
            area.set_focusable(true);
            area.set_can_focus(true);
            area.set_focus_on_click(true);
            area.set_hexpand(true);
            area.set_vexpand(true);
            area.set_overflow(gtk::Overflow::Hidden);
            area.update_property(&[
                gtk::accessible::Property::Label("Drawing area"),
                gtk::accessible::Property::Description(
                    "Stavro Graphics page: chart, cards and ink",
                ),
            ]);
            area.install_controllers();
        }

        fn dispose(&self) {
            if let Some(id) = self.tick.take() {
                id.remove();
            }
            if let Some((surface, id)) = self.scale_handler.take() {
                surface.disconnect(id);
            }
            if let Some((clock, id)) = self.paint_handler.take() {
                clock.disconnect(id);
            }
            if let Some((clock, ids)) = self.update_handler.take() {
                for id in ids {
                    clock.disconnect(id);
                }
            }
            if let Some(ime) = self.ime.get() {
                ime.client(None);
            }
            self.access.borrow_mut().clear();
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
            self.tiles.borrow_mut().clear();
            if let Some(core) = self.core.take() {
                let report = core.dispose();
                LAST_DISPOSE.with(|d| d.replace(Some(report)));
            }
        }
    }

    impl Drop for StavroArea {
        fn drop(&mut self) {
            WIDGETS.with(|w| w.set(w.get() - 1));
        }
    }

    impl WidgetImpl for StavroArea {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            match orientation {
                gtk::Orientation::Horizontal => (320, 1000, -1, -1),
                _ => (200, 600, -1, -1),
            }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            let area = self.obj();
            let scale = area.device_scale();
            let resized = {
                let mut core = self.core.borrow_mut();
                match core.as_mut() {
                    Some(c) => {
                        if c.scale() != scale {
                            c.set_scale(scale);
                        }
                        c.resize(f64::from(width), f64::from(height))
                            .map_err(|e| format!("re-layout: {e}"))
                    }
                    None => Ok(()),
                }
            };
            if let Err(e) = resized {
                area.fail(e);
            }
            self.stale.set(true);
            access::sync(&area);
            access::allocate(&area);
            area.emit_by_name::<()>("changed", &[]);
        }

        fn realize(&self) {
            self.parent_realize();
            let area = self.obj();
            if let Some(ime) = self.ime.get() {
                ime.client(Some(area.upcast_ref()));
            }
            self.counters
                .borrow_mut()
                .realized
                .get_or_insert_with(Instant::now);
            if let Some(surface) = area.native().and_then(|n| n.surface()) {
                let weak = area.downgrade();
                let id = surface.connect_scale_notify(move |_| {
                    if let Some(a) = weak.upgrade() {
                        a.scale_changed();
                    }
                });
                self.scale_handler.replace(Some((surface, id)));
            }
            if let Some(clock) = area.frame_clock() {
                let weak = area.downgrade();
                let id = clock.connect_after_paint(move |_| {
                    if let Some(a) = weak.upgrade() {
                        a.presented();
                    }
                });
                self.paint_handler.replace(Some((clock.clone(), id)));
                // A frame begins at before-paint, which the clock emits ahead
                // of update, layout and paint in every frame. (A handler on
                // layout or paint runs after GDK's own, connected when the
                // surface was made, so a plain redraw's snapshot, GSK render
                // and swap would already be over when it ran.)
                let weak = area.downgrade();
                let id = clock.connect_before_paint(move |_| {
                    if let Some(a) = weak.upgrade() {
                        let f = &a.imp().clock_frame;
                        f.set(Some(f.get().unwrap_or_else(Instant::now)));
                    }
                });
                self.update_handler.replace(Some((clock, vec![id])));
            }
        }

        fn unrealize(&self) {
            if let Some(ime) = self.ime.get() {
                ime.client(None);
            }
            if let Some((surface, id)) = self.scale_handler.take() {
                surface.disconnect(id);
            }
            if let Some((clock, id)) = self.paint_handler.take() {
                clock.disconnect(id);
            }
            if let Some((clock, ids)) = self.update_handler.take() {
                for id in ids {
                    clock.disconnect(id);
                }
            }
            self.parent_unrealize();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let area = self.obj();
            let (w, h) = (f64::from(area.width()), f64::from(area.height()));
            if w <= 0. || h <= 0. {
                return;
            }
            let redraw = self
                .core
                .borrow_mut()
                .as_mut()
                .is_some_and(|c| c.take_redraw());
            if redraw || self.stale.get() || self.tiles.borrow().is_empty() {
                area.render();
            }
            self.tiles.borrow().append(snapshot, w, h);
            // The frame is opaque (`BACKDROP`).
            if let (Some(window), Some((x, y))) = (
                area.root().and_downcast::<gtk::Window>(),
                area.surface_origin(),
            ) {
                crate::window::declare_opaque(&window, (x, y, w, h));
            }
        }
    }
}

glib::wrapper! {
    pub struct StavroArea(ObjectSubclass<imp::StavroArea>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl StavroArea {
    pub fn new() -> Result<Self, String> {
        Self::with_layout(AreaLayout::default())
    }

    /// An area whose page is laid out as `layout` says (kept across resizes).
    pub fn with_layout(layout: AreaLayout) -> Result<Self, String> {
        let area: Self = glib::Object::new();
        let core = ChartArea::with_layout((1000., 600.), 1., book()?, layout)
            .map_err(|e| format!("chart: {e}"))?;
        area.imp().core.replace(Some(core));
        area.imp().counters.borrow_mut().created = Some(Instant::now());
        area.sync_access();
        Ok(area)
    }

    /// Run `f` on the engine area (None after disposal).
    pub fn with_core<R>(&self, f: impl FnOnce(&mut ChartArea) -> R) -> Option<R> {
        self.imp().core.borrow_mut().as_mut().map(f)
    }

    pub fn counters(&self) -> AreaCounters {
        self.imp().counters.borrow().clone()
    }

    pub fn take_error(&self) -> Option<String> {
        self.imp().error.take()
    }

    pub fn controls(&self) -> Option<ControlState> {
        self.with_core(|c| c.controls())
    }

    pub fn command_state(&self, command: Command) -> Option<CommandState> {
        self.with_core(|c| c.command_state(command))
    }

    /// True if the focused text takes this accelerator (see `window.rs`).
    pub fn takes_shortcut(&self, key: &str, m: Modifiers) -> bool {
        self.with_core(|c| c.takes_shortcut(key, m))
            .unwrap_or(false)
    }

    fn fail(&self, e: String) {
        eprintln!("stavro-graphics-gtk: {e}");
        self.imp().error.borrow_mut().get_or_insert(e);
    }

    /// Pixels per logical unit: the surface's fractional scale where GDK
    /// reports one (GTK 4.12+), else the integer scale factor.
    pub fn device_scale(&self) -> f64 {
        self.native()
            .and_then(|n| n.surface())
            .map(|s| s.scale())
            .filter(|s| *s > 0.)
            .unwrap_or_else(|| f64::from(self.scale_factor()))
    }

    /// The area's origin in its surface, logical units (None before it is
    /// in a realized native).
    fn surface_origin(&self) -> Option<(f64, f64)> {
        let native = self.native()?;
        let p = self.compute_point(&native, &graphene::Point::zero())?;
        let (sx, sy) = native.surface_transform();
        Some((f64::from(p.x()) + sx, f64::from(p.y()) + sy))
    }

    fn scale_changed(&self) {
        let scale = self.device_scale();
        self.with_core(|c| {
            if c.scale() != scale {
                c.set_scale(scale)
            }
        });
        self.imp().stale.set(true);
        self.queue_draw();
    }

    fn render(&self) {
        const _: () = assert!(stavro_application::area::BACKDROP[3] == 255);
        let imp = self.imp();
        let began = Instant::now();
        let scale = self.device_scale();
        let (w, h) = (f64::from(self.width()), f64::from(self.height()));
        let origin = self.surface_origin();
        let made = {
            let mut core = imp.core.borrow_mut();
            let Some(core) = core.as_mut() else { return };
            if core.scale() != scale {
                core.set_scale(scale);
            }
            let frame = core.render_rgba();
            let rastered = began.elapsed();
            frame.map(|f| {
                // Tiles only where the frame maps 1:1 onto device pixels;
                // elsewhere one texture, drawn exactly as before.
                let whole =
                    !origin.is_some_and(|o| tiles::one_to_one(f.width, f.height, w, h, scale, o));
                let update = imp
                    .tiles
                    .borrow_mut()
                    .update(f.data, f.width, f.height, whole);
                (update, rastered)
            })
        };
        match made {
            Ok((update, rastered)) => {
                imp.stale.set(false);
                imp.rendered.set(true);
                if let Some(t) = imp.pending_input.take() {
                    imp.rendered_input.set(Some((imp.gesture.get(), t)));
                }
                let took = began.elapsed();
                imp.own_work.set(imp.own_work.get() + took);
                let mut c = imp.counters.borrow_mut();
                c.renders += 1;
                c.render_micros.push(took.as_micros() as u64);
                c.raster_micros.push(rastered.as_micros() as u64);
                c.tiles.push(update);
                c.first_render.get_or_insert((began, began + took));
            }
            Err(e) => self.fail(e),
        }
    }

    /// The frame clock painted: close the frame and the input it showed.
    fn presented(&self) {
        let imp = self.imp();
        let clock = imp.clock_frame.take();
        let own_tick = imp.own_work.take();
        if !imp.rendered.replace(false) {
            return;
        }
        let now = Instant::now();
        let mut c = imp.counters.borrow_mut();
        c.presents += 1;
        c.first_present.get_or_insert(now);
        // Frame time as M10 defines it: the frame's own work, from input
        // delivery and frame(t) through render and presentation. In GTK the
        // input is handled on delivery and the frame runs at the next clock
        // frame, so it is the handlers' time plus before-paint → after-paint; the
        // wait between them is counted in input latency, not here.
        let clock = clock.unwrap_or(now);
        c.first_clock_frame.get_or_insert(clock);
        let input = imp.input_work.take();
        let work = now.duration_since(clock) + input;
        let own = input + own_tick;
        c.frame_micros.push(work.as_micros() as u64);
        c.frame_own_micros.push(own.as_micros() as u64);
        if let Some(began) = imp.frame_began.take() {
            c.input_to_present_micros
                .push(now.duration_since(began).as_micros() as u64);
        }
        let renders = (c.renders_presented, c.render_micros.len());
        c.renders_presented = renders.1;
        if let Some((gesture, at)) = imp.rendered_input.take() {
            let sample = InputSample {
                total_us: (mono_us() - at).max(0) as u64,
                work_us: work.as_micros() as u64,
                own_us: own.as_micros() as u64,
                handlers_us: input.as_micros() as u64,
                renders,
            };
            c.close_input(gesture, sample);
        }
    }

    /// Start a new gesture for the latency split (first vs steady).
    pub fn begin_gesture(&self, name: &'static str) {
        let g = &self.imp().gesture;
        g.set(g.get() + 1);
        let mut c = self.imp().counters.borrow_mut();
        if let Some(f) = c.first_inputs.get_mut(g.get() as usize) {
            f.name = name;
        }
    }

    /// An input arrived with GDK event time `event_ms` (0 if unknown).
    pub(crate) fn stamp(&self, event_ms: u32) {
        let imp = self.imp();
        let now = mono_us();
        imp.input_began.set(Some(Instant::now()));
        imp.frame_began
            .set(Some(imp.frame_began.get().unwrap_or_else(Instant::now)));
        if imp.pending_input.get().is_some() || imp.rendered_input.get().is_some() {
            return;
        }
        // X server time is CLOCK_MONOTONIC in milliseconds, truncated to 32 bits.
        let now_ms = (now / 1000) as u32;
        let age_ms = now_ms.wrapping_sub(event_ms);
        let at = if event_ms != 0 && age_ms < 10_000 {
            now - i64::from(age_ms) * 1000
        } else {
            imp.counters.borrow_mut().latency_from_delivery += 1;
            now
        };
        imp.pending_input.set(Some(at));
    }

    /// Forget an input that the area did not take.
    fn unstamp(&self) {
        let imp = self.imp();
        imp.input_began.take();
        if !imp.stale.get() && imp.tick.borrow().is_none() {
            imp.pending_input.take();
            imp.frame_began.take();
        }
    }

    /// Act on a reply: repaint, schedule frames, update the controls.
    pub fn after(&self, reply: Reply) {
        let imp = self.imp();
        let (redraw, frames) = match imp.core.borrow_mut().as_mut() {
            Some(c) => (c.take_redraw() || reply.redraw, c.wants_frame()),
            None => return,
        };
        if redraw {
            imp.stale.set(true);
            self.queue_draw();
        } else if !frames && !imp.stale.get() {
            // Nothing to show for this input: it opens no frame.
            imp.pending_input.take();
            imp.frame_began.take();
        }
        if frames {
            self.ensure_ticking();
        }
        self.sync_access();
        self.sync_ime();
        self.emit_by_name::<()>("changed", &[]);
        if let Some(began) = imp.input_began.take() {
            if redraw || frames || imp.stale.get() {
                imp.input_work.set(imp.input_work.get() + began.elapsed());
            }
        }
    }

    /// Install a tick callback if none is running. It delivers frames while
    /// the view wants them and removes itself when it stops asking.
    fn ensure_ticking(&self) {
        let imp = self.imp();
        if imp.tick.borrow().is_some() {
            return;
        }
        imp.counters.borrow_mut().tick_installs += 1;
        let id = self.add_tick_callback(|area, _clock| {
            let imp = area.imp();
            imp.counters.borrow_mut().ticks += 1;
            imp.frame_began
                .set(Some(imp.frame_began.get().unwrap_or_else(Instant::now)));
            let began = Instant::now();
            let more = area
                .with_core(|c| {
                    c.frame(now());
                    c.wants_frame()
                })
                .unwrap_or(false);
            imp.own_work.set(imp.own_work.get() + began.elapsed());
            imp.stale.set(true);
            area.queue_draw();
            if more {
                glib::ControlFlow::Continue
            } else {
                imp.tick.take();
                area.sync_access();
                area.emit_by_name::<()>("changed", &[]);
                glib::ControlFlow::Break
            }
        });
        imp.tick.replace(Some(id));
    }

    /// True while a tick callback is installed.
    pub fn ticking(&self) -> bool {
        self.imp().tick.borrow().is_some()
    }

    pub fn command(&self, command: Command) {
        if let Some(r) = self.with_core(|c| c.command(command, now())) {
            self.after(r);
        }
    }

    pub fn send(&self, event: Event<'_>) -> Reply {
        let r = self
            .with_core(|c| c.input(event, now()))
            .unwrap_or_default();
        self.after(r);
        r
    }

    pub fn pointer(&self, sample: PointerSample) -> Reply {
        self.imp().counters.borrow_mut().pointer_samples += 1;
        let r = self
            .with_core(|c| c.input(Event::Pointer(sample), now()))
            .unwrap_or_default();
        self.after(r);
        r
    }

    /// A key the area received while focused. Returns whether it was used.
    pub fn key(&self, key: &str, m: Modifiers) -> bool {
        self.imp().counters.borrow_mut().keys += 1;
        let r = self.with_core(|c| c.key(key, m, now())).unwrap_or_default();
        self.after(r);
        r.handled
    }

    /// Run an accessible node's action (from AT-SPI).
    pub fn access_action(&self, id: AccessId, action: AccessAction) {
        if let Some(r) = self.with_core(|c| c.access_action(id, action, now())) {
            self.after(r);
        }
    }

    /// The input method follows the view's text target.
    fn sync_ime(&self) {
        if let Some(ime) = self.imp().ime.get() {
            let target = self.with_core(|c| c.text_target()).flatten();
            ime.sync(target.as_ref(), self.has_focus());
        }
    }

    /// The area's input method (the smoke run speaks to it).
    pub fn ime(&self) -> &Ime {
        self.imp().ime.get().expect("made with the controllers")
    }

    fn sync_access(&self) {
        if access::sync(self) {
            self.queue_allocate();
        }
    }

    fn modifiers(state: gdk::ModifierType) -> Modifiers {
        Modifiers {
            shift: state.contains(gdk::ModifierType::SHIFT_MASK),
            alt: state.contains(gdk::ModifierType::ALT_MASK),
            command: state.contains(gdk::ModifierType::CONTROL_MASK),
        }
    }

    fn install_controllers(&self) {
        // Mouse and touch: the primary button or one finger.
        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |g, x, y| {
                area.stamp(g.current_event_time());
                let kind = match g.current_event_device().map(|d| d.source()) {
                    Some(gdk::InputSource::Pen) => {
                        // The stylus gesture reports pens with their axes.
                        g.set_state(gtk::EventSequenceState::Denied);
                        return;
                    }
                    Some(gdk::InputSource::Touchscreen) => PointerKind::Touch,
                    _ => PointerKind::Mouse,
                };
                if !area.has_focus() {
                    area.grab_focus();
                }
                let imp = area.imp();
                imp.drag_start.set((x, y));
                imp.drag_kind.set(Some(kind));
                let m = Self::modifiers(g.current_event_state());
                area.pointer(contact(kind, PointerPhase::Down, Point(x, y)).with_modifiers(m));
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |g, dx, dy| {
                area.stamp(g.current_event_time());
                let imp = area.imp();
                let Some(kind) = imp.drag_kind.get() else {
                    return;
                };
                let (x, y) = imp.drag_start.get();
                let m = Self::modifiers(g.current_event_state());
                area.pointer(
                    contact(kind, PointerPhase::Move, Point(x + dx, y + dy)).with_modifiers(m),
                );
            }
        ));
        drag.connect_drag_end(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |g, dx, dy| {
                area.stamp(g.current_event_time());
                let imp = area.imp();
                let Some(kind) = imp.drag_kind.take() else {
                    return;
                };
                let (x, y) = imp.drag_start.get();
                let m = Self::modifiers(g.current_event_state());
                area.pointer(
                    contact(kind, PointerPhase::Up, Point(x + dx, y + dy)).with_modifiers(m),
                );
                if kind == PointerKind::Touch {
                    area.ime().show_keyboard(g.current_event().as_ref());
                }
            }
        ));
        drag.connect_cancel(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_, _| {
                let imp = area.imp();
                if let Some(kind) = imp.drag_kind.take() {
                    let (x, y) = imp.drag_start.get();
                    area.pointer(contact(kind, PointerPhase::Cancel, Point(x, y)));
                }
            }
        ));
        self.add_controller(drag.clone());

        // Pen: pressure, tilt, eraser end and the coalesced backlog.
        let stylus = gtk::GestureStylus::new();
        let pen = move |g: &gtk::GestureStylus, phase: PointerPhase, x: f64, y: f64| {
            let mut s = PointerSample::new(PointerId(PEN_ID), PointerKind::Pen, phase, Point(x, y));
            s.pressure = g.axis(gdk::AxisUse::Pressure);
            s.tilt = tilt(g.axis(gdk::AxisUse::Xtilt), g.axis(gdk::AxisUse::Ytilt));
            s.eraser = g
                .device_tool()
                .is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
            s
        };
        stylus.connect_down(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |g, x, y| {
                area.stamp(g.current_event_time());
                if !area.has_focus() {
                    area.grab_focus();
                }
                area.pointer(pen(g, PointerPhase::Down, x, y));
            }
        ));
        stylus.connect_motion(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |g, x, y| {
                area.stamp(g.current_event_time());
                // Older samples first, in order (coalesced by the OS).
                if let Some(log) = g.backlog() {
                    let n = log.len();
                    for tc in log.iter().take(n.saturating_sub(1)) {
                        let a = tc.axes();
                        let flags = tc.flags();
                        let mut s = pen(g, PointerPhase::Move, a[1], a[2]);
                        if flags.contains(gdk::AxisFlags::PRESSURE) {
                            s.pressure = Some(a[3]);
                        }
                        if flags.contains(gdk::AxisFlags::X) && flags.contains(gdk::AxisFlags::Y) {
                            area.pointer(s);
                        }
                    }
                }
                area.pointer(pen(g, PointerPhase::Move, x, y));
            }
        ));
        stylus.connect_up(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |g, x, y| {
                area.stamp(g.current_event_time());
                area.pointer(pen(g, PointerPhase::Up, x, y));
            }
        ));
        self.add_controller(stylus);

        // Two-finger pinch: the gesture's own fractional factor about its
        // focal point.
        let zoom = gtk::GestureZoom::new();
        zoom.connect_begin(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_, _| area.imp().zoom_last.set(1.)
        ));
        zoom.connect_scale_changed(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |g, scale| {
                area.stamp(g.current_event_time());
                let last = area.imp().zoom_last.replace(scale);
                if last > 0. && scale > 0. && scale != last {
                    let (x, y) = g.bounding_box_center().unwrap_or(area.imp().cursor.get());
                    area.send(Event::Zoom {
                        anchor: Point(x, y),
                        factor: scale / last,
                    });
                }
            }
        ));
        self.add_controller(zoom.clone());
        drag.group_with(&zoom);

        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_, x, y| area.imp().cursor.set((x, y))
        ));
        self.add_controller(motion);

        let scroll = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::BOTH_AXES | gtk::EventControllerScrollFlags::KINETIC,
        );
        scroll.connect_scroll(glib::clone!(
            #[weak(rename_to = area)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |c, dx, dy| {
                area.stamp(c.current_event_time());
                let ctrl = c
                    .current_event_state()
                    .contains(gdk::ModifierType::CONTROL_MASK);
                let (x, y) = area.imp().cursor.get();
                let anchor = Point(x, y);
                let step = stavro_graphics_chart::interact::SCROLL_STEP;
                let event = match (c.unit(), ctrl) {
                    (gdk::ScrollUnit::Wheel, false) => Event::Scroll {
                        delta: Point(dx * step, dy * step),
                    },
                    (gdk::ScrollUnit::Wheel, true) => Event::Zoom {
                        anchor,
                        factor: WHEEL_ZOOM_STEP.powf(-dy),
                    },
                    (_, false) => Event::Pan {
                        delta: Point(-dx, -dy),
                    },
                    (_, true) => Event::Zoom {
                        anchor,
                        factor: WHEEL_ZOOM_STEP.powf(-dy / WHEEL_PAN_LINE),
                    },
                };
                area.send(event);
                glib::Propagation::Stop
            }
        ));
        scroll.connect_decelerate(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_, vx, vy| {
                area.send(Event::PanEnd {
                    velocity: Point(-vx, -vy),
                });
            }
        ));
        self.add_controller(scroll);

        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = area)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |c, keyval, _code, state| {
                let Some(name) = key_name(keyval) else {
                    return glib::Propagation::Proceed;
                };
                area.stamp(c.current_event_time());
                if area.key(&name, Self::modifiers(state)) {
                    glib::Propagation::Stop
                } else {
                    area.unstamp();
                    glib::Propagation::Proceed
                }
            }
        ));
        let ime = Ime::new(self, &keys);
        self.add_controller(keys);
        let _ = self.imp().ime.set(ime);

        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_| {
                let r = area.with_core(|c| c.focus(true, now()));
                area.after(r.unwrap_or_default());
            }
        ));
        focus.connect_leave(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_| {
                area.imp().drag_kind.take();
                let r = area.with_core(|c| c.focus(false, now()));
                area.after(r.unwrap_or_default());
            }
        ));
        self.add_controller(focus);
    }
}

/// The pen's pointer id (the mouse is 0, touches 1 and up).
const PEN_ID: u64 = 1000;

fn contact(kind: PointerKind, phase: PointerPhase, at: Point) -> PointerSample {
    let id = if kind == PointerKind::Touch { 1 } else { 0 };
    PointerSample::new(PointerId(id), kind, phase, at)
}

/// GDK's X and Y tilt as altitude and azimuth. Wayland reports degrees;
/// X11 drivers report the axis normalised to -1..1, read as ±90°.
fn tilt(x: Option<f64>, y: Option<f64>) -> Option<Tilt> {
    let (x, y) = (x?, y?);
    let deg = |v: f64| if v.abs() <= 1. { v * 90. } else { v };
    let (tx, ty) = (deg(x).to_radians().tan(), deg(y).to_radians().tan());
    let r = tx.hypot(ty);
    Some(Tilt {
        altitude: if r == 0. {
            std::f64::consts::FRAC_PI_2
        } else {
            (1. / r).atan()
        },
        azimuth: ty.atan2(tx).rem_euclid(std::f64::consts::TAU),
    })
}

/// The portable name of a GDK key, as the other hosts send it.
pub fn key_name(keyval: gdk::Key) -> Option<String> {
    use gdk::Key as K;
    let named = match keyval {
        K::Up | K::KP_Up => "ArrowUp",
        K::Down | K::KP_Down => "ArrowDown",
        K::Left | K::KP_Left => "ArrowLeft",
        K::Right | K::KP_Right => "ArrowRight",
        K::Home | K::KP_Home => "Home",
        K::End | K::KP_End => "End",
        K::BackSpace => "Backspace",
        K::Delete | K::KP_Delete => "Delete",
        K::Return | K::KP_Enter | K::ISO_Enter => "Enter",
        K::Escape => "Escape",
        K::space => " ",
        _ => {
            let c = keyval.to_unicode().filter(|c| !c.is_control())?;
            return Some(c.to_string());
        }
    };
    Some(named.to_owned())
}
