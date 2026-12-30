//! M1 ink: continuity, dot, pressure, lift/cancel, capture, focus loss,
//! second contact, palm, zoom attachment, predictions, smoothing lag,
//! velocity, eraser/undo and the bundled replay fixtures. Every case is a
//! replay script, so the same input can run on any host.
#![forbid(unsafe_code)]

use stavro_application::{PointerKind, View};
use stavro_graphics_demo::ink::{smoothing_lag, StrokeKind, PALETTE};
use stavro_graphics_demo::replay::{self, Replayer};
use stavro_graphics_skia::{fonts::bundled, FontBook, Pixels, RasterSurface};

fn book() -> FontBook {
    bundled::book().unwrap()
}

fn run(book: &FontBook, script: &str) -> Replayer {
    let mut r = Replayer::new(book).unwrap();
    r.run(script).unwrap();
    r
}

/// A pen stroke as replay lines: down, moves, up, 2 ms apart from `t0`.
fn stroke(id: u64, kind: &str, pts: &[(f64, f64)], t0: f64, p: Option<f64>) -> String {
    let mut s = String::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        let phase = match i {
            0 => "down",
            i if i == pts.len() - 1 => "up",
            _ => "move",
        };
        let pr = p.map_or(String::new(), |p| format!(" p={p}"));
        s += &format!(
            "pointer {id} {kind} {phase} {x} {y} {}{pr}\n",
            t0 + 2. * i as f64
        );
    }
    s
}

fn raster(book: &FontBook, v: &dyn View) -> Pixels {
    let (w, h) = (replay::VIEW.0 as u32, replay::VIEW.1 as u32);
    let mut s = RasterSurface::new(w, h, 1.).unwrap();
    s.clear([255, 255, 255, 255]);
    v.render(&mut s.painter(book));
    s.pixels()
}

fn is_ink(c: [u8; 4]) -> bool {
    // PALETTE[0] (178, 34, 52) and its antialiased edge on white.
    c[0] > 150 && c[1] < 150 && c[2] < 160
}

/// True if the pixel at (x, y) or a neighbour differs from the same chart
/// drawn without ink: thin antialiased pressure lines are pale.
fn inked_near(with: &Pixels, without: &Pixels, x: f64, y: f64) -> bool {
    let (x, y) = (x.round() as i64, y.round() as i64);
    (-1..=1).any(|dy| {
        (-1..=1).any(|dx| {
            let (a, b) = (
                with.get((x + dx) as u32, (y + dy) as u32),
                without.get((x + dx) as u32, (y + dy) as u32),
            );
            a.iter().zip(b).any(|(p, q)| p.abs_diff(q) > 40)
        })
    })
}

#[test]
fn bundled_fixtures_replay_to_their_expected_ink() {
    let book = book();
    let lines = replay::check_fixtures(&book).unwrap();
    assert_eq!(lines.len(), replay::FIXTURES.len());
}

#[test]
fn a_fast_curve_stays_continuous_on_the_raster() {
    let book = book();
    let (name, script, _) = replay::FIXTURES[0];
    assert_eq!(name, "pen");
    let r = run(&book, script);
    let circle = &r.chart.ink().strokes()[0];
    assert!(circle.points.len() > 50);
    let speed = circle
        .points
        .iter()
        .map(|p| p.velocity.0.hypot(p.velocity.1))
        .fold(0., f64::max);
    assert!(speed > 5000., "fast: {speed} units/s");
    let s = raster(&book, &r.chart);
    let mut blank = Replayer::new(&book).unwrap();
    blank.run("key z 0").unwrap();
    let plain = raster(&book, &blank.chart);
    let t = r.chart.transform();
    assert_eq!(t, blank.chart.transform());
    // Walk every segment in 1-unit steps: every step is inked.
    let mut gaps = Vec::new();
    for w in circle.points.windows(2) {
        let (a, b) = (w[0].at, w[1].at);
        let n = (a.0 - b.0).hypot(a.1 - b.1).ceil().max(1.) as usize;
        for k in 0..=n {
            let f = k as f64 / n as f64;
            let x = t.offset.0 + (a.0 + (b.0 - a.0) * f) * t.scale;
            let y = t.offset.1 + (a.1 + (b.1 - a.1) * f) * t.scale;
            if !inked_near(&s, &plain, x, y) {
                gaps.push((x, y));
            }
        }
    }
    assert!(gaps.is_empty(), "uninked points along the stroke: {gaps:?}");
}

