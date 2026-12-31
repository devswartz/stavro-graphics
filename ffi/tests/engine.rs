//! The FFI object API exactly as Swift calls it, minus the C ABI: create,
//! resize, render to RGBA, input, frames, accessibility text and PDF export.
//! Runs on Linux with the same Skia raster backend the Apple apps use.
#![forbid(unsafe_code)]

use stavro_graphics_ffi::*;
use std::sync::Arc;

const PAPER: [u8; 3] = [255, 253, 248];
const BACKGROUND: [u8; 3] = [226, 224, 220];

fn engine(page: PageWidth, w: f64, h: f64, scale: f64) -> Arc<ChartEngine> {
    ChartEngine::new(page, w, h, scale).expect("engine starts")
}

fn px(f: &Frame, x: u32, y: u32) -> [u8; 4] {
    let i = (y * f.bytes_per_row + x * 4) as usize;
    [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2], f.rgba[i + 3]]
}

fn rgb(p: [u8; 4]) -> [u8; 3] {
    [p[0], p[1], p[2]]
}

fn state(e: &ChartEngine) -> EngineState {
    e.state().unwrap()
}

/// Centre of `word`'s first rect in view points at the initial transform
/// (100%, page origin at (24, 24)), from the same layout the engine uses.
fn word_point(e: &ChartEngine, word: &str) -> (f64, f64) {
    use stavro_graphics_chart::chart::{ChartConfig, FixtureChart};
    use stavro_graphics_skia::fonts::bundled;
    let s = state(e);
    let book = bundled::book().unwrap();
    let chart = FixtureChart::new(&ChartConfig::bundled(s.page_width, 16.), &book).unwrap();
    let r = chart.words().iter().find(|w| w.text == word).unwrap().rects[0];
    (
        s.offset_x + s.zoom * (r.0 + r.2 / 2.),
        s.offset_y + s.zoom * (r.1 + r.3 / 2.),
    )
}

fn settle(e: &ChartEngine, mut t: f64) -> (f64, u32) {
    let mut frames = 0;
    loop {
        t += 1. / 60.;
        frames += 1;
        let r = e.frame(t);
        assert!(frames < 100, "fade never settled");
        if !r.wants_frame {
            return (t, frames);
        }
    }
}

#[test]
fn renders_rgba_at_the_device_scale_with_paper_on_a_neutral_background() {
    for scale in [1., 2.] {
        let e = engine(PageWidth::IpadPortrait, 820., 1100., scale);
        let f = e.render().unwrap();
        assert_eq!(
            (f.width, f.height),
            ((820. * scale) as u32, (1100. * scale) as u32)
        );
        assert_eq!(f.bytes_per_row, f.width * 4);
        assert_eq!(f.rgba.len() as u32, f.bytes_per_row * f.height);
        assert_eq!(f.device_scale, scale);
        // Every pixel is opaque.
        assert!(f.rgba.chunks(4).all(|p| p[3] == 255));
        // Page origin is at (24, 24) points.
        let s = scale as u32;
        assert_eq!(rgb(px(&f, 10 * s, 10 * s)), BACKGROUND);
        assert_eq!(rgb(px(&f, 30 * s, 30 * s)), PAPER);
        // Some ink: dark text pixels exist.
        assert!(f
            .rgba
            .chunks(4)
            .any(|p| p[0] < 80 && p[1] < 80 && p[2] < 80));
        assert_eq!(state(&e).renders, 1);
    }
}

#[test]
fn a_click_on_a_word_fades_in_over_200_ms_then_the_engine_goes_idle() {
    let e = engine(PageWidth::MacWindow, 1100., 900., 2.);
    let (x, y) = word_point(&e, "lamp");
    let r = e.click(x, y, 10.0);
    assert_eq!(
        r,
        Reply {
            handled: true,
            repaint: true,
            wants_frame: true,
            capture: false,
        }
    );
    assert_eq!(state(&e).selected_word.as_deref(), Some("lamp"));
    assert!(state(&e).animating);
    let (t, frames) = settle(&e, 10.0);
    // 200 ms at 60 Hz: 12 frames, the 12th lands at 200 ms and finishes.
    assert!((12..=13).contains(&frames), "{frames} frames");
    assert!(!state(&e).animating);
    // Idle: two seconds of frames request nothing and repaint nothing.
    for i in 1..=120 {
        let r = e.frame(t + f64::from(i) / 60.);
        assert_eq!(r, Reply::default(), "idle frame {i}");
    }
    // Rendering is host-driven only.
    assert_eq!(state(&e).renders, 0);
    assert_eq!(state(&e).layouts, 1, "no re-layout during the fade");
    // A click outside any word leaves the selection alone.
    assert!(!e.click(5., 5., t + 3.).handled);
    assert_eq!(state(&e).selected_word.as_deref(), Some("lamp"));
}

#[test]
fn z_toggles_100_and_125_percent_keeping_the_page_origin() {
    let e = engine(PageWidth::IpadPortrait, 820., 1100., 2.);
    let before = state(&e);
    let r = e.key("z".into(), 1.);
    assert!(r.handled && r.repaint && !r.wants_frame);
    let s = state(&e);
    assert_eq!(s.zoom, 1.25);
    assert_eq!((s.offset_x, s.offset_y), (before.offset_x, before.offset_y));
    assert_eq!(state(&e).zoom, 1.25);
    e.key("Z".into(), 2.);
    assert_eq!(state(&e).zoom, 1.);
    assert!(!e.key("x".into(), 3.).handled);
}

