//! The drawing area around a view that is not the demo's chart.

use stavro_application::area::{exclusive, live, CacheUsage};
use stavro_application::{
    render_offscreen, Event, PointerId, PointerKind, PointerPhase, PointerSample, Reply, TextEdit,
    TextTarget, View,
};
use stavro_application::{DrawingArea, Hooks, Session};
use stavro_graphics::{recording, Damage, Painter, Point, Rect};
use stavro_graphics_skia::{fonts::bundled, PixelRect, RetainedFrame};
use std::time::Duration;

#[derive(Default)]
struct Probe {
    shown: Option<Rect>,
    refreshed_at: Option<f64>,
    entries: usize,
    phases: Vec<PointerPhase>,
    frames: u32,
    laid_out: u32,
    edits: Vec<String>,
}

impl View for Probe {
    fn render(&self, painter: &mut dyn Painter) {
        // Half transparent: the frame must still be opaque.
        painter.fill(Rect(0., 0., 10., 10.), [0, 0, 0, 128]);
    }
    fn on_pointer(&mut self, s: PointerSample, _: Duration) -> Reply {
        self.phases.push(s.phase);
        Reply {
            handled: true,
            capture: s.phase == PointerPhase::Down,
            ..Reply::default()
        }
    }
    fn on_text(&mut self, e: TextEdit<'_>, _: Duration) -> Reply {
        self.edits.push(format!("{e:?}"));
        Reply {
            handled: true,
            redraw: e == TextEdit::Finish,
            ..Reply::default()
        }
    }
    fn text_target(&self) -> Option<TextTarget> {
        (!self.edits.is_empty()).then(|| TextTarget {
            value: String::new(),
            anchor: 0,
            caret: 0,
            marked: None,
            candidate: Rect(1., 2., 3., 4.),
        })
    }
    fn on_frame(&mut self, _: Duration) -> Reply {
        self.frames += 1;
        Reply::default()
    }
}

fn hooks() -> Hooks<Probe> {
    Hooks {
        set_view: |v, r| v.shown = Some(r),
        refresh_caches: |v, _, scale| {
            v.refreshed_at = Some(scale);
            v.entries = 3;
            Ok(())
        },
        cache_usage: |v| CacheUsage {
            entries: v.entries,
            bytes: 100 * v.entries,
        },
    }
}

fn area() -> DrawingArea<Probe> {
    DrawingArea::with_hooks(
        Probe::default(),
        (50., 30.),
        2.,
        bundled::book().unwrap(),
        hooks(),
    )
}

fn down(a: &mut DrawingArea<Probe>) -> Reply {
    let (id, kind) = (PointerId(7), PointerKind::Touch);
    let s = PointerSample::new(id, kind, PointerPhase::Down, Point(5., 5.));
    a.input(Event::Pointer(s), Duration::ZERO)
}

#[test]
fn hooks_see_the_viewport_and_every_paint() {
    let _g = exclusive();
    let mut a = area();
    assert_eq!(a.view().shown, Some(Rect(0., 0., 50., 30.)));
    assert_eq!(a.view().refreshed_at, None, "no pixels before a paint");
    a.resize(80., 0.);
    assert_eq!(a.view().shown, Some(Rect(0., 0., 80., 1.)));
    assert_eq!(a.pixel_size(), (160, 2));
    a.set_scale(3.);
    let mut out = recording::Surface::default();
    a.render_with(&mut out.painter(), &mut recording::Offscreen::default())
        .unwrap();
    assert_eq!(a.view().refreshed_at, Some(3.));
    assert_eq!(out.ops.len(), 1, "the area adds nothing to the view");
}

#[test]
fn a_failed_layout_keeps_the_old_size() {
    let _g = exclusive();
    let mut a = area();
    while a.take_redraw() {}
    let failed = a.resize_with(90., 90., |_, _| Err("no room"));
    assert_eq!(failed, Err("no room"));
    assert_eq!(a.size(), (50., 30.));
    assert_eq!(a.view().shown, Some(Rect(0., 0., 50., 30.)));
    assert!(!a.take_redraw());
    a.resize_with(90., 60., |v, size| {
        assert_eq!(size, (90., 60.));
        v.laid_out += 1;
        Ok::<(), ()>(())
    })
    .unwrap();
    assert_eq!((a.size(), a.view().laid_out), ((90., 60.), 1));
    assert!(a.take_redraw());
    assert!(!a.wants_frame(), "a layout alone asks for no frame");
}

