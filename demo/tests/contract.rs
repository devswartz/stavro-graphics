//! These tests use the public APIs and the actual demo view, with no window or GPU.
#![forbid(unsafe_code)]
use stavro_graphics as graphics;

use graphics::{dispatch, Event, FontId, Glyph, Point, Rect, Reply, Rgba, Transform};
use stavro_graphics_demo::ChartView;
use std::time::Duration;

fn fixture_id(c: char) -> Option<u32> {
    // Fake IDs deliberately differ from character codes. Only the test recorder uses them.
    Some(1000 + c as u32)
}

fn view() -> ChartView {
    ChartView::new(FontId(7), fixture_id).unwrap()
}

fn send(v: &mut ChartView, e: Event<'_>, ms: u64) -> Reply {
    dispatch(v, e, Duration::from_millis(ms))
}

#[derive(Debug, Clone, PartialEq)]
enum Op {
    Save,
    Restore,
    Map(Transform),
    Fill(Rect, Rgba),
    Clip(Rect),
    Line(Point, Point, f64),
    Text(FontId, f64, Vec<Glyph>),
}

// The test backend owns the recorded operations. The view only sees a painter.
mod recording {
    use super::*;

    #[derive(Default)]
    pub(super) struct Surface {
        pub(super) ops: Vec<Op>,
    }

    impl Surface {
        // Each borrow starts a new recording on this particular surface.
        pub(super) fn painter(&mut self) -> impl graphics::Painter + '_ {
            self.ops.clear();
            RecordingPainter(&mut self.ops)
        }
    }

    struct RecordingPainter<'a>(&'a mut Vec<Op>);

    impl graphics::Painter for RecordingPainter<'_> {
        fn save(&mut self) {
            self.0.push(Op::Save)
        }
        fn restore(&mut self) {
            self.0.push(Op::Restore)
        }
        fn transform(&mut self, t: Transform) {
            self.0.push(Op::Map(t))
        }
        fn clip(&mut self, r: Rect) {
            self.0.push(Op::Clip(r))
        }
        fn fill(&mut self, r: Rect, color: Rgba) {
            self.0.push(Op::Fill(r, color))
        }
        fn line(&mut self, a: Point, b: Point, w: f64, _: Rgba) {
            self.0.push(Op::Line(a, b, w))
        }
        fn glyphs(&mut self, f: FontId, size: f64, g: &[Glyph], _: Rgba) {
            self.0.push(Op::Text(f, size, g.to_vec()))
        }
    }
}

fn draw(view: &dyn graphics::View, surface: &mut recording::Surface) {
    let mut painter = surface.painter();
    view.render(&mut painter);
}

fn paint(view: &dyn graphics::View) -> Vec<Op> {
    let mut surface = recording::Surface::default();
    draw(view, &mut surface);
    surface.ops
}

fn transform(v: &ChartView) -> Transform {
    paint(v)
        .into_iter()
        .find_map(|op| match op {
            Op::Map(t) => Some(t),
            _ => None,
        })
        .unwrap()
}
fn alpha(v: &ChartView) -> u8 {
    paint(v)
        .into_iter()
        .find_map(|op| match op {
            Op::Fill(Rect(192., 108., 72., 32.), rgba) => Some(rgba[3]),
            _ => None,
        })
        .unwrap_or(0)
}

#[test]
fn painter_records_page_scoped_clip_and_positioned_glyphs() {
    let ops = paint(&view());
    let [Op::Save, Op::Map(t), Op::Fill(page, _), Op::Save, Op::Clip(clip), Op::Line(a, b, w), Op::Restore, Op::Text(font, _, run), Op::Restore] =
        ops.as_slice()
    else {
        panic!("Unexpected operation sequence {ops:?}")
    };
    assert_eq!(
        *t,
        Transform {
            offset: Point(24., 24.),
            scale: 1.
        }
    );
    assert_eq!(*page, Rect(0., 0., 420., 200.));
    assert_eq!(*clip, Rect(48., 44., 324., 8.));
    assert_eq!((*a, *b, *w), (Point(24., 48.), Point(396., 48.), 1.));
    assert_eq!(*font, FontId(7));
    let text = "GCWe lift our voices together";
    assert_eq!(run.len(), text.len());
    for (g, c) in run.iter().zip(text.chars()) {
        assert_eq!(Some(g.id), fixture_id(c));
    }
    assert_eq!(run[0].baseline, Point(48., 88.));
    assert_eq!(run[1].baseline, Point(192., 88.));
    assert_eq!(run[2].baseline, Point(48., 128.));
    assert_eq!(run[14].baseline, Point(192., 128.));
}

