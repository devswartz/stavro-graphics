//! Native-host input: the inputs the native Apple hosts add (pan and pen), the
//! accessibility text elements and re-wrapping on resize. Public APIs only.
#![forbid(unsafe_code)]

use stavro_application::{
    dispatch, Event, PointerId, PointerKind, PointerPhase, PointerSample, View,
};
use stavro_graphics::recording::{Op, Surface};
use stavro_graphics::{Point, Rect, Transform};
use stavro_graphics_demo::chart::*;
use stavro_graphics_skia::{fonts::bundled, FontBook};
use std::time::Duration;

fn config(width: f64) -> ChartConfig<'static> {
    ChartConfig::bundled(width, 16.)
}

fn chart(book: &FontBook, width: f64) -> FixtureChart {
    FixtureChart::new(&config(width), book).expect("fixture lays out")
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn ops(v: &dyn View) -> Vec<Op> {
    let mut s = Surface::default();
    v.render(&mut s.painter());
    s.ops
}

fn centre(r: Rect) -> Point {
    Point(r.0 + r.2 / 2., r.1 + r.3 / 2.)
}

fn stylus(at: Point, pressure: f64, phase: PointerPhase) -> Event<'static> {
    Event::Pointer(
        PointerSample::new(PointerId(1), PointerKind::Pen, phase, at).with_pressure(pressure),
    )
}

const PEN: [u8; 4] = [178, 34, 52, 255];

fn pen_lines(v: &dyn View) -> Vec<(Vec<Point>, f64)> {
    ops(v)
        .into_iter()
        .filter_map(|op| match op {
            Op::Polyline(pts, w, c) if c == PEN => Some((pts, w)),
            _ => None,
        })
        .collect()
}

#[test]
fn pan_moves_the_page_and_hits_follow() {
    let book = bundled::book().unwrap();
    let mut c = chart(&book, IPAD_PORTRAIT.1);
    let before = c.transform();
    let word = c.words().iter().find(|w| w.text == "lamp").unwrap().clone();
    let r = dispatch(
        &mut c,
        Event::Pan {
            delta: Point(-30., 12.5),
        },
        ms(0),
    );
    assert!(r.handled && r.redraw && !r.next_frame);
    assert_eq!(
        c.transform(),
        Transform {
            offset: Point(before.offset.0 - 30., before.offset.1 + 12.5),
            scale: before.scale
        }
    );
    // The word's old view position no longer maps to it; the new one does.
    let old = before.to_view(centre(word.rects[0]));
    let old_page = c.transform().to_page(old);
    assert!(!word.rects.iter().any(|r| r.contains(old_page)));
    let new = c.transform().to_view(centre(word.rects[0]));
    assert!(dispatch(&mut c, Event::Click(new), ms(20)).handled);
    assert_eq!(c.selected_word().unwrap().text, "lamp");
    // Zero and non-finite pans change nothing.
    let t = c.transform();
    let r = dispatch(
        &mut c,
        Event::Pan {
            delta: Point(0., 0.),
        },
        ms(30),
    );
    assert!(r.handled && !r.redraw);
    let r = dispatch(
        &mut c,
        Event::Pan {
            delta: Point(f64::NAN, 1.),
        },
        ms(40),
    );
    assert!(!r.handled);
    assert_eq!(c.transform(), t);
}

#[test]
fn stylus_pressure_reaches_the_view_and_sets_the_stroke_width() {
    let book = bundled::book().unwrap();
    let mut c = chart(&book, IPAD_PORTRAIT.1);
    assert!(pen_lines(&c).is_empty());
    let samples = [
        (Point(100., 300.), 0.0, PointerPhase::Down),
        (Point(110., 302.), 0.5, PointerPhase::Move),
        (Point(120., 304.), 1.0, PointerPhase::Move),
        (Point(130., 306.), 1.0, PointerPhase::Up),
    ];
    for (i, (at, p, phase)) in samples.into_iter().enumerate() {
        let r = dispatch(&mut c, stylus(at, p, phase), ms(i as u64 * 4));
        assert!(r.handled && r.redraw && !r.next_frame, "sample {i}");
    }
    let ink = c.ink().strokes();
    assert_eq!(ink.len(), 1);
    let pressures: Vec<Option<f64>> = ink[0].points.iter().map(|p| p.pressure).collect();
    assert_eq!(pressures, [Some(0.0), Some(0.5), Some(1.0), Some(1.0)]);
    // Stored in page units: the view is at the initial offset (24, 24).
    assert_eq!(
        ink[0].points[0].at,
        c.transform().to_page(Point(100., 300.))
    );
    // Width follows mean pressure of each segment: 2 * (0.4 + 1.2 p).
    let widths: Vec<f64> = pen_lines(&c).iter().map(|l| l.1).collect();
    let expect = [0.25, 0.75, 1.].map(|p| 2. * (0.4 + 1.2 * p));
    assert_eq!(widths.len(), 3);
    for (w, e) in widths.iter().zip(expect) {
        assert!((w - e).abs() < 1e-12, "{widths:?}");
    }
    // A move with no open stroke is not handled; a cancel drops the stroke.
    assert!(
        !dispatch(
            &mut c,
            stylus(Point(1., 1.), 0.3, PointerPhase::Move),
            ms(50)
        )
        .handled
    );
    dispatch(
        &mut c,
        stylus(Point(1., 1.), 0.3, PointerPhase::Down),
        ms(60),
    );
    dispatch(
        &mut c,
        stylus(Point(2., 2.), 0.3, PointerPhase::Move),
        ms(61),
    );
    assert!(c.ink().open_stroke().is_some());
    assert!(
        dispatch(
            &mut c,
            stylus(Point(3., 3.), 0.3, PointerPhase::Cancel),
            ms(62)
        )
        .handled
    );
    assert_eq!(c.ink().strokes().len(), 1);
    assert!(c.ink().open_stroke().is_none());
    // Pressure outside 0..1 is clamped; NaN is rejected.
    dispatch(
        &mut c,
        stylus(Point(5., 5.), 7., PointerPhase::Down),
        ms(70),
    );
    assert_eq!(c.ink().open_stroke().unwrap().points[0].pressure, Some(1.));
    assert!(
        !dispatch(
            &mut c,
            stylus(Point(6., 6.), f64::NAN, PointerPhase::Move),
            ms(71)
        )
        .handled
    );
}

