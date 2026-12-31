//! Every public path this crate had when it still held its own code (commit
//! 34383451), named once with its type, and the hand-written trait
//! implementations with their bounds. Derived and auto traits are not listed.
//!
//! That it compiles is the test: a path that is gone or has another type
//! stops the build. The test at the end only shows that it was built.

#![allow(clippy::type_complexity)] // the full types are the point

use stavro_application::access::{AccessAction, AccessId, AccessTree};
use stavro_application::{Event, PointerId, PointerSample, Reply, TextTarget, View};
use stavro_graphics::{Damage, Offscreen, OffscreenError, Painter, Rect, Rgba};
use stavro_graphics_host as host;
use stavro_graphics_skia::{FontBook, OffscreenStats, PixelRect};
use std::ops::{Deref, DerefMut};
use std::time::Duration;

/// The names at the root are the items of the modules.
fn root<V: View>() {
    let _: fn(host::DrawingArea<V>) -> host::area::DrawingArea<V> = |x| x;
    let _: fn(host::Hooks<V>) -> host::area::Hooks<V> = |x| x;
    let _: fn(host::PointerRouter) -> host::pointers::PointerRouter = |x| x;
    let _: fn(host::Session<V>) -> host::session::Session<V> = |x| x;
    let _: fn(host::Stats) -> host::session::Stats = |x| x;
}

fn area_items<V: View>() {
    let _: Rgba = host::area::BACKDROP;
    let _: fn() -> host::area::LiveCounts = host::area::live;
    let _: fn() -> std::sync::MutexGuard<'static, ()> = host::area::exclusive;
    let _ = |x: host::area::LiveCounts| {
        let host::area::LiveCounts {
            areas,
            raster_surfaces,
            offscreen_surfaces,
            cache_entries,
            cache_bytes,
        } = x;
        let _: [usize; 5] = [
            areas,
            raster_surfaces,
            offscreen_surfaces,
            cache_entries,
            cache_bytes,
        ];
    };
    let _ = |x: host::area::DisposeReport| {
        let host::area::DisposeReport {
            took,
            offscreen_left,
            held,
        } = x;
        let _: (Duration, usize, host::area::LiveCounts) = (took, offscreen_left, held);
    };
    let _ = |x: host::area::Frame<'_>| {
        let host::area::Frame {
            width,
            height,
            data,
            painted,
            serial,
        } = x;
        let _: (u32, u32, &[u8], [PixelRect; 2], u64) = (width, height, data, painted, serial);
    };
    let _ = |x: host::area::CacheUsage| {
        let host::area::CacheUsage { entries, bytes } = x;
        let _: [usize; 2] = [entries, bytes];
    };
    let _ = |x: host::area::Hooks<V>| {
        let host::area::Hooks {
            set_view,
            refresh_caches,
            cache_usage,
        } = x;
        let _: fn(&mut V, Rect) = set_view;
        let _: fn(&mut V, &mut dyn Offscreen, f64) -> Result<(), OffscreenError> = refresh_caches;
        let _: fn(&V) -> host::area::CacheUsage = cache_usage;
    };
    let _: fn(host::area::ViewMut<'_, V>) = |mut x| {
        let _: &mut V = &mut x;
    };
    let _: fn(host::area::RouterMut<'_, V>) = |mut x| {
        let _: &mut host::pointers::PointerRouter = &mut x;
    };
}

type Area<V> = host::area::DrawingArea<V>;