#[test]
fn missing_glyph_identifies_the_character() {
    let missing = ChartView::new(FontId(7), |c| if c == 'v' { None } else { fixture_id(c) });
    assert!(matches!(missing, Err('v')));
}

#[test]
fn standard_click_and_keyboard_zoom_work_without_gestures() {
    let mut v = view();
    let old = Event::Click(Point(252., 148.));
    assert!(send(&mut v, old, 0).handled);
    send(&mut v, Event::Frame, 200);
    assert!(!send(&mut v, Event::Key("x"), 201).handled);
    assert!(send(&mut v, Event::Key("Z"), 202).redraw);
    assert_eq!(alpha(&v), 96);
    assert!(!send(&mut v, old, 210).handled);
    assert_eq!(alpha(&v), 96);
    assert!(send(&mut v, Event::Click(Point(309., 179.)), 220).handled);
    send(&mut v, Event::Frame, 420);
    assert_eq!(alpha(&v), 0);
    assert!(send(&mut v, Event::Key("z"), 421).handled);
    assert_eq!(transform(&v).scale, 1.);
}

#[test]
fn physical_clicks_map_to_expected_page_points_and_half_open_edges() {
    // Each row begins with a fresh view. The test host converts physical pixels once.
    for (zoomed, dpi, x, y, expected, hit) in [
        (false, 1., 252., 148., Point(228., 124.), true),
        (true, 1., 309., 179., Point(228., 124.), true),
        (true, 2., 618., 358., Point(228., 124.), true),
        (true, 2., 528., 358., Point(192., 124.), true),
        (true, 2., 708., 358., Point(264., 124.), false),
        (true, 2., 618., 318., Point(228., 108.), true),
        (true, 2., 618., 398., Point(228., 140.), false),
    ] {
        let mut v = view();
        if zoomed {
            send(&mut v, Event::Key("z"), 0);
        }
        let at = Point(x / dpi, y / dpi);
        assert_eq!(transform(&v).to_page(at), expected);
        assert_eq!(send(&mut v, Event::Click(at), 10).handled, hit);
    }
}

#[test]
fn optional_gesture_preserves_a_fractional_factor_and_its_anchor() {
    let mut v = view();
    let anchor = Point(252., 148.);
    let zoom = Event::Zoom {
        anchor,
        factor: 1.125,
    };
    assert!(send(&mut v, zoom, 0).redraw);
    let tx = transform(&v);
    assert_eq!(tx.scale, 1.125);
    assert_eq!(tx.to_page(anchor), Point(228., 124.));
    assert_eq!(tx.to_view(Point(228., 124.)), anchor);
    assert!(send(&mut v, Event::Click(anchor), 1).handled);
}

#[test]
fn invalid_scale_cannot_corrupt_the_hit_map() {
    let mut v = view();
    let before = paint(&v);
    for factor in [0., -1., f64::INFINITY, f64::NAN] {
        let z = Event::Zoom {
            anchor: Point(252., 148.),
            factor,
        };
        assert_eq!(send(&mut v, z, 0), Reply::default());
        assert_eq!(paint(&v), before);
    }
}