#[test]
fn a_tap_leaves_a_dot() {
    let book = book();
    for kind in ["pen", "mouse", "touch"] {
        let pre = if kind == "pen" { "" } else { "control pen 0\n" };
        let r = run(
            &book,
            &format!(
                "{pre}{}",
                stroke(3, kind, &[(300., 300.), (300., 300.)], 10., None)
            ),
        );
        let strokes = r.chart.ink().strokes();
        assert_eq!(strokes.len(), 1, "{kind}");
        assert_eq!(strokes[0].points.len(), 1, "{kind}: a tap is one point");
        let s = raster(&book, &r.chart);
        assert!(
            is_ink(s.get(300, 300)),
            "{kind}: dot pixel {:?}",
            s.get(300, 300)
        );
        assert!(!is_ink(s.get(306, 300)), "{kind}: the dot is small");
    }
}

#[test]
fn pressure_varies_width_and_no_pressure_takes_the_ordinary_path() {
    let book = book();
    let pts: Vec<_> = (0..11).map(|i| (100. + 20. * i as f64, 400.)).collect();
    let mut script = String::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        let phase = ["down", "move", "up"][(i > 0) as usize + (i == pts.len() - 1) as usize];
        script += &format!(
            "pointer 1 pen {phase} {x} {y} {} p={}\n",
            2 * i,
            i as f64 / 10.
        );
    }
    let r = run(&book, &script);
    let s = &r.chart.ink().strokes()[0];
    let widths: Vec<f64> = (1..s.points.len()).map(|i| s.segment_width(i)).collect();
    assert!(widths.windows(2).all(|w| w[1] > w[0]), "{widths:?}");
    assert!(widths[widths.len() - 1] > 2.5 * widths[0], "{widths:?}");

    let mouse = run(
        &book,
        &format!("control pen 0\n{}", stroke(0, "mouse", &pts, 0., None)),
    );
    let m = &mouse.chart.ink().strokes()[0];
    assert!(m.points.iter().all(|p| p.pressure.is_none()));
    let w: Vec<f64> = (1..m.points.len()).map(|i| m.segment_width(i)).collect();
    assert!(w.iter().all(|x| *x == m.width), "constant width {w:?}");
}

#[test]
fn a_lifted_or_cancelled_pointer_stops_drawing() {
    let book = book();
    let mut script = stroke(
        1,
        "pen",
        &[(100., 100.), (150., 100.), (200., 100.)],
        0.,
        Some(0.5),
    );
    script += "pointer 1 pen move 250 100 20 p=0.5\n"; // after up: ignored
    script += "pointer 1 pen down 100 200 40 p=0.5\npointer 1 pen move 150 200 42 p=0.5\n";
    script += "pointer 1 pen cancel 150 200 44\npointer 1 pen move 200 200 46 p=0.5\n";
    let r = run(&book, &script);
    let ink = r.chart.ink();
    assert_eq!(ink.strokes().len(), 1, "the cancelled stroke is dropped");
    assert_eq!(ink.strokes()[0].points.len(), 3, "nothing after the lift");
    assert!(ink.open_stroke().is_none());
    assert_eq!(r.router.active(), 0);
}

#[test]
fn capture_follows_a_stroke_outside_the_view_and_back() {
    let book = book();
    let pts = [
        (700., 300.),
        (800., 300.),
        (900., 300.),
        (1200., 320.),
        (760., 340.),
        (700., 340.),
    ];
    let r = run(
        &book,
        &format!("control pen 0\n{}", stroke(0, "mouse", &pts, 0., None)),
    );
    let s = &r.chart.ink().strokes()[0];
    assert_eq!(s.points.len(), pts.len(), "every sample kept, outside too");
    let t = r.chart.transform();
    let far = s
        .points
        .iter()
        .map(|p| t.offset.0 + p.at.0 * t.scale)
        .fold(0., f64::max);
    assert_eq!(far, 1200.);
    // A down outside the view does not start a stroke.
    let out = run(
        &book,
        &format!(
            "control pen 0\n{}",
            stroke(0, "mouse", &[(900., 10.), (700., 10.)], 0., None)
        ),
    );
    assert!(out.chart.ink().strokes().is_empty());
}