#[test]
fn losing_focus_cancels_a_captured_contact() {
    let _g = exclusive();
    let mut a = area();
    a.focus(true, Duration::ZERO);
    assert!(a.has_focus());
    assert!(down(&mut a).capture);
    a.focus(false, Duration::ZERO);
    assert!(!a.has_focus());
    let want = [PointerPhase::Down, PointerPhase::Cancel];
    assert_eq!(a.view().phases, want);
}

#[test]
fn frames_run_only_when_asked_for() {
    let _g = exclusive();
    let mut a = area();
    a.frame(Duration::ZERO);
    assert_eq!((a.view().frames, a.stats().frames_requested), (0, 0));
    a.view_mut().entries = 0;
    assert!(a.wants_frame(), "the escape hatch asks for one");
    a.frame(Duration::ZERO);
    assert!(!a.wants_frame());
    assert_eq!((a.view().frames, a.stats().frames_requested), (1, 1));
}

#[test]
fn frames_are_opaque_over_any_backdrop() {
    let _g = exclusive();
    let mut a = area().with_backdrop([10, 20, 30, 0]);
    let frame = a.render_rgba().unwrap();
    assert_eq!((frame.width, frame.height), (100, 60));
    assert!(frame.data.chunks(4).all(|p| p[3] == 255));
    assert_eq!(frame.data[frame.data.len() - 4..], [10, 20, 30, 255]);
}

#[test]
fn every_resource_is_counted_and_released() {
    let _g = exclusive();
    let base = live();
    let mut a = area();
    a.render_rgba().unwrap();
    let held = live();
    assert_eq!(held.areas, base.areas + 1);
    assert_eq!(held.raster_surfaces, base.raster_surfaces + 1);
    assert_eq!(held.cache_entries, base.cache_entries + 3);
    assert_eq!(held.cache_bytes, base.cache_bytes + 300);
    let report = a.dispose();
    assert_eq!((report.held.areas, report.held.cache_entries), (1, 3));
    assert_eq!(live(), base);
    drop(area());
    assert_eq!(live(), base);
}

#[test]
fn an_input_method_reaches_the_view_and_focus_loss_ends_it() {
    let _g = exclusive();
    let mut a = area();
    assert_eq!(a.text_target(), None);
    let edit = TextEdit::Preedit {
        text: "가",
        cursor: Some((0, 3)),
    };
    assert!(a.input(Event::Text(edit), Duration::ZERO).handled);
    assert_eq!(a.text_target().unwrap().candidate, Rect(1., 2., 3., 4.));
    a.focus(true, Duration::ZERO);
    assert_eq!(a.view().edits.len(), 1);
    assert!(a.focus(false, Duration::ZERO).redraw);
    assert_eq!(a.view().edits[1], "Finish");
}

/// Fills one square, at `at`; every click moves it on.
#[derive(Default)]
struct Square {
    at: f64,
    stale_cache: bool,
}

impl Square {
    fn drawn(&self) -> Rect {
        Rect(self.at, self.at, 5., 5.)
    }
}

impl View for Square {
    fn render(&self, painter: &mut dyn Painter) {
        painter.fill(self.drawn(), [200, 0, 0, 255]);
    }
    fn on_click(&mut self, _: Point, _: Duration) -> Reply {
        let before = Damage::rect(self.drawn(), 0.);
        self.at += 1.;
        Reply::repaint(before.union(Damage::rect(self.drawn(), 0.)))
    }
}