#[test]
fn fade_preserves_page_operations_and_requests_one_last_paint() {
    let mut v = view();
    let initial = paint(&v);
    assert!(send(&mut v, Event::Click(Point(252., 148.)), 0).next_frame);
    assert_eq!(alpha(&v), 0);
    assert!(send(&mut v, Event::Frame, 100).next_frame);
    assert_eq!(alpha(&v), 48);
    assert_eq!(paint(&v), paint(&v));
    let final_frame = send(&mut v, Event::Frame, 200);
    assert!(final_frame.redraw && !final_frame.next_frame);
    assert_eq!(alpha(&v), 96);
    assert_eq!(send(&mut v, Event::Frame, 2200), Reply::default());
    let mut selected = paint(&v);
    let overlay = selected.remove(selected.len() - 2);
    assert!(matches!(overlay, Op::Fill(Rect(192., 108., 72., 32.), _)));
    assert_eq!(initial, selected);
}

#[test]
fn a_late_frame_and_a_mid_fade_reversal_are_time_based() {
    let mut v = view();
    let click = Event::Click(Point(252., 148.));
    send(&mut v, click, 0);
    send(&mut v, click, 100);
    assert_eq!(alpha(&v), 48);
    send(&mut v, Event::Frame, 200);
    assert_eq!(alpha(&v), 24);
    let late = send(&mut v, Event::Frame, 450);
    assert!(late.redraw && !late.next_frame);
    assert_eq!(alpha(&v), 0);
}

#[test]
fn a_static_view_can_leave_unhandled_input_to_its_host() {
    struct Paper;
    impl graphics::View for Paper {
        fn render(&self, painter: &mut dyn graphics::Painter) {
            painter.fill(Rect(0., 0., 2., 2.), [255; 4]);
        }
    }
    let mut page = Paper;
    let zoom = Event::Zoom {
        anchor: Point(0., 0.),
        factor: 1.125,
    };
    assert_eq!(dispatch(&mut page, zoom, Duration::ZERO), Reply::default());
    assert_eq!(paint(&page), vec![Op::Fill(Rect(0., 0., 2., 2.), [255; 4])]);
}

#[test]
fn one_view_can_render_to_independent_surfaces() {
    let mut chart = view();
    let mut first = recording::Surface::default();
    let mut second = recording::Surface::default();
    draw(&chart, &mut first);
    let initial = first.ops.clone();
    assert!(!initial.is_empty());

    assert!(send(&mut chart, Event::Click(Point(252., 148.)), 0).handled);
    send(&mut chart, Event::Frame, 200);
    draw(&chart, &mut second);
    assert_ne!(second.ops, initial);
    assert_eq!(first.ops, initial);

    // The host can borrow a fresh painter on the first surface.
    draw(&chart, &mut first);
    assert_eq!(first.ops, second.ops);
}

#[test]
fn print_sheet_matches_both_screen_states_in_points() {
    assert_eq!(stavro_graphics_demo::PRINT_SHEET_POINTS, (612, 792));

    // Form the reference by replaying the real screen interactions.
    let mut live = view();
    let mut top = paint(&live);
    send(&mut live, Event::Click(Point(252., 148.)), 0);
    send(&mut live, Event::Frame, 200);
    send(&mut live, Event::Key("Z"), 201);
    let mut bottom = paint(&live);

    // Only the placement on paper changes. Keep every drawing operation.
    for (ops, width, y, scale) in [(&mut top, 420., 114., 1.), (&mut bottom, 525., 428., 1.25)] {
        let tx = ops
            .iter_mut()
            .find_map(|op| match op {
                Op::Map(t) => Some(t),
                _ => None,
            })
            .unwrap();
        assert_eq!(tx.scale, scale);
        tx.offset = Point((612. - width) / 2., y);
    }
    top.extend(bottom);
    let mut paper = recording::Surface::default();
    view().render_print_sheet(&mut paper.painter());
    assert_eq!(paper.ops, top);
}

