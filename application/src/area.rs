//! [DrawingArea]: any [View] as one embeddable native control.
//!
//! A native host (a GTK4 `GtkDrawingArea`, a Win32 child window, an AppKit
//! `NSView`, a web `<canvas>`) owns one area per control and turns OS events
//! into these calls:
//!
//! | Host event | Call |
//! | --- | --- |
//! | resize, display change | [DrawingArea::resize], [DrawingArea::set_scale] |
//! | pointer, key, wheel, pinch | [DrawingArea::input] (pointer samples go through the shared [PointerRouter]) |
//! | input method | [DrawingArea::input] with [Event::Text], while [DrawingArea::text_target] is `Some` |
//! | focus in/out | [DrawingArea::focus] (focus-out cancels every contact and finishes a composition) |
//! | application command | [DrawingArea::apply] |
//! | frame callback | [DrawingArea::frame], only while [DrawingArea::wants_frame] |
//! | paint | [DrawingArea::render_rgba] (CPU) or [DrawingArea::render_with] (the host's surface) |
//! | accessibility | [DrawingArea::access_tree], [DrawingArea::access_action] |
//! | close | [DrawingArea::dispose] (dropping it is equally correct) |
//!
//! ## What a view may add
//!
//! [DrawingArea::new] takes any view as it is. A view that wants to know its
//! viewport, keeps offscreen caches or holds memory worth counting passes
//! [Hooks] to [DrawingArea::with_hooks]; the portable trait stays small.
//! Application commands, key routing and layout belong to the application,
//! which can wrap an area in its own type (the demo's `ChartArea` does).
//!
//! ## Resources
//!
//! Every area is counted in [live]: areas, CPU raster surfaces, offscreen
//! surfaces held by its caches, and the cache entries and bytes its view
//! reports. After [DrawingArea::dispose] or a drop, all of them return to
//! what they were before the area was created.

use crate::access::{AccessAction, AccessId, AccessTree};
use crate::pointers::PointerRouter;
use crate::session::{Session, Stats};
use crate::{Event, Reply, TextEdit, TextTarget, View};
use stavro_graphics::{Damage, Offscreen, OffscreenError, Painter, Rect, Rgba, WorkMeter};
use stavro_graphics_skia::{FontBook, OffscreenPool, OffscreenStats, PixelRect, RetainedFrame};
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The colour behind the view, until [DrawingArea::with_backdrop].
pub const BACKDROP: Rgba = [200, 200, 200, 255];

static AREAS: AtomicUsize = AtomicUsize::new(0);
static RASTER: AtomicUsize = AtomicUsize::new(0);
static OFFSCREEN: AtomicUsize = AtomicUsize::new(0);
static CACHE_ENTRIES: AtomicUsize = AtomicUsize::new(0);
static CACHE_BYTES: AtomicUsize = AtomicUsize::new(0);

/// Resources every [DrawingArea] in the process holds now.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LiveCounts {
    /// Drawing areas alive.
    pub areas: usize,
    /// CPU raster surfaces kept for [DrawingArea::render_rgba].
    pub raster_surfaces: usize,
    /// Offscreen surfaces held by the views' cached images.
    pub offscreen_surfaces: usize,
    /// Cache entries and bytes the views report ([Hooks::cache_usage]).
    pub cache_entries: usize,
    /// See [LiveCounts::cache_entries].
    pub cache_bytes: usize,
}

/// Resources every [DrawingArea] in the process holds now (thread-safe).
pub fn live() -> LiveCounts {
    LiveCounts {
        areas: AREAS.load(Ordering::SeqCst),
        raster_surfaces: RASTER.load(Ordering::SeqCst),
        offscreen_surfaces: OFFSCREEN.load(Ordering::SeqCst),
        cache_entries: CACHE_ENTRIES.load(Ordering::SeqCst),
        cache_bytes: CACHE_BYTES.load(Ordering::SeqCst),
    }
}

static EXCLUSIVE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Hold while judging [live] against a baseline: other code creating areas
/// on other threads (parallel tests) takes it too, so counts don't move
/// underneath the judge.
pub fn exclusive() -> std::sync::MutexGuard<'static, ()> {
    EXCLUSIVE.lock().unwrap_or_else(|e| e.into_inner())
}

fn adjust(counter: &AtomicUsize, from: usize, to: usize) {
    if to > from {
        counter.fetch_add(to - from, Ordering::SeqCst);
    } else if from > to {
        counter.fetch_sub(from - to, Ordering::SeqCst);
    }
}