#[test]
fn a_render_repaints_the_damage_and_falls_back_to_everything() {
    let _g = exclusive();
    let hooks = Hooks {
        refresh_caches: |v: &mut Square, offscreen, _| {
            if std::mem::take(&mut v.stale_cache) {
                render_offscreen(offscreen, &Square::default(), 4., 4., 1., None)?;
            }
            Ok(())
        },
        ..Hooks::default()
    };
    let book = bundled::book().unwrap();
    let mut a = DrawingArea::with_hooks(Square::default(), (50., 30.), 2., book, hooks);
    let click = |a: &mut DrawingArea<Square>| {
        a.input(Event::Click(Point(1., 1.)), Duration::ZERO);
    };
    let painted = |a: &mut DrawingArea<Square>| {
        let f = a.render_rgba().unwrap();
        (f.painted.map(PixelRect::area).iter().sum::<u64>(), f.serial)
    };
    let all = 100 * 60;
    click(&mut a);
    assert_eq!(painted(&mut a), (all, 1), "the first frame");
    click(&mut a);
    // From 1 to 7 at scale 2, and one pixel around it.
    assert_eq!(painted(&mut a), (14 * 14, 2));
    click(&mut a);
    click(&mut a);
    assert_eq!(painted(&mut a), (16 * 16, 3), "two edits, one frame");
    assert_eq!(painted(&mut a), (all, 4), "the host's own reason");
    click(&mut a);
    a.view_mut().stale_cache = true;
    assert_eq!(painted(&mut a), (all, 5), "a cached image changed");
    click(&mut a);
    a.set_scale(1.);
    assert_eq!(painted(&mut a), (50 * 30, 6), "a new scale");
    click(&mut a);
    a.resize(40., 30.);
    assert_eq!(painted(&mut a), (40 * 30, 7), "a new size");
}

/// A host that draws the area itself, in part, gives the pixels of a whole
/// frame; one that ignores what changed does not.
#[test]
fn a_host_paints_only_the_damage_it_takes() {
    let _g = exclusive();
    let book = bundled::book().unwrap();
    let mut a = DrawingArea::new(Square::default(), (50., 30.), 2., book.clone());
    let click = |a: &mut DrawingArea<Square>| {
        a.input(Event::Click(Point(1., 1.)), Duration::ZERO);
    };
    let paint = |frame: &mut RetainedFrame, a: &DrawingArea<Square>, damage| {
        let done = frame.paint((100, 60), 2., [255; 4], &book, damage, |p| a.render(p));
        done.unwrap().map(PixelRect::area).iter().sum::<u64>()
    };
    let whole = |a: &DrawingArea<Square>| {
        let mut frame = RetainedFrame::default();
        paint(&mut frame, a, Damage::All);
        frame.data().to_vec()
    };
    let mut kept = RetainedFrame::default();
    click(&mut a);
    assert_eq!(a.take_damage(), Damage::All, "the first frame");
    paint(&mut kept, &a, Damage::All);
    for _ in 0..3 {
        click(&mut a);
        let damage = a.take_damage();
        assert_eq!(paint(&mut kept, &a, damage), 14 * 14);
        assert_eq!(kept.data(), whole(&a));
    }
    // The control: this frame does not know where the square was.
    click(&mut a);
    let damage = Damage::rect(a.view().drawn(), 0.);
    paint(&mut kept, &a, damage);
    assert_ne!(kept.data(), whole(&a));
    // The two ways to draw do not lose what the other took.
    let area_frame = |a: &mut DrawingArea<Square>| {
        let f = a.render_rgba().unwrap();
        f.painted.map(PixelRect::area).iter().sum::<u64>()
    };
    assert_eq!(area_frame(&mut a), 100 * 60);
    click(&mut a);
    assert_eq!(area_frame(&mut a), 14 * 14);
    click(&mut a);
    assert_eq!(a.take_damage(), Damage::All);
    click(&mut a);
    assert_ne!(a.take_damage(), Damage::All);
    click(&mut a);
    assert_eq!(area_frame(&mut a), 100 * 60);
}

#[test]
fn a_session_collects_damage_until_the_paint_takes_it() {
    let mut s = Session::new(Square::default());
    assert_eq!(s.take_damage(), Damage::All, "the first paint");
    s.input(Event::Click(Point(0., 0.)), Duration::ZERO);
    s.input(Event::Click(Point(0., 0.)), Duration::ZERO);
    assert!(s.take_redraw());
    let moved = Damage::rect(Rect(0., 0., 7., 7.), 0.);
    let Damage::Rects([a, _]) = s.take_damage() else {
        panic!("not everything");
    };
    assert_eq!(Damage::rect(a, 0.), moved);
    assert_eq!(
        s.take_damage(),
        Damage::All,
        "nothing is known to have changed"
    );
    s.input(Event::Click(Point(0., 0.)), Duration::ZERO);
    s.invalidate();
    assert_eq!(s.take_damage(), Damage::All);
    s.absorb(Reply {
        next_frame: true,
        ..Reply::default()
    });
    s.absorb(Reply::repaint(moved));
    assert_eq!(s.take_damage(), moved);
}