#[test]
fn pinch_samples_apply_in_order_with_fractional_factors_and_a_fixed_focal_point() {
    let e = engine(PageWidth::IpadPortrait, 820., 1100., 2.);
    let anchor = (252.5, 148.25);
    let page = |s: &EngineState| {
        (
            (anchor.0 - s.offset_x) / s.zoom,
            (anchor.1 - s.offset_y) / s.zoom,
        )
    };
    let p0 = page(&state(&e));
    let samples: Vec<ZoomSample> = [
        (250e-6, 0.5),
        (1500e-6, 1.5),
        (4125e-6, -0.25),
        (4125e-6, 1.25),
        (13375e-6, 2.),
    ]
    .into_iter()
    .map(|(t, steps)| ZoomSample {
        factor: 1.1_f64.powf(steps),
        focal_x: anchor.0,
        focal_y: anchor.1,
        time: 100. + t,
    })
    .collect();
    let r = e.zoom(samples);
    assert!(r.handled && r.repaint);
    // M3: each sample eases over 200 ms; the focal point's page point stays.
    e.frame(100.1);
    let mid = state(&e);
    assert!(mid.zoom > 1. && mid.zoom < 1.61051);
    let pm = page(&mid);
    assert!((pm.0 - p0.0).abs() < 1e-9 && (pm.1 - p0.1).abs() < 1e-9);
    e.frame(100. + 13375e-6 + 0.2);
    let s = state(&e);
    assert!((s.zoom - 1.61051).abs() < 1e-9, "{}", s.zoom);
    let p1 = page(&s);
    assert!((p1.0 - p0.0).abs() < 1e-9 && (p1.1 - p0.1).abs() < 1e-9);
    // Order matters when focal points differ: two orders, two results.
    let a = engine(PageWidth::IpadPortrait, 820., 1100., 1.);
    let b = engine(PageWidth::IpadPortrait, 820., 1100., 1.);
    let s1 = ZoomSample {
        factor: 2.,
        focal_x: 100.,
        focal_y: 100.,
        time: 1.,
    };
    let s2 = ZoomSample {
        factor: 0.75,
        focal_x: 400.,
        focal_y: 300.,
        time: 1.,
    };
    a.zoom(vec![s1, s2]);
    b.zoom(vec![s2, s1]);
    a.frame(1.2);
    b.frame(1.2);
    assert_ne!(
        (state(&a).offset_x, state(&a).offset_y),
        (state(&b).offset_x, state(&b).offset_y)
    );
    // Invalid factors are rejected without changing the view.
    let before = state(&e);
    for factor in [0., -1., f64::NAN, f64::INFINITY] {
        assert!(
            !e.zoom(vec![ZoomSample {
                factor,
                focal_x: 1.,
                focal_y: 1.,
                time: 200.
            }])
            .handled
        );
    }
    assert_eq!(state(&e).zoom, before.zoom);
}

#[test]
fn pan_moves_the_page_and_clicks_follow_it() {
    let e = engine(PageWidth::MacWindow, 1100., 900., 2.);
    let (x, y) = word_point(&e, "lamp");
    let r = e.pan(-40., 25., 1.);
    assert!(r.handled && r.repaint);
    let s = state(&e);
    assert_eq!((s.offset_x, s.offset_y), (24. - 40., 24. + 25.));
    assert!(e.click(x - 40., y + 25., 2.).handled);
    assert_eq!(state(&e).selected_word.as_deref(), Some("lamp"));
}

#[test]
fn pencil_pressure_reaches_the_view_and_shows_in_the_rendered_stroke() {
    let e = engine(PageWidth::IpadPortrait, 820., 1100., 2.);
    let y = 1000.;
    let mut samples = vec![];
    for i in 0..=20 {
        let phase = match i {
            0 => PointerPhase::Down,
            20 => PointerPhase::Up,
            _ => PointerPhase::Move,
        };
        samples.push(PointerSample {
            id: 7,
            kind: PointerKind::Pen,
            phase,
            x: 100. + 20. * f64::from(i),
            y,
            time: 5. + f64::from(i) * 0.004,
            pressure: Some(f64::from(i) / 20.),
            altitude: None,
            azimuth: None,
            eraser: false,
            shift: false,
            alt: false,
            command: false,
        });
    }
    let r = e.pointer(samples);
    assert!(r.handled && r.repaint && r.capture && !r.wants_frame);
    assert_eq!(state(&e).ink_strokes, 1);
    let f = e.render().unwrap();
    // Count pen-red pixels across the stroke at the light and heavy ends.
    let thickness = |x_pt: f64| {
        let x = (x_pt * 2.) as u32;
        (((y - 10.) * 2.) as u32..((y + 10.) * 2.) as u32)
            .filter(|&yy| {
                let p = px(&f, x, yy);
                p[0] > 140 && p[1] < 120 && p[2] < 120
            })
            .count()
    };
    let (light, heavy) = (thickness(130.), thickness(470.));
    assert!(
        heavy > light && heavy >= 5,
        "light {light} px, heavy {heavy} px"
    );
}