/// What [DrawingArea::dispose] released and found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisposeReport {
    /// Wall time of the dispose.
    pub took: Duration,
    /// Offscreen surfaces still alive after the view was dropped (0 unless
    /// something outside the area kept an image).
    pub offscreen_left: usize,
    /// What the area held just before it was disposed.
    pub held: LiveCounts,
}

/// A frame of pixels from [DrawingArea::render_rgba].
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    /// Width in device pixels.
    pub width: u32,
    /// Height in device pixels.
    pub height: u32,
    /// RGBA, rows top first, `width * height * 4` bytes. Every pixel is
    /// opaque (the frame is drawn over an opaque backdrop), so the bytes
    /// are both premultiplied and unpremultiplied.
    pub data: &'a [u8],
    /// The pixels this render repainted, in up to two areas (perhaps empty);
    /// all others are the last frame's.
    pub painted: [PixelRect; 2],
    /// Counts the area's renders. A host that presents only `painted` must
    /// present the whole frame when this is not one more than the last frame
    /// it presented.
    pub serial: u64,
}

#[derive(Debug, Default, Clone, Copy)]
struct Held {
    raster: bool,
    offscreen: usize,
    entries: usize,
    bytes: usize,
}

/// Cache entries and bytes a view holds, for [live].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CacheUsage {
    /// Cached items.
    pub entries: usize,
    /// Their size as the view counts it.
    pub bytes: usize,
}

/// What an area asks of a view beyond the portable [View] trait. The default
/// does nothing, which is right for a view without caches or a viewport.
pub struct Hooks<V> {
    /// The part of the view the host shows, in view units: called once at
    /// creation and on every resize.
    pub set_view: fn(&mut V, Rect),
    /// Bring offscreen caches up to date before a paint, at a device scale.
    pub refresh_caches: fn(&mut V, &mut dyn Offscreen, f64) -> Result<(), OffscreenError>,
    /// What the view's own caches hold now.
    pub cache_usage: fn(&V) -> CacheUsage,
}

impl<V> Default for Hooks<V> {
    fn default() -> Self {
        Self {
            set_view: |_, _| {},
            refresh_caches: |_, _, _| Ok(()),
            cache_usage: |_| CacheUsage::default(),
        }
    }
}

/// A view as an embeddable control. See the module docs.
pub struct DrawingArea<V: View> {
    /// `None` only while the area is being released.
    session: Option<Session<V>>,
    hooks: Hooks<V>,
    router: PointerRouter,
    book: FontBook,
    size: (f64, f64),
    scale: f64,
    backdrop: Rgba,
    focused: bool,
    frame: RetainedFrame,
    pool: OffscreenPool,
    held: Held,
    /// The host draws the frames: it took the damage last.
    host_draws: bool,
}

fn logical((w, h): (f64, f64)) -> (f64, f64) {
    (w.max(1.), h.max(1.))
}

impl<V: View> DrawingArea<V> {
    /// An area showing `view`, `size` logical units wide and high at
    /// `device_scale` pixels per unit; `book` holds the faces its glyph runs
    /// name. Allocates no pixels until the first render.
    pub fn new(view: V, size: (f64, f64), device_scale: f64, book: FontBook) -> Self {
        Self::with_hooks(view, size, device_scale, book, Hooks::default())
    }

    /// Like [DrawingArea::new] for a view that uses [Hooks].
    pub fn with_hooks(
        mut view: V,
        size: (f64, f64),
        device_scale: f64,
        book: FontBook,
        hooks: Hooks<V>,
    ) -> Self {
        let size = logical(size);
        let shown = Rect(0., 0., size.0, size.1);
        (hooks.set_view)(&mut view, shown);
        AREAS.fetch_add(1, Ordering::SeqCst);
        Self {
            session: Some(Session::new(view)),
            hooks,
            router: PointerRouter::new(shown),
            book,
            size,
            scale: sane_scale(device_scale),
            backdrop: BACKDROP,
            focused: false,
            frame: RetainedFrame::default(),
            pool: OffscreenPool::new(),
            held: Held::default(),
            host_draws: false,
        }
    }

    /// The colour [DrawingArea::render_rgba] draws the view over. It is made
    /// opaque: [Frame] promises opaque pixels.
    pub fn with_backdrop(mut self, [r, g, b, _]: Rgba) -> Self {
        self.backdrop = [r, g, b, 255];
        self
    }

    fn session(&self) -> &Session<V> {
        self.session.as_ref().expect("a live area has a session")
    }

    fn session_mut(&mut self) -> &mut Session<V> {
        self.session.as_mut().expect("a live area has a session")
    }

    /// The view (read only), for hosts' status text and tests.
    pub fn view(&self) -> &V {
        self.session().view()
    }