#[test]
fn focus_loss_cancels_the_open_stroke() {
    let book = book();
    let mut script =
        "control pen 0\npointer 0 mouse down 100 100 0\npointer 0 mouse move 150 120 8\n"
            .to_string();
    script += "blur 10\npointer 0 mouse move 200 140 16\npointer 0 mouse up 200 140 20\n";
    let r = run(&book, &script);
    assert!(r.chart.ink().strokes().is_empty());
    assert!(r.chart.ink().open_stroke().is_none());
    assert_eq!(r.router.active(), 0);
}

#[test]
fn a_second_touch_cancels_and_a_landing_pen_rejects_the_palm() {
    let book = book();
    // Second touch: the first touch's stroke is cancelled; neither inks.
    let mut two = "control pen 0\npointer 1 touch down 100 100 0\npointer 1 touch move 140 100 8\n"
        .to_string();
    two += "pointer 2 touch down 300 300 10\npointer 1 touch move 180 100 16\npointer 2 touch move 320 300 18\n";
    two += "pointer 1 touch up 180 100 20\npointer 2 touch up 320 300 22\n";
    let r = run(&book, &two);
    assert!(
        r.chart.ink().strokes().is_empty(),
        "{:?}",
        r.chart.ink().strokes()
    );

    // Palm: a resting touch, then a pen lands. The pen writes, the palm
    // stroke is dropped, and later touches do not ink.
    let mut palm =
        "control pen 0\npointer 5 touch down 400 500 0\npointer 5 touch move 405 505 8\n"
            .to_string();
    palm += &stroke(
        9,
        "pen",
        &[(200., 200.), (240., 210.), (280., 220.)],
        10.,
        Some(0.6),
    );
    palm += "pointer 5 touch up 410 505 30\n";
    palm += &stroke(
        6,
        "touch",
        &[(100., 600.), (150., 600.), (200., 600.)],
        40.,
        None,
    );
    let r = run(&book, &palm);
    let s = r.chart.ink().strokes();
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].device, PointerKind::Pen);
    assert!(r.chart.ink().pen_seen());
}

#[test]
fn ink_attaches_to_the_same_page_points_at_100_and_125_percent() {
    let book = book();
    let t100 = Replayer::new(&book).unwrap().chart.transform();
    let page = [(100., 120.), (140., 130.), (180., 150.)];
    let view = |t: stavro_graphics::Transform| -> Vec<(f64, f64)> {
        page.iter()
            .map(|(x, y)| (t.offset.0 + x * t.scale, t.offset.1 + y * t.scale))
            .collect()
    };
    let a = run(
        &book,
        &format!(
            "control pen 0\n{}",
            stroke(0, "mouse", &view(t100), 0., None)
        ),
    );
    let mut zoomed = Replayer::new(&book).unwrap();
    zoomed.run("key z 0").unwrap();
    let t125 = zoomed.chart.transform();
    assert!((t125.scale - 1.25).abs() < 1e-9);
    zoomed
        .run(&format!(
            "control pen 0\n{}",
            stroke(0, "mouse", &view(t125), 10., None)
        ))
        .unwrap();
    let pa: Vec<_> = a.chart.ink().strokes()[0]
        .points
        .iter()
        .map(|p| p.at)
        .collect();
    let pb: Vec<_> = zoomed.chart.ink().strokes()[0]
        .points
        .iter()
        .map(|p| p.at)
        .collect();
    for (x, y) in pa.iter().zip(&pb) {
        assert!(
            (x.0 - y.0).abs() < 1e-9 && (x.1 - y.1).abs() < 1e-9,
            "{pa:?} vs {pb:?}"
        );
    }
    // A stroke drawn at 100% follows the page to 125%.
    let mut b = run(
        &book,
        &format!(
            "control pen 0\n{}",
            stroke(0, "mouse", &view(t100), 0., None)
        ),
    );
    b.run("key z 100").unwrap();
    let s = raster(&book, &b.chart);
    let (x, y) = view(b.chart.transform())[1];
    assert!(is_ink(s.get(x.round() as u32, y.round() as u32)));
}