#[test]
fn backing_scale_changes_keep_document_zoom_and_follow_view_rewraps() {
    let e = engine(PageWidth::FollowView, 900., 700., 1.);
    e.key("z".into(), 1.);
    let r = e.resize(900., 700., 2.).unwrap();
    assert!(r.repaint);
    let s = state(&e);
    assert_eq!(
        (s.zoom, s.device_scale, s.pixel_width, s.pixel_height),
        (1.25, 2., 1800, 1400)
    );
    assert_eq!(s.layouts, 1, "same width: no re-wrap");
    assert_eq!(e.render().unwrap().width, 1800);
    let r = e.resize(500., 700., 2.).unwrap();
    assert!(r.repaint);
    let s = state(&e);
    assert_eq!((s.page_width, s.layouts, s.zoom), (452., 2, 1.25));
    // A same-size resize asks for no repaint.
    assert!(!e.resize(500., 700., 2.).unwrap().repaint);
    // A fixed page never re-wraps.
    let f = engine(PageWidth::IpadPortrait, 820., 1100., 2.);
    f.resize(400., 600., 3.).unwrap();
    assert_eq!((state(&f).page_width, state(&f).layouts), (768., 1));
}

#[test]
fn text_elements_follow_zoom_and_pan_for_voiceover() {
    let e = engine(PageWidth::MacWindow, 1100., 200., 2.);
    let before = e.text_elements();
    assert_eq!(before[0].role, TextRole::Title);
    assert_eq!(before.last().unwrap().role, TextRole::Staff);
    assert!(before.iter().any(|t| t.role == TextRole::Chord));
    assert!(before[0].visible);
    // The staff sits below a 200 pt tall view.
    assert!(!before.last().unwrap().visible);
    e.key("z".into(), 1.);
    let after = e.text_elements();
    for (a, b) in before.iter().zip(&after) {
        assert_eq!(a.text, b.text);
        assert!((b.bounds.width - a.bounds.width * 1.25).abs() < 1e-9);
        assert!((b.bounds.x - (24. + (a.bounds.x - 24.) * 1.25)).abs() < 1e-9);
    }
    e.pan(0., -10_000., 2.);
    assert!(e.text_elements().iter().all(|t| !t.visible));
}

