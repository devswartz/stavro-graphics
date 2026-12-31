//! The paths of this crate still work and name the companion's own items, so
//! code on either import path fits together.

use stavro_application::View;
use stavro_graphics::{Painter, Rect};
use stavro_graphics_host::{area, pointers, session};
use stavro_graphics_host::{DrawingArea, Hooks, PointerRouter, Session, Stats};
use stavro_graphics_skia::fonts::bundled;

struct Dot;

impl View for Dot {
    fn render(&self, painter: &mut dyn Painter) {
        painter.fill(Rect(0., 0., 4., 4.), [10, 20, 30, 255]);
    }
}

#[test]
fn the_old_paths_name_the_companions_items() {
    let _: fn(Hooks<Dot>) -> stavro_application::Hooks<Dot> = |x| x;
    let _: fn(area::Hooks<Dot>) -> Hooks<Dot> = |x| x;
    let _: fn(PointerRouter) -> stavro_application::pointers::PointerRouter = |x| x;
    let _: fn(pointers::PointerRouter) -> PointerRouter = |x| x;
    let _: fn(Session<Dot>) -> stavro_application::session::Session<Dot> = |x| x;
    let _: fn(session::Session<Dot>) -> Session<Dot> = |x| x;
    let _: fn(Stats) -> stavro_application::Stats = |x| x;

    let _guard = area::exclusive();
    let before = stavro_application::area::live();
    let mut area: stavro_application::DrawingArea<Dot> =
        DrawingArea::new(Dot, (8., 8.), 1., bundled::book().unwrap());
    // One set of counters, not one per crate.
    assert_eq!(area::live().areas, before.areas + 1);
    let frame = area.render_rgba().unwrap();
    assert_eq!(frame.data[..4], [10, 20, 30, 255]);
    area.dispose();
    assert_eq!(area::live(), before);
}