fn area_methods<V: View>() {
    let _: fn(V, (f64, f64), f64, FontBook) -> Area<V> = host::area::DrawingArea::new;
    let _: fn(V, (f64, f64), f64, FontBook, host::area::Hooks<V>) -> Area<V> =
        host::area::DrawingArea::with_hooks;
    let _: fn(Area<V>, Rgba) -> Area<V> = host::area::DrawingArea::with_backdrop;
    let _: fn(&Area<V>) -> &V = host::area::DrawingArea::view;
    let _: fn(&mut Area<V>) -> host::area::ViewMut<'_, V> = host::area::DrawingArea::view_mut;
    let _: fn(&mut Area<V>) -> host::area::RouterMut<'_, V> = host::area::DrawingArea::router_mut;
    let _ = |x: &mut Area<V>, reply: Reply| -> Reply {
        host::area::DrawingArea::apply(x, |_: &mut V, _: &mut host::pointers::PointerRouter| reply)
    };
    let _: fn(&Area<V>) -> OffscreenStats = host::area::DrawingArea::offscreen_stats;
    let _: fn(&Area<V>) -> &FontBook = host::area::DrawingArea::book;
    let _: fn(&Area<V>) -> (f64, f64) = host::area::DrawingArea::size;
    let _: fn(&Area<V>) -> f64 = host::area::DrawingArea::scale;
    let _: fn(&Area<V>) -> (u32, u32) = host::area::DrawingArea::pixel_size;
    let _: fn(&mut Area<V>, f64, f64) = host::area::DrawingArea::resize;
    let _ = |x: &mut Area<V>| -> Result<(), String> {
        host::area::DrawingArea::resize_with(x, 1., 1., |_: &mut V, _: (f64, f64)| Ok(()))
    };
    let _: fn(&mut Area<V>, f64) = host::area::DrawingArea::set_scale;
    let _: fn(&mut Area<V>, Event<'_>, Duration) -> Reply = host::area::DrawingArea::input;
    let _: fn(&mut Area<V>, bool, Duration) -> Reply = host::area::DrawingArea::focus;
    let _: fn(&Area<V>) -> bool = host::area::DrawingArea::has_focus;
    let _: fn(&Area<V>) -> Option<TextTarget> = host::area::DrawingArea::text_target;
    let _: fn(&Area<V>) -> AccessTree = host::area::DrawingArea::access_tree;
    let _: fn(&mut Area<V>, AccessId, AccessAction, Duration) -> Reply =
        host::area::DrawingArea::access_action;
    let _: fn(&mut Area<V>, Duration) -> Reply = host::area::DrawingArea::frame;
    let _: fn(&Area<V>) -> bool = host::area::DrawingArea::wants_frame;
    let _: fn(&mut Area<V>) -> bool = host::area::DrawingArea::take_redraw;
    let _: fn(&mut Area<V>, &mut dyn Painter, &mut dyn Offscreen) -> Result<(), String> =
        host::area::DrawingArea::render_with;
    let _: fn(&mut Area<V>, &mut dyn Offscreen) -> Result<(), String> =
        host::area::DrawingArea::refresh_caches;
    let _: fn(&Area<V>, &mut dyn Painter) = host::area::DrawingArea::render;
    let _: fn(&mut Area<V>) -> Result<host::area::Frame<'_>, String> =
        host::area::DrawingArea::render_rgba;
    let _: fn(&Area<V>) -> &host::session::Stats = host::area::DrawingArea::stats;
    let _: fn(Area<V>) -> host::area::DisposeReport = host::area::DrawingArea::dispose;
}

fn pointers_items() {
    type Router = host::pointers::PointerRouter;
    let _: f64 = host::pointers::TAP_SLOP;
    let _: fn(Rect) -> Router = host::pointers::PointerRouter::new;
    let _: fn(Router, bool) -> Router = host::pointers::PointerRouter::with_fallback;
    let _: fn(&mut Router, Rect) = host::pointers::PointerRouter::set_bounds;
    let _: fn(&Router) -> Rect = host::pointers::PointerRouter::bounds;
    let _: fn(&Router) -> usize = host::pointers::PointerRouter::active;
    let _: fn(&Router, PointerId) -> bool = host::pointers::PointerRouter::is_claimed;
    let _: fn(&mut Router, &mut dyn View, PointerSample, Duration) -> Reply =
        host::pointers::PointerRouter::route;
    let _: fn(&mut Router, &mut dyn View, Duration) -> Reply =
        host::pointers::PointerRouter::cancel_all;
}

fn session_items<V: View>() {
    type Session<V> = host::session::Session<V>;
    let _ = |x: host::session::Stats| {
        let host::session::Stats {
            inputs,
            frames_requested,
            frames_drawn,
            draw_micros,
        } = x;
        let _: ([u64; 3], Vec<u64>) = ([inputs, frames_requested, frames_drawn], draw_micros);
    };
    let _: fn(&host::session::Stats) -> Option<(f64, f64, f64)> = host::session::Stats::draw_ms;
    let _ = |x: &mut Session<V>| {
        let host::session::Session { stats, .. } = x;
        let _: &mut host::session::Stats = stats;
    };
    let _: fn(V) -> Session<V> = host::session::Session::new;
    let _: fn(&Session<V>) -> &V = host::session::Session::view;
    let _: fn(&mut Session<V>) -> &mut V = host::session::Session::view_mut;
    let _: fn(&mut Session<V>, Event<'_>, Duration) -> Reply = host::session::Session::input;
    let _ = |x: &mut Session<V>, reply: Reply| -> Reply {
        host::session::Session::apply(x, |_: &mut V| reply)
    };
    let _: fn(&Session<V>) -> bool = host::session::Session::wants_frame;
    let _: fn(&mut Session<V>, Duration) -> Reply = host::session::Session::frame;
    let _: fn(&mut Session<V>) = host::session::Session::invalidate;
    let _: fn(&mut Session<V>) -> bool = host::session::Session::take_redraw;
    let _: fn(&mut Session<V>) -> Damage = host::session::Session::take_damage;
    let _: fn(&mut Session<V>, Duration) = host::session::Session::drew;
    let _: fn(&mut Session<V>, Reply) = host::session::Session::absorb;
}

fn is_default<T: Default>() {}
fn is_deref<T: Deref<Target = U>, U>() {}
fn is_deref_mut<T: DerefMut<Target = U>, U>() {}
#[allow(drop_bounds)]
fn is_drop<T: Drop>() {}

/// `V` has no bound here: the baseline asks for none.
fn unbounded_impls<V>() {
    is_default::<host::area::Hooks<V>>();
}

fn impls<V: View>() {
    is_drop::<host::area::DrawingArea<V>>();
    is_deref::<host::area::ViewMut<'_, V>, V>();
    is_deref_mut::<host::area::ViewMut<'_, V>, V>();
    is_drop::<host::area::ViewMut<'_, V>>();
    is_deref::<host::area::RouterMut<'_, V>, host::pointers::PointerRouter>();
    is_deref_mut::<host::area::RouterMut<'_, V>, host::pointers::PointerRouter>();
    is_drop::<host::area::RouterMut<'_, V>>();
}

struct Blank;

impl View for Blank {
    fn render(&self, _: &mut dyn Painter) {}
}

#[test]
fn every_old_path_still_compiles() {
    root::<Blank>();
    area_items::<Blank>();
    area_methods::<Blank>();
    pointers_items();
    session_items::<Blank>();
    unbounded_impls::<Blank>();
    impls::<Blank>();
}