#[test]
fn export_pdf_writes_the_validated_print_sheet() {
    let dir = std::env::temp_dir().join(format!("stavro-ffi-{}", std::process::id()));
    let path = dir.join("nested/sheet.pdf");
    let e = engine(PageWidth::IpadPortrait, 820., 1100., 2.);
    // The live view's state does not leak into the sheet.
    e.key("z".into(), 1.);
    let out = e.export_pdf(path.to_string_lossy().into_owned()).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(out.bytes, bytes.len() as u64);
    assert_eq!((out.page_width, out.page_height), (612., 792.));
    assert_eq!(out.word, "lamp");
    assert!(out.lower.width > out.upper.width);
    assert!(out.summary_json.contains("\"upper\""));
    // Two exports of the same sheet produce the same drawing (same size).
    let again = e
        .export_pdf(dir.join("again.pdf").to_string_lossy().into_owned())
        .unwrap();
    assert_eq!(again.upper, out.upper);
    // A path that cannot be written (its parent is a file) is an Export
    // error, not a success, on every OS.
    let blocker = dir.join("a-file");
    std::fs::write(&blocker, b"x").unwrap();
    let bad = e.export_pdf(blocker.join("sheet.pdf").to_string_lossy().into_owned());
    assert!(matches!(bad, Err(EngineError::Export { .. })), "{bad:?}");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn invalid_sizes_and_times_fail_visibly() {
    for (w, h, s) in [
        (0., 100., 1.),
        (100., -1., 1.),
        (100., 100., 0.),
        (f64::NAN, 1., 1.),
        (20000., 10., 1.),
    ] {
        assert!(
            matches!(
                ChartEngine::new(PageWidth::MacWindow, w, h, s),
                Err(EngineError::InvalidSize { .. })
            ),
            "{w} {h} {s}"
        );
    }
    assert!(matches!(
        ChartEngine::new(PageWidth::Fixed { width: 10. }, 100., 100., 1.),
        Err(EngineError::InvalidSize { .. })
    ));
    let e = engine(PageWidth::MacWindow, 1100., 900., 1.);
    assert!(matches!(
        e.resize(0., 1., 1.),
        Err(EngineError::InvalidSize { .. })
    ));
    // The failed resize left the engine usable at its old size.
    assert_eq!(e.render().unwrap().width, 1100);
    let (x, y) = word_point(&e, "lamp");
    assert_eq!(e.click(x, y, -1.), Reply::default());
    assert_eq!(e.click(x, y, f64::NAN), Reply::default());
    assert!(e.click(x, y, 0.).handled);
}

#[test]
fn the_engine_is_send_and_sync_and_callable_from_other_threads() {
    let e = engine(PageWidth::MacWindow, 1100., 900., 1.);
    let handles: Vec<_> = (0..4)
        .map(|i| {
            let e = Arc::clone(&e);
            std::thread::spawn(move || e.pan(1., 0., f64::from(i)).handled)
        })
        .collect();
    assert!(handles.into_iter().all(|h| h.join().unwrap()));
    assert_eq!(state(&e).offset_x, 28.);
}

#[test]
fn bundled_fonts_load_through_the_platform_font_manager() {
    let fonts = bundled_fonts().unwrap();
    let families: Vec<&str> = fonts.iter().map(|f| f.family.as_str()).collect();
    assert_eq!(families, ["Noto Sans", "Noto Sans KR", "Bravura"]);
    assert!(fonts.iter().all(|f| f.glyphs > 10));
    assert!(library_version().starts_with("stavro-graphics-ffi 0."));
}

#[test]
fn bundled_replay_fixtures_match_through_the_engine() {
    let fixtures = replay_fixtures();
    assert_eq!(fixtures.len(), 5);
    for f in fixtures {
        let e = engine(PageWidth::Fixed { width: 768. }, 816., 640., 1.);
        e.replay(f.script.clone()).expect("replays");
        let got = e.ink_summary();
        assert_eq!(
            compare_ink(f.expected.clone(), got.clone()),
            None,
            "{}",
            f.name
        );
        assert!(compare_ink(f.expected, "{\"strokes\":[]}".into()).is_some());
    }
    assert!(compare_ink("{".into(), "{}".into()).is_some());
}

fn strokes(e: &ChartEngine) -> Vec<serde_json::Value> {
    let v: serde_json::Value = serde_json::from_str(&e.ink_summary()).unwrap();
    v["strokes"].as_array().unwrap().clone()
}

fn line(
    id: u64,
    kind: PointerKind,
    a: (f64, f64),
    b: (f64, f64),
    t0: f64,
    pressure: Option<f64>,
) -> Vec<PointerSample> {
    (0..=10)
        .map(|i| {
            let f = i as f64 / 10.;
            PointerSample {
                id,
                kind,
                phase: match i {
                    0 => PointerPhase::Down,
                    10 => PointerPhase::Up,
                    _ => PointerPhase::Move,
                },
                x: a.0 + (b.0 - a.0) * f,
                y: a.1 + (b.1 - a.1) * f,
                time: t0 + f * 0.1,
                pressure: pressure.map(|p| p * f + 0.1),
                altitude: pressure.map(|_| 1.),
                azimuth: pressure.map(|_| 0.5),
                eraser: false,
                shift: false,
                alt: false,
                command: false,
            }
        })
        .collect()
}

/// The same paths the Swift ControllerTests drive (pen vs mouse/finger,
/// predictions, cancel, shortcuts).
#[test]
fn pen_and_no_pen_paths_predictions_cancel_and_shortcuts() {
    let e = engine(PageWidth::MacWindow, 800., 600., 1.);
    e.set_pointer_fallback(false);
    let s = line(
        7,
        PointerKind::Pen,
        (100., 100.),
        (900., 120.),
        1.,
        Some(0.8),
    );
    assert!(e.pointer(s[..1].to_vec()).capture, "a pen always writes");
    e.pointer(s[1..].to_vec());
    assert_eq!(strokes(&e).len(), 1);
    assert!(state(&e).can_undo);
    assert_eq!(state(&e).active_pointers, 0);

    let e = engine(PageWidth::MacWindow, 800., 600., 1.);
    e.pointer(line(
        0,
        PointerKind::Mouse,
        (100., 100.),
        (200., 100.),
        1.,
        None,
    ));
    assert_eq!(strokes(&e).len(), 0, "Select: the mouse does not ink");
    e.control(InkControl::Tool { tool: InkTool::Pen });
    e.pointer(line(
        0,
        PointerKind::Mouse,
        (100., 200.),
        (200., 200.),
        2.,
        None,
    ));
    e.pointer(line(
        5,
        PointerKind::Touch,
        (100., 300.),
        (200., 300.),
        3.,
        None,
    ));
    assert_eq!(strokes(&e).len(), 2);
    e.control(InkControl::Undo);
    assert_eq!(strokes(&e).len(), 1);
    assert!(state(&e).can_redo);

    let s = line(
        3,
        PointerKind::Pen,
        (100., 100.),
        (300., 100.),
        1.,
        Some(0.5),
    );
    let a = engine(PageWidth::MacWindow, 800., 600., 1.);
    a.pointer(s[..5].to_vec());
    a.predicted(3, vec![ViewPoint { x: 400., y: 400. }], 1.05);
    a.pointer(s[5..].to_vec());
    let b = engine(PageWidth::MacWindow, 800., 600., 1.);
    b.pointer(s.clone());
    assert_eq!(strokes(&a), strokes(&b));
    let c = line(
        4,
        PointerKind::Pen,
        (100., 300.),
        (300., 300.),
        3.,
        Some(0.5),
    );
    a.pointer(c[..4].to_vec());
    a.cancel_pointers(3.1);
    assert_eq!(strokes(&a).len(), 1);
    assert_eq!(state(&a).active_pointers, 0);

    let e = engine(PageWidth::MacWindow, 800., 600., 1.);
    assert!(e.shortcut("p".into(), false, false).handled);
    assert_eq!(state(&e).tool, InkTool::Pen);
    assert!(e.shortcut("]".into(), false, false).handled);
    assert_eq!(Some(&state(&e).pen_width), pen_widths().last());
    assert!(!e.shortcut("q".into(), false, false).handled);
}

#[test]
fn motion_check_passes_through_the_ffi() {
    let report = stavro_graphics_ffi::motion_check().expect("motion check");
    let v: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["pass"], true, "{report}");
}

#[test]
fn viewport_check_passes_through_the_ffi() {
    let report = stavro_graphics_ffi::viewport_check().expect("viewport check");
    let v: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["pass"], true, "{report}");
}

#[test]
fn paths_check_passes_through_the_ffi() {
    let report = stavro_graphics_ffi::paths_check().expect("paths check");
    let v: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["pass"], true, "{report}");
    assert!(
        v["reference"]["mean_abs_diff"].as_f64().unwrap() <= 1.0,
        "{report}"
    );
}

fn viewport(e: &ChartEngine) -> serde_json::Value {
    serde_json::from_str(&e.viewport_summary()).unwrap()
}