#[test]
fn ink_follows_zoom_because_it_is_stored_in_page_units() {
    let book = bundled::book().unwrap();
    let mut c = chart(&book, IPAD_PORTRAIT.1);
    dispatch(
        &mut c,
        stylus(Point(100., 300.), 1., PointerPhase::Down),
        ms(0),
    );
    dispatch(
        &mut c,
        stylus(Point(200., 300.), 1., PointerPhase::Up),
        ms(1),
    );
    let before = pen_lines(&c);
    dispatch(&mut c, Event::Key("z"), ms(2));
    assert_eq!(
        pen_lines(&c),
        before,
        "lines are drawn in page units under the view transform"
    );
    assert_eq!(c.transform().scale, 1.25);
}

#[test]
fn text_elements_cover_title_sections_chords_lyrics_and_staff_in_reading_order() {
    let book = bundled::book().unwrap();
    let c = chart(&book, MAC_WINDOW.1);
    let els = c.text_elements();
    assert_eq!(els[0].role, TextRole::Title);
    assert!(!els[0].text.is_empty());
    assert_eq!(els.last().unwrap().role, TextRole::Staff);
    let lyrics: Vec<&str> = els
        .iter()
        .filter(|e| e.role == TextRole::Lyric)
        .map(|e| e.text.as_str())
        .collect();
    let source: Vec<String> = c
        .lyric_lines()
        .iter()
        .map(|l| l.text.trim_end().to_owned())
        .collect();
    assert_eq!(lyrics, source, "no lyric line wraps at the Mac width");
    let chords: Vec<&str> = els
        .iter()
        .filter(|e| e.role == TextRole::Chord)
        .map(|e| e.text.as_str())
        .collect();
    let placed: Vec<&str> = c.chords().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(chords, placed);
    assert_eq!(
        els.iter().filter(|e| e.role == TextRole::Section).count(),
        2
    );
    // Every chord element sits just above the next lyric element, and each
    // lyric element's bounds contain its words.
    for (i, e) in els.iter().enumerate() {
        assert!(e.bounds.2 > 0. && e.bounds.3 > 0., "{e:?}");
        if e.role == TextRole::Chord {
            let lyric = els[i..].iter().find(|n| n.role == TextRole::Lyric).unwrap();
            assert!(e.bounds.1 < lyric.bounds.1, "{e:?} above {lyric:?}");
        }
    }
    for w in c.words() {
        let r = w.rects[0];
        assert!(
            els.iter()
                .any(|e| e.role == TextRole::Lyric && e.bounds.contains(centre(r))),
            "{w:?}"
        );
    }
}

#[test]
fn rewrap_keeps_zoom_selection_and_ink() {
    let book = bundled::book().unwrap();
    let mut c = chart(&book, MAC_WINDOW.1);
    let word = c.words().iter().find(|w| w.text == "lamp").unwrap().clone();
    let at = c.transform().to_view(centre(word.rects[0]));
    dispatch(&mut c, Event::Click(at), ms(0));
    dispatch(&mut c, Event::Key("z"), ms(1));
    dispatch(
        &mut c,
        stylus(Point(50., 50.), 0.4, PointerPhase::Down),
        ms(2),
    );
    let (t, ink) = (c.transform(), c.ink().open_stroke().cloned());
    let lines_before = c
        .text_elements()
        .iter()
        .filter(|e| e.role == TextRole::Lyric)
        .count();
    c.rewrap(&config(320.), &book).unwrap();
    assert_eq!(c.page_size().0, 320.);
    assert_eq!(c.transform(), t);
    assert_eq!(c.ink().open_stroke().cloned(), ink);
    assert_eq!(c.selected_word().unwrap().text, "lamp");
    assert!(c.animating(), "the fade that was running keeps running");
    let lines_after = c
        .text_elements()
        .iter()
        .filter(|e| e.role == TextRole::Lyric)
        .count();
    assert!(lines_after > lines_before, "a narrow page wraps more lines");
    // The open stroke stays open across the re-wrap.
    assert!(
        dispatch(
            &mut c,
            stylus(Point(60., 50.), 0.4, PointerPhase::Up),
            ms(3)
        )
        .handled
    );
}