#[test]
fn nested_chart_composes_transforms_intersects_clips_and_maps_clicks() {
    use graphics::{Painter, View};

    const PARENT: Transform = Transform {
        offset: Point(10., 20.),
        scale: 2.,
    };
    const PORT: Rect = Rect(0., 0., 320., 200.);
    const MARK: Rgba = [1, 2, 3, 255];

    // A fixture for two nested render calls, with no general container API.
    struct Panel(ChartView);
    impl View for Panel {
        fn render(&self, p: &mut dyn Painter) {
            p.save();
            p.transform(PARENT);
            p.clip(PORT);
            self.0.render(p);
            // This marker crosses the parent's right edge after the child returns.
            p.fill(Rect(319., 0., 10., 10.), MARK);
            p.restore();
        }

        fn on_click(&mut self, at: Point, now: Duration) -> Reply {
            let local = PARENT.to_page(at);
            if PORT.contains(local) {
                self.0.on_click(local, now)
            } else {
                Reply::default()
            }
        }
    }

    let mut child = view();
    send(&mut child, Event::Key("Z"), 0);
    let zoom = transform(&child);
    let center = PARENT.to_view(zoom.to_view(Point(228., 124.)));
    assert_eq!(center, Point(628., 378.));
    let mut panel = Panel(child);
    let ops = paint(&panel);

    // Evaluate sample points against the recorded geometry. Each clip tests
    // the point in the coordinate system active when the clip was issued.
    let probe = |at: Point| {
        let mut local = at;
        let mut visible = true;
        let mut stack = Vec::new();
        let (mut rule, mut marker) = (false, false);
        for op in &ops {
            match *op {
                Op::Save => stack.push((local, visible)),
                Op::Restore => (local, visible) = stack.pop().unwrap(),
                Op::Map(t) => local = t.to_page(local),
                Op::Clip(r) => visible &= r.contains(local),
                Op::Line(Point(x, 48.), Point(end, 48.), _) => {
                    rule = visible && local.1 == 48. && (x..end).contains(&local.0);
                }
                Op::Fill(r, MARK) => marker = visible && r.contains(local),
                _ => {}
            }
        }
        assert!(stack.is_empty());
        assert_eq!((local, visible), (at, true));
        (rule, marker)
    };

    // The child's clip sets the left edge. The parent's clip sets the right.
    for (x, expected) in [(177., false), (178., true), (649., true), (650., false)] {
        assert_eq!(probe(Point(x, 188.)).0, expected, "rule at x={x}");
    }
    assert!(probe(Point(649., 30.)).1);
    assert!(!probe(Point(651., 30.)).1);

    // Both points fall inside the word, but only its visible portion is active.
    let hidden = Point(650., 378.);
    assert!(Rect(192., 108., 72., 32.).contains(zoom.to_page(PARENT.to_page(hidden))));
    assert!(!panel.on_click(hidden, Duration::ZERO).handled);
    assert!(panel.on_click(center, Duration::ZERO).handled);
}

#[test]
fn zoom_samples_keep_order_time_precision_and_anchor_between_repaints() {
    use graphics::View;
    struct Trace {
        chart: ChartView,
        seen: Vec<(Duration, Point, f64)>,
    }
    impl View for Trace {
        fn render(&self, p: &mut dyn graphics::Painter) {
            self.chart.render(p);
        }
        fn on_zoom(&mut self, at: Point, factor: f64, now: Duration) -> Reply {
            self.seen.push((now, at, factor));
            self.chart.on_zoom(at, factor, now)
        }
    }

    let mut trace = Trace {
        chart: view(),
        seen: Vec::new(),
    };
    let anchor = Point(252.5, 148.25);
    // A sample stream with a reversal, a timestamp tie and five net steps.
    let samples = [
        (250, 0.5),
        (1500, 1.5),
        (4125, -0.25),
        (4125, 1.25),
        (13375, 2.0),
    ]
    .map(|(us, steps)| (Duration::from_micros(us), anchor, 1.1_f64.powf(steps)));

    let mut pending = false;
    for (time, anchor, factor) in samples {
        let reply = dispatch(&mut trace, Event::Zoom { anchor, factor }, time);
        assert!(reply.handled);
        pending |= reply.redraw;
    }
    assert_eq!(trace.seen, samples);
    assert!(pending);
    // Read the resulting transform from one render after all five events.
    let tx = transform(&trace.chart);
    assert!((tx.scale - 1.61051).abs() < 1e-12);
    let Point(x, y) = tx.to_view(Point(228.5, 124.25));
    assert!((x - anchor.0).abs() < 1e-9 && (y - anchor.1).abs() < 1e-9);
}