/// M3 through the ffi as the Apple hosts drive it: five 10% magnify samples
/// 50 ms apart about one focal point with 120 Hz ticks settle exactly at
/// 1.1^5 on the first tick at or after 200 ms past the last sample; a wheel
/// notch and an arrow scroll by eased steps; a released pan flings and a
/// touch-down catches it without selecting.
#[test]
fn five_magnify_samples_settle_exactly_then_scroll_fling_and_catch() {
    let e = engine(PageWidth::MacWindow, 800., 600., 1.);
    let focal = (400., 300.);
    let s = state(&e);
    let page = (
        (focal.0 - s.offset_x) / s.zoom,
        (focal.1 - s.offset_y) / s.zoom,
    );
    let (t0, dt) = (10., 1. / 120.);
    let mut t = t0;
    let mut running = false;
    for i in 0..5 {
        let at = t0 + f64::from(i) * 0.05;
        while running && t + dt <= at {
            t += dt;
            running = e.frame(t).wants_frame;
        }
        let r = e.zoom(vec![ZoomSample {
            factor: 1.1,
            focal_x: focal.0,
            focal_y: focal.1,
            time: at,
        }]);
        running = r.wants_frame;
        assert!(running);
    }
    let mut ticks = 0;
    while running {
        t += dt;
        running = e.frame(t).wants_frame;
        ticks += 1;
        assert!(ticks < 1000);
    }
    let last = t0 + 0.2;
    assert!(
        t >= last + 0.2 - 1e-9 && t < last + 0.2 + dt + 1e-9,
        "settled at {t}"
    );
    let s = state(&e);
    assert_eq!(s.zoom, 1.1 * 1.1 * 1.1 * 1.1 * 1.1);
    assert!((s.offset_x + page.0 * s.zoom - focal.0).abs() < 1e-9);
    assert!((s.offset_y + page.1 * s.zoom - focal.1).abs() < 1e-9);

    t += 0.01;
    assert!(e.scroll(0., 40., t).wants_frame);
    e.key("ArrowDown".into(), t);
    while e.frame(t).wants_frame {
        t += dt;
    }
    let after = state(&e);
    assert!(
        (after.offset_y - (s.offset_y - 80.)).abs() < 1e-9,
        "{after:?}"
    );
    let selected = viewport(&e)["selected"].clone();

    t += 0.01;
    e.pan(0., -20., t);
    assert!(e.pan_end(0., -1500., t).wants_frame);
    t += 0.1;
    assert!(e.frame(t).wants_frame);
    let moving = state(&e).offset_y;
    assert!(moving < after.offset_y - 20. - 50.);
    let touch = |phase, time| PointerSample {
        id: 5,
        kind: PointerKind::Touch,
        phase,
        x: 100.,
        y: 100.,
        time,
        pressure: None,
        altitude: None,
        azimuth: None,
        eraser: false,
        shift: false,
        alt: false,
        command: false,
    };
    e.pointer(vec![touch(PointerPhase::Down, t)]);
    e.pointer(vec![touch(PointerPhase::Up, t + 0.05)]);
    let (t, _) = settle(&e, t + 0.05);
    assert_eq!(
        state(&e).offset_y,
        moving,
        "the catch holds the page where it was shown"
    );
    assert_eq!(
        viewport(&e)["selected"],
        selected,
        "the catching tap does not select"
    );
    assert!(!e.frame(t + 1.).wants_frame);
}

#[test]
fn images_check_passes_through_the_ffi() {
    let report = stavro_graphics_ffi::images_check().expect("images check");
    let v: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["pass"], true, "{report}");
    assert_eq!(v["moving"]["page_renders_while_moving"], 0, "{report}");
    assert_eq!(v["idle"]["frames_requested_idle_2s"], 0, "{report}");
}

#[test]
fn nested_check_passes_through_the_ffi() {
    let report = stavro_graphics_ffi::nested_check().expect("nested check");
    let v: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["pass"], true, "{report}");
    assert_eq!(v["parent_move"]["ops_changed"], 1, "{report}");
    assert_eq!(v["idle"]["frames_requested_idle_2s"], 0, "{report}");
}

#[test]
fn curl_check_passes_through_the_ffi() {
    let report = stavro_graphics_ffi::curl_check().expect("curl check");
    let v: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["pass"], true, "{report}");
    assert_eq!(v["reuse"]["page_renders_during_turns"], 0, "{report}");
    assert_eq!(v["idle"]["frames_requested_idle_2s"], 0, "{report}");
}

/// A memory warning: the purge releases the caches, state stays and the next
/// frame has the same pixels, on the chart, the gallery's cached pages and the
/// document.
#[test]
fn purge_releases_caches_and_keeps_state_and_pixels() {
    let e = engine(PageWidth::MacWindow, 800., 600., 1.);
    let mut t = 0.;
    let settle = |t: &mut f64| {
        for _ in 0..90 {
            *t += 1. / 60.;
            e.frame(*t);
            e.render().unwrap();
        }
    };
    // Ink, so there is user content to keep.
    e.control(InkControl::Tool { tool: InkTool::Pen });
    e.pointer(line(
        1,
        PointerKind::Pen,
        (100., 100.),
        (300., 140.),
        0.,
        None,
    ));
    for (keys, cached) in [(&[][..], false), (&["g", "j"], true), (&["7"], true)] {
        for k in keys {
            assert!(e.key((*k).into(), t).handled, "{k}");
            settle(&mut t);
        }
        e.zoom(vec![ZoomSample {
            factor: 1.1,
            focal_x: 400.,
            focal_y: 300.,
            time: t,
        }]);
        settle(&mut t);
        let before = e.render().unwrap();
        let summaries = || (e.ink_summary(), e.viewport_summary(), e.text_elements());
        let kept = summaries();
        let s0 = state(&e);
        let report = e.purge().unwrap();
        assert_eq!(report.released_surfaces > 0, cached, "{keys:?}: {report:?}");
        let document = keys == ["7"];
        assert_eq!(
            report.released_layouts > 0,
            document,
            "{keys:?}: {report:?}"
        );
        assert_eq!(offscreen(&e)["live_surfaces"], 0, "{keys:?}");
        let mut s1 = state(&e);
        assert_eq!(s1, s0, "{keys:?}");
        assert_eq!(summaries(), kept, "{keys:?}");
        let after = e.render().unwrap();
        s1 = state(&e);
        assert_eq!(s1.renders, s0.renders + 1);
        assert!(after.rgba == before.rgba, "{keys:?}: pixels differ");
    }
    assert_eq!(state(&e).ink_strokes, 1);
}