    /// Escape hatch to the view itself. When the guard drops, the area
    /// schedules a repaint and one frame (the view rests again after it if
    /// nothing animates) and brings [live] up to date. Prefer
    /// [DrawingArea::apply] when the change returns a [Reply].
    pub fn view_mut(&mut self) -> ViewMut<'_, V> {
        ViewMut { area: self }
    }

    /// Escape hatch for the shared pointer router (`set_fallback`). Same
    /// guard rules as [DrawingArea::view_mut]. To route or cancel contacts,
    /// which need the view too, use [DrawingArea::apply].
    pub fn router_mut(&mut self) -> RouterMut<'_, V> {
        RouterMut { area: self }
    }

    /// Run `f` with the view and the pointer router (a command, a routed or
    /// predicted sample, `cancel_all`). Its reply is counted and scheduled
    /// exactly like [DrawingArea::input], and [live] is synced.
    pub fn apply(&mut self, f: impl FnOnce(&mut V, &mut PointerRouter) -> Reply) -> Reply {
        let router = &mut self.router;
        let session = self.session.as_mut().expect("live");
        let reply = session.apply(|v| f(v, router));
        self.sync_live();
        reply
    }

    /// The area's offscreen pool counters (renders, surfaces created and
    /// reused, live surfaces) for the CPU path ([DrawingArea::render_rgba]).
    pub fn offscreen_stats(&self) -> OffscreenStats {
        self.pool.stats()
    }

    /// The faces the area renders with.
    pub fn book(&self) -> &FontBook {
        &self.book
    }

    /// The logical size.
    pub fn size(&self) -> (f64, f64) {
        self.size
    }

    /// Device pixels per logical unit.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The size in device pixels (each side rounded up).
    pub fn pixel_size(&self) -> (u32, u32) {
        let px = |v: f64| (v * self.scale).ceil().clamp(1., 32_768.) as u32;
        (px(self.size.0), px(self.size.1))
    }

    /// A new logical size: the view's `set_view` hook runs and a repaint is
    /// due.
    pub fn resize(&mut self, width: f64, height: f64) {
        let size = logical((width, height));
        let shown = Rect(0., 0., size.0, size.1);
        self.size = size;
        self.router.set_bounds(shown);
        let set_view = self.hooks.set_view;
        let s = self.session_mut();
        set_view(s.view_mut(), shown);
        s.invalidate();
    }

    /// [DrawingArea::resize] for a view that lays itself out for its size:
    /// `layout` runs first with the view and the new logical size. If it
    /// fails the area keeps its old size.
    pub fn resize_with<E>(
        &mut self,
        width: f64,
        height: f64,
        layout: impl FnOnce(&mut V, (f64, f64)) -> Result<(), E>,
    ) -> Result<(), E> {
        let size = logical((width, height));
        layout(self.session_mut().view_mut(), size)?;
        self.resize(size.0, size.1);
        Ok(())
    }

    /// A new device scale (the window moved to another display).
    pub fn set_scale(&mut self, device_scale: f64) {
        self.scale = sane_scale(device_scale);
        self.session_mut().invalidate();
    }

    /// One portable input event at the host's monotonic `now`. Pointer
    /// samples go through the shared router (capture, pinch, fallback);
    /// everything else is dispatched to the view.
    pub fn input(&mut self, event: Event<'_>, now: Duration) -> Reply {
        match event {
            Event::Pointer(s) => self.apply(|v, router| router.route(v, s, now)),
            Event::Frame => self.frame(now),
            e => {
                let reply = self.session_mut().input(e, now);
                self.sync_live();
                reply
            }
        }
    }

    /// Keyboard focus moved into (`true`) or out of the area. Focus-out
    /// cancels every contact, so no stroke or drag is left open, and
    /// finishes a composition, so no preedit is left either. The host
    /// resets its input method and drops what that still delivers.
    pub fn focus(&mut self, focused: bool, now: Duration) -> Reply {
        self.focused = focused;
        let reply = if focused {
            Reply::default()
        } else {
            self.apply(|v, router| {
                let finished = v.on_text(TextEdit::Finish, now);
                router.cancel_all(v, now).merge(finished)
            })
        };
        self.session_mut().invalidate();
        self.sync_live();
        reply
    }

    /// True while the area has keyboard focus.
    pub fn has_focus(&self) -> bool {
        self.focused
    }

    /// What an input method edits now (see [View::text_target]). A host asks
    /// after each input: `Some` turns the input method on, with the
    /// candidate window beside the target's rectangle (logical units).
    pub fn text_target(&self) -> Option<TextTarget> {
        self.view().text_target()
    }

    /// The accessibility tree now (bounds in the area's logical units).
    pub fn access_tree(&self) -> AccessTree {
        let mut tree = AccessTree::new();
        self.view().access(&mut tree);
        tree
    }

    /// Run an assistive technology's action on node `id`.
    pub fn access_action(&mut self, id: AccessId, action: AccessAction, now: Duration) -> Reply {
        self.apply(|v, _| v.on_access_action(id, action, now))
    }

    /// Deliver a frame callback. A host schedules one only while
    /// [DrawingArea::wants_frame]; otherwise this does nothing.
    pub fn frame(&mut self, now: Duration) -> Reply {
        let reply = self.session_mut().frame(now);
        self.sync_live();
        reply
    }

    /// True while an animation wants another frame.
    pub fn wants_frame(&self) -> bool {
        self.session().wants_frame()
    }

    /// True once if the area needs repainting; clears the flag.
    pub fn take_redraw(&mut self) -> bool {
        self.session_mut().take_redraw()
    }

    /// Paint into the host's own surface with `painter` (already scaled to
    /// logical units), lending `offscreen` for cache refreshes. The host
    /// clears the backdrop; the area draws the view only.
    pub fn render_with(
        &mut self,
        painter: &mut dyn Painter,
        offscreen: &mut dyn Offscreen,
    ) -> Result<(), String> {
        self.refresh_caches(offscreen)?;
        self.render(painter);
        Ok(())
    }

    /// The first half of [DrawingArea::render_with]: bring the view's caches
    /// up to date in `offscreen` (a host's GPU offscreen, e.g. the web's
    /// `GlSurface::offscreen`) at the area's device scale.
    pub fn refresh_caches(&mut self, offscreen: &mut dyn Offscreen) -> Result<(), String> {
        let (refresh, scale) = (self.hooks.refresh_caches, self.scale);
        refresh(self.session_mut().view_mut(), offscreen, scale)
            .map_err(|e| format!("offscreen: {e}"))?;
        self.sync_live();
        Ok(())
    }

    /// The second half of [DrawingArea::render_with]: draw the view with
    /// `painter` (already scaled to logical units). Call
    /// [DrawingArea::refresh_caches] first in the same pass.
    pub fn render(&self, painter: &mut dyn Painter) {
        self.view().render(painter);
    }

    /// Count the frames of [DrawingArea::render_rgba] in `meter`.
    pub fn set_meter(&mut self, meter: Option<WorkMeter>) {
        self.frame.set_meter(meter);
    }

    /// Count what [DrawingArea::render_rgba] draws into the view's caches.
    pub fn set_offscreen_meter(&mut self, meter: Option<WorkMeter>) {
        self.pool.set_meter(meter);
    }

    /// What to repaint, in the area's units, for a host that draws with
    /// [DrawingArea::render] into a surface that keeps its last frame: all
    /// that changed since the last call, or [Damage::All] when nothing did,
    /// when [DrawingArea::render_rgba] drew in between, and the first time.
    /// Call it after [DrawingArea::refresh_caches], and repaint everything if
    /// that drew an image. The damage is gone once taken: after a frame that
    /// failed, repaint everything.
    pub fn take_damage(&mut self) -> Damage {
        let damage = self.session_mut().take_damage();
        match std::mem::replace(&mut self.host_draws, true) {
            true => damage,
            false => Damage::All,
        }
    }

    /// Draw a frame on the CPU into the area's kept raster surface and
    /// buffer, at [DrawingArea::pixel_size]. Only the damage of the replies
    /// since the last render is repainted ([Frame::painted]), to the same
    /// pixels a full repaint gives. The whole frame is repainted the first
    /// time, at a new size or scale, when a cache was refreshed, after an
    /// error, and when nothing changed (the host has its own reason to ask).
    pub fn render_rgba(&mut self) -> Result<Frame<'_>, String> {
        let began = Instant::now();
        let (w, h) = self.pixel_size();
        let session = self.session.as_mut().expect("live");
        let cached = self.pool.stats().renders;
        let refreshed = (self.hooks.refresh_caches)(
            session.view_mut(),
            &mut self.pool.raster(&self.book),
            self.scale,
        );
        let mut damage = session.take_damage();
        // The host's frames took damage this one never saw.
        let missed = std::mem::take(&mut self.host_draws);
        if missed || refreshed.is_err() || self.pool.stats().renders != cached {
            damage = Damage::All;
        }
        if let Err(e) = refreshed {
            session.invalidate();
            return Err(format!("offscreen: {e}"));
        }
        let view = session.view();
        let painted = self
            .frame
            .paint((w, h), self.scale, self.backdrop, &self.book, damage, |p| {
                view.render(p)
            })
            .map_err(|e| e.to_string())?;
        session.drew(began.elapsed());
        self.sync_live();
        Ok(Frame {
            width: w,
            height: h,
            data: self.frame.data(),
            painted,
            serial: self.frame.serial(),
        })
    }

    /// The host's frame counters (frames requested and drawn, draw times).
    pub fn stats(&self) -> &Stats {
        &self.session().stats
    }

    /// Release everything the area holds and report it. Dropping the area
    /// releases the same resources.
    pub fn dispose(mut self) -> DisposeReport {
        let began = Instant::now();
        let held = self.held_counts();
        self.release();
        DisposeReport {
            took: began.elapsed(),
            offscreen_left: self.pool.stats().live_surfaces,
            held,
        }
    }

    fn held_counts(&self) -> LiveCounts {
        LiveCounts {
            areas: usize::from(self.session.is_some()),
            raster_surfaces: usize::from(self.held.raster),
            offscreen_surfaces: self.held.offscreen,
            cache_entries: self.held.entries,
            cache_bytes: self.held.bytes,
        }
    }

    /// After an escape-hatch guard: repaint, one frame, sync [live].
    fn after_escape(&mut self) {
        if let Some(s) = self.session.as_mut() {
            s.absorb(Reply {
                redraw: true,
                next_frame: true,
                ..Reply::default()
            });
        }
        self.sync_live();
    }

    /// Bring this area's share of [live] up to date.
    fn sync_live(&mut self) {
        let Some(s) = &self.session else { return };
        let CacheUsage { entries, bytes } = (self.hooks.cache_usage)(s.view());
        let now = Held {
            raster: self.frame.is_allocated(),
            offscreen: self.pool.stats().live_surfaces,
            entries,
            bytes,
        };
        let was = self.held;
        adjust(&RASTER, usize::from(was.raster), usize::from(now.raster));
        adjust(&OFFSCREEN, was.offscreen, now.offscreen);
        adjust(&CACHE_ENTRIES, was.entries, now.entries);
        adjust(&CACHE_BYTES, was.bytes, now.bytes);
        self.held = now;
    }

    fn release(&mut self) {
        if self.session.is_none() {
            return;
        }
        self.session = None;
        self.frame = RetainedFrame::default();
        let was = self.held;
        adjust(&RASTER, usize::from(was.raster), 0);
        adjust(&OFFSCREEN, was.offscreen, self.pool.stats().live_surfaces);
        adjust(&CACHE_ENTRIES, was.entries, 0);
        adjust(&CACHE_BYTES, was.bytes, 0);
        self.held = Held {
            offscreen: self.pool.stats().live_surfaces,
            ..Held::default()
        };
        AREAS.fetch_sub(1, Ordering::SeqCst);
    }
}