#[test]
fn predictions_are_display_only() {
    let book = book();
    let pts: Vec<_> = (0..12)
        .map(|i| (100. + 15. * i as f64, 300. + (i * i) as f64))
        .collect();
    let plain = stroke(1, "pen", &pts, 0., Some(0.5));
    let mut predicted = String::new();
    for (i, line) in plain.lines().enumerate() {
        predicted += line;
        predicted += "\n";
        if i > 0 && i + 1 < pts.len() {
            predicted += &format!(
                "predict 1 {} {},{} {},{}\n",
                2 * i,
                pts[i].0 + 30.,
                500.,
                900.,
                900.
            );
        }
    }
    let a = run(&book, &plain);
    let b = run(&book, &predicted);
    assert_eq!(replay::ink_summary(&a.chart), replay::ink_summary(&b.chart));
    assert!(b.chart.ink().predicted().is_empty(), "cleared at lift");

    // Mid-stroke the prediction is drawn but not part of the stroke.
    let mut mid = Replayer::new(&book).unwrap();
    let head: String = predicted
        .lines()
        .take(3)
        .map(|l| format!("{l}\n"))
        .collect();
    mid.run(&head).unwrap();
    assert!(!mid.chart.ink().predicted().is_empty());
    let open = mid.chart.ink().open_stroke().unwrap();
    assert!(open.points.iter().all(|p| p.at.1 < 450.));
}

#[test]
fn smoothing_lag_is_measured_against_the_raw_path() {
    let book = book();
    let r = run(&book, replay::FIXTURES[0].1);
    let lag = smoothing_lag(&r.chart.ink().strokes()[0]);
    assert!(lag.mean > 0. && lag.max >= lag.mean, "{lag:?}");
    assert!(lag.mean_ms > 0. && lag.mean_ms < 8., "{lag:?}");
    let raw = r.chart.ink().strokes()[0].path(false);
    let pts: Vec<_> = r.chart.ink().strokes()[0]
        .points
        .iter()
        .map(|p| p.at)
        .collect();
    assert_eq!(raw, pts, "smoothing off draws the raw samples");
}

#[test]
fn velocity_comes_from_timestamps() {
    let book = book();
    // 10 units per 2 ms = 5000 units/s along x.
    let pts: Vec<_> = (0..8).map(|i| (100. + 10. * i as f64, 300.)).collect();
    let r = run(
        &book,
        &format!("control pen 0\n{}", stroke(0, "mouse", &pts, 0., None)),
    );
    let v = r.chart.ink().strokes()[0].points.last().unwrap().velocity;
    assert!((v.0 - 5000.).abs() < 1., "{v:?}");
    assert!(v.1.abs() < 1e-6);
}

#[test]
fn highlighter_eraser_and_undo() {
    let book = book();
    let mut script = "control pen 0\ncontrol color 24,84,160 0\n".to_string();
    script += &stroke(0, "mouse", &[(100., 300.), (300., 300.)], 0., None);
    script += "control highlighter 10\n";
    script += &stroke(0, "mouse", &[(100., 400.), (300., 400.)], 20., None);
    let r0 = run(&book, &script);
    let s = r0.chart.ink().strokes();
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].color, [24, 84, 160, 255]);
    assert_eq!(s[1].kind, StrokeKind::Highlighter);
    script += "control eraser 40\n";
    script += &stroke(0, "mouse", &[(200., 280.), (200., 320.)], 50., None);
    let r1 = run(&book, &script);
    assert_eq!(
        r1.chart.ink().strokes().len(),
        1,
        "the crossed stroke is erased"
    );
    let r2 = run(&book, &format!("{script}control undo 80\n"));
    assert_eq!(r2.chart.ink().strokes().len(), 2);
    let r3 = run(
        &book,
        &format!("{script}control undo 80\ncontrol undo 81\ncontrol redo 82\n"),
    );
    assert_eq!(r3.chart.ink().strokes().len(), 2);
    assert!(r3.chart.ink().can_redo());
    let r4 = run(&book, &format!("{script}control clear 80\n"));
    assert!(r4.chart.ink().strokes().is_empty());
    let r5 = run(
        &book,
        &format!("{script}control clear 80\ncontrol undo 81\n"),
    );
    assert_eq!(r5.chart.ink().strokes().len(), 1);
    assert_eq!(PALETTE.len(), 4);
}