fn offscreen(e: &ChartEngine) -> serde_json::Value {
    serde_json::from_str(&e.offscreen_summary()).unwrap()
}

/// M5 through the ffi as the Apple hosts drive it: the board's caches are
/// rendered by the engine's own render call once the board is in view;
/// sliding the cached page renders nothing offscreen; editing the
/// annotation re-renders one cache into a recycled surface.
#[test]
fn the_engine_refreshes_the_board_caches_only_when_needed() {
    let e = engine(PageWidth::MacWindow, 800., 600., 1.);
    e.render().unwrap();
    assert_eq!(offscreen(&e)["renders"], 0, "the board is out of view");
    let mut t = 0.;
    let settle = |e: &ChartEngine, t: &mut f64| {
        for _ in 0..60 {
            *t += 1. / 60.;
            e.frame(*t);
        }
        e.render().unwrap();
    };
    e.key("g".into(), t);
    settle(&e, &mut t);
    e.key("j".into(), t);
    settle(&e, &mut t);
    let shown = offscreen(&e);
    assert_eq!(shown["renders"], 2, "page and annotation caches: {shown}");
    e.render().unwrap();
    assert_eq!(offscreen(&e), shown, "a repeat frame renders nothing");
    e.key("y".into(), t);
    for _ in 0..30 {
        t += 1. / 60.;
        e.frame(t);
        e.render().unwrap();
    }
    assert_eq!(offscreen(&e)["renders"], 2, "sliding the cached page");
    e.key("w".into(), t);
    e.render().unwrap();
    let edited = offscreen(&e);
    assert_eq!(
        edited["renders"], 3,
        "the edit re-renders one cache: {edited}"
    );
    assert_eq!(edited["surfaces_reused"], 1, "{edited}");
}

fn text(e: &ChartEngine) -> serde_json::Value {
    serde_json::from_str(&e.text_summary()).unwrap()
}

fn mouse(at: &serde_json::Value, phase: PointerPhase, time: f64, shift: bool) -> PointerSample {
    PointerSample {
        id: 0,
        kind: PointerKind::Mouse,
        phase,
        x: at[0].as_f64().unwrap(),
        y: at[1].as_f64().unwrap(),
        time,
        pressure: None,
        altitude: None,
        azimuth: None,
        eraser: false,
        shift,
        alt: false,
        command: false,
    }
}

/// M8 through the ffi as the Apple hosts drive it: 8 brings the text card
/// into view; a click between two characters places the caret; text keys
/// move it; Shift+click extends; End at a soft wrap is upstream; a drag
/// selects across the right-to-left block; typing an ink-shortcut letter
/// inserts it without touching the ink tool; Cmd+Z undoes; Escape leaves.
#[test]
fn text_card_through_the_ffi() {
    let e = engine(PageWidth::MacWindow, 900., 700., 2.);
    let mut t = 1.;
    assert!(!state(&e).text_focused);
    e.key("8".into(), t);
    let (t2, _) = settle(&e, t);
    t = t2;
    let s = text(&e);
    assert_eq!(s["shown"], true, "{s}");
    let pr = s["probes"].clone();
    assert!(pr.get("error").is_none(), "{pr}");
    let click = &pr["click"]["at"];
    e.pointer(vec![mouse(click, PointerPhase::Down, t, false)]);
    e.pointer(vec![mouse(click, PointerPhase::Up, t + 0.05, false)]);
    t += 0.1;
    let s = text(&e);
    assert!(state(&e).text_focused);
    assert_eq!(s["caret"][0], pr["click"]["offset"], "{s}");
    let before = s["texts"][0].as_str().unwrap().to_string();
    for _ in 0..3 {
        t += 0.05;
        assert!(
            e.text_key("ArrowRight".into(), false, false, false, t)
                .handled
        );
    }
    assert_ne!(text(&e)["caret"][0], s["caret"][0]);
    t += 0.05;
    e.text_key("End".into(), false, false, false, t);
    assert_eq!(text(&e)["caret"][1], "upstream", "{}", text(&e));
    t += 0.05;
    e.text_key("ArrowDown".into(), true, false, false, t);
    let s = text(&e);
    assert!(
        s["selection"][1].as_u64() > s["selection"][0].as_u64(),
        "{s}"
    );
    // Shift+click extends from the anchor.
    let to = &pr["drag_to"]["at"];
    t += 0.1;
    e.pointer(vec![mouse(click, PointerPhase::Down, t, false)]);
    e.pointer(vec![mouse(click, PointerPhase::Up, t + 0.02, false)]);
    let (from, to_b) = (pr["drag_from"].clone(), pr["drag_to"].clone());
    t += 0.1;
    e.pointer(vec![mouse(&from["at"], PointerPhase::Down, t, false)]);
    e.pointer(vec![mouse(&from["at"], PointerPhase::Up, t + 0.02, false)]);
    t += 0.1;
    e.pointer(vec![mouse(to, PointerPhase::Down, t, true)]);
    e.pointer(vec![mouse(to, PointerPhase::Up, t + 0.02, true)]);
    let s = text(&e);
    let (a, b) = (
        from["offset"].as_u64().unwrap(),
        to_b["offset"].as_u64().unwrap(),
    );
    assert_eq!(s["focus"], 1, "{s}");
    assert_eq!(
        s["selection"],
        serde_json::json!([a.min(b), a.max(b)]),
        "{s}"
    );
    // Typing p inserts it; the ink tool is unchanged.
    t += 0.1;
    e.pointer(vec![mouse(click, PointerPhase::Down, t, false)]);
    e.pointer(vec![mouse(click, PointerPhase::Up, t + 0.02, false)]);
    let tool = state(&e).tool;
    t += 0.1;
    assert!(e.text_key("p".into(), false, false, false, t).handled);
    assert_eq!(
        text(&e)["texts"][0].as_str().unwrap().len(),
        before.len() + 1
    );
    assert_eq!(state(&e).tool, tool);
    t += 0.05;
    e.text_key("z".into(), false, false, true, t);
    assert_eq!(text(&e)["texts"][0], before.as_str());
    t += 0.05;
    e.text_key("Escape".into(), false, false, false, t);
    assert!(!state(&e).text_focused);
}