impl<V: View> Drop for DrawingArea<V> {
    fn drop(&mut self) {
        self.release();
        // Anything still counted (an image kept outside the area) leaves the
        // process count with the pool.
        adjust(&OFFSCREEN, self.held.offscreen, 0);
        self.held.offscreen = 0;
    }
}

/// [DrawingArea::view_mut]'s guard. Derefs to the view; on drop the area
/// repaints, runs one frame and syncs [live].
pub struct ViewMut<'a, V: View> {
    area: &'a mut DrawingArea<V>,
}

impl<V: View> Deref for ViewMut<'_, V> {
    type Target = V;
    fn deref(&self) -> &V {
        self.area.view()
    }
}

impl<V: View> DerefMut for ViewMut<'_, V> {
    fn deref_mut(&mut self) -> &mut V {
        self.area.session_mut().view_mut()
    }
}

impl<V: View> Drop for ViewMut<'_, V> {
    fn drop(&mut self) {
        self.area.after_escape();
    }
}

/// [DrawingArea::router_mut]'s guard. Derefs to the router; syncs on drop
/// like [ViewMut].
pub struct RouterMut<'a, V: View> {
    area: &'a mut DrawingArea<V>,
}

impl<V: View> Deref for RouterMut<'_, V> {
    type Target = PointerRouter;
    fn deref(&self) -> &PointerRouter {
        &self.area.router
    }
}

impl<V: View> DerefMut for RouterMut<'_, V> {
    fn deref_mut(&mut self) -> &mut PointerRouter {
        &mut self.area.router
    }
}

impl<V: View> Drop for RouterMut<'_, V> {
    fn drop(&mut self) {
        self.area.after_escape();
    }
}

fn sane_scale(s: f64) -> f64 {
    if s.is_finite() && s > 0. {
        s
    } else {
        1.
    }
}