/// The native text systems through the ffi: nothing to edit until the text
/// has focus, offsets in UTF-16, a composition in steps, reconversion of a
/// range, autocorrect's replacement, cancel, selection and geometry.
#[test]
fn text_input_through_the_ffi() {
    let span = |start, length| TextSpan { start, length };
    let e = engine(PageWidth::MacWindow, 900., 700., 2.);
    assert_eq!(e.text_input(), None);
    assert!(!e.text_commit("x".into(), None, 1.).handled);
    assert!(e.text_boxes(span(0, 1)).is_empty());
    e.key("8".into(), 1.);
    let (mut t, _) = settle(&e, 1.);
    let click = &text(&e)["probes"]["click"]["at"];
    e.pointer(vec![mouse(click, PointerPhase::Down, t, false)]);
    e.pointer(vec![mouse(click, PointerPhase::Up, t + 0.05, false)]);
    let now = |t: &mut f64| {
        *t += 0.1;
        *t
    };
    let get = |e: &ChartEngine| e.text_input().expect("a text target");
    let units = |s: &str| s.encode_utf16().collect::<Vec<_>>();
    let slice = |s: &str, r: TextSpan| {
        let (a, b) = (r.start as usize, (r.start + r.length) as usize);
        String::from_utf16(&units(s)[a..b]).unwrap()
    };

    // After the Hangul, whose UTF-8 and UTF-16 offsets differ.
    let start = get(&e);
    let word = start.value.find("한글").expect("Hangul in the text");
    let at = start.value[..word].encode_utf16().count() as u32;
    assert!(at < word as u32, "the Hebrew before it is two bytes each");
    e.text_select(at + 2, at + 2, now(&mut t));
    let s = get(&e);
    assert_eq!((s.selection, s.caret), (span(at + 2, 0), at + 2));
    assert_eq!(s.marked, None);

    // Three steps, one commit.
    for step in ["ㅎ", "하", "한"] {
        assert!(
            e.text_preedit(step.into(), Some(span(1, 0)), None, now(&mut t))
                .handled
        );
        let s = get(&e);
        assert_eq!(s.marked, Some(span(at + 2, 1)));
        assert_eq!(slice(&s.value, s.marked.unwrap()), step);
        assert!(s.candidate.height > 0. && s.candidate.width > 0.);
    }
    e.text_commit("한".into(), None, now(&mut t));
    let s = get(&e);
    assert_eq!(slice(&s.value, span(at, 3)), "한글한");
    assert_eq!((s.marked, s.caret), (None, at + 3));

    // Reconversion marks existing text; cancelling restores it.
    let before = get(&e).value;
    e.text_preedit("국".into(), None, Some(span(at, 2)), now(&mut t));
    let s = get(&e);
    assert_eq!(slice(&s.value, span(at, 2)), "국한");
    e.text_preedit(String::new(), None, None, now(&mut t));
    assert_eq!(get(&e).value, before);

    // unmarkText keeps the text; a replacement names its own range.
    e.text_select(at, at, now(&mut t));
    e.text_preedit("가나".into(), Some(span(0, 1)), None, now(&mut t));
    e.text_finish(now(&mut t));
    let s = get(&e);
    assert_eq!(
        (s.marked, slice(&s.value, span(at, 2))),
        (None, "가나".into())
    );
    e.text_commit("다".into(), Some(span(at, 2)), now(&mut t));
    assert_eq!(get(&e).value, before.replacen("한글", "다한글", 1));

    // A range's boxes, and back from a box to its offset.
    let boxes = e.text_boxes(span(at, 1));
    assert_eq!(boxes.len(), 1, "{boxes:?}");
    let b = boxes[0];
    let caret = e.text_boxes(span(at, 0))[0];
    assert!(caret.width < b.width && (caret.x + caret.width / 2. - b.x).abs() < 1.);
    let near = |x| e.text_offset_near(x, b.y + b.height / 2.);
    assert_eq!(near(b.x + 0.1 * b.width), Some(at));
    assert_eq!(near(b.x + 0.9 * b.width), Some(at + 1));

    // The caret end of a backward selection.
    e.text_select(at + 2, at, now(&mut t));
    let s = get(&e);
    assert_eq!((s.selection, s.caret), (span(at, 2), at));

    // Losing focus keeps the composition's text.
    e.text_preedit("라".into(), None, None, now(&mut t));
    let shown = get(&e).value;
    e.focus(false, now(&mut t));
    e.focus(true, now(&mut t));
    let s = get(&e);
    assert_eq!((s.value, s.marked), (shown, None));
}

#[test]
fn text_check_passes_through_the_ffi() {
    let report = stavro_graphics_ffi::text_check().expect("text check");
    let v: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["pass"], true, "{report}");
    assert_eq!(v["idle"]["frames_requested_idle_2s"], 0, "{report}");
    let g: serde_json::Value = serde_json::from_str(&text_geometry().unwrap()).unwrap();
    assert_eq!(g["blocks"].as_array().unwrap().len(), 2);
}

#[test]
fn print_check_passes_through_the_ffi() {
    let dir = std::env::temp_dir().join(format!("stavro-ffi-m9-{}", std::process::id()));
    let report = stavro_graphics_ffi::print_check(Some(dir.to_string_lossy().into_owned()))
        .expect("print check");
    let v: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["pass"], true);
    for f in [
        "m9-letter.pdf",
        "m9-a4.pdf",
        "m9-overlay-letter.pdf",
        "m9-letter-300dpi.png",
        "print-check.json",
    ] {
        assert!(dir.join(f).metadata().unwrap().len() > 0, "{f}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn print_exports_and_the_cmd_p_preview_through_the_ffi() {
    let pdf = stavro_graphics_ffi::print_pdf("a4".into(), false).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    let overlay = stavro_graphics_ffi::print_pdf("letter".into(), true).unwrap();
    assert!(overlay.starts_with(b"%PDF") && overlay.len() < pdf.len());
    let png = stavro_graphics_ffi::print_png("letter".into(), 72.).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    assert!(stavro_graphics_ffi::print_pdf("legal".into(), false).is_err());

    let e = engine(PageWidth::MacWindow, 900., 700., 2.);
    // Not the preview's: an ink shortcut stays the host's.
    assert!(!e.preview_key("v".into(), false, false, 1.).handled);
    let r = e.preview_key("p".into(), true, false, 1.);
    assert!(r.handled && r.repaint);
    assert!(state(&e).preview_open);
    // While open, every key is the preview's: V does not change the tool.
    let tool = state(&e).tool;
    assert!(e.preview_key("v".into(), false, false, 1.1).handled);
    assert_eq!(state(&e).tool, tool);
    e.preview_key("a".into(), false, false, 1.2);
    assert_eq!(state(&e).paper, "a4");
    let r = e.preview_key("Escape".into(), false, false, 1.3);
    assert!(r.handled && !state(&e).preview_open);
    e.preview_key("p".into(), true, false, 1.4);
    e.preview_key("p".into(), true, false, 1.5);
    assert!(!state(&e).preview_open);
}

fn work(e: &ChartEngine) -> serde_json::Value {
    serde_json::from_str(&e.work_summary()).unwrap()
}

/// The Apple hosts' report: a caret that moves repaints its own pixels, runs
/// no cached page's drawing again, and gives the pixels of a whole repaint.
#[test]
fn a_moved_caret_repaints_only_itself_and_the_work_is_reported() {
    let e = engine(PageWidth::MacWindow, 800., 600., 2.);
    e.key("8".into(), 1.);
    let (t, _) = settle(&e, 1.);
    let at = text(&e)["probes"]["click"]["at"].clone();
    e.pointer(vec![mouse(&at, PointerPhase::Down, t, false)]);
    e.pointer(vec![mouse(&at, PointerPhase::Up, t, false)]);
    assert!(state(&e).text_focused);
    e.render().unwrap();
    let before = work(&e);
    e.text_key("ArrowRight".into(), false, false, false, t);
    let part = e.render().unwrap();
    e.presented();
    let after = work(&e);
    let spent = |set: &str, count: &str| {
        let n = |w: &serde_json::Value| w["work"][set][count].as_u64().unwrap();
        n(&after) - n(&before)
    };
    let whole = u64::from(part.width) * u64::from(part.height);
    assert_eq!(spent("frames", "replays"), 1);
    assert!(spent("frames", "repainted_pixels") > 0, "{after}");
    assert!(spent("frames", "repainted_pixels") * 20 < whole, "{after}");
    assert!(spent("frames", "skipped") > 0, "{after}");
    assert_eq!(spent("frames", "presented_pixels"), whole);
    assert_eq!(spent("caches", "replays"), 0, "{after}");
    assert_eq!(after["frames_drawn"], state(&e).renders);
    assert!(after["draw_ms"]["median"].as_f64().unwrap() > 0.);

    // A purge changes nothing on the page and asks for the whole frame.
    e.purge().unwrap();
    e.resize(801., 600., 2.).unwrap();
    e.render().unwrap();
    e.resize(800., 600., 2.).unwrap();
    assert!(e.render().unwrap().rgba == part.rgba, "pixels differ");
}
