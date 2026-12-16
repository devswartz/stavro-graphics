//! M4 keeps the M0 page unchanged: the painter calls the chart records for
//! the M0 content (everything up to its first balanced top-level restore)
//! hash to the values recorded on the M3 revision, before any M4 code.

use stavro_graphics::recording::{Op, Surface};
use stavro_graphics::{dispatch, Event, Point, View};
use stavro_graphics_demo::chart::{
    ChartConfig, FixtureChart, IPAD_PORTRAIT, MAC_WINDOW, PRINT, PRINT_LYRIC_SIZE,
};
use stavro_graphics_skia::fonts::bundled;
use std::time::Duration;

/// FNV-1a over the Debug text of the ops (f64 Debug is shortest round-trip,
/// so equal text means bit-equal coordinates).
fn fnv(ops: &[Op]) -> u64 {
    let text = format!("{ops:?}");
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// The ops of the first balanced top-level save/restore block.
fn m0_prefix(ops: &[Op]) -> &[Op] {
    let mut depth = 0i32;
    for (i, op) in ops.iter().enumerate() {
        match op {
            Op::Save => depth += 1,
            Op::Restore => {
                depth -= 1;
                if depth == 0 {
                    return &ops[..=i];
                }
            }
            _ => {}
        }
    }
    ops
}

fn case(width: f64, lyric: f64, zoom: bool) -> u64 {
    let book = bundled::book().unwrap();
    let mut chart = FixtureChart::new(&ChartConfig::bundled(width, lyric), &book).unwrap();
    let t0 = Duration::from_secs(1);
    if zoom {
        dispatch(&mut chart, Event::Key("z"), t0);
    }
    let r = chart.words().iter().find(|w| w.text == "lamp").unwrap().rects[0];
    let at = chart
        .transform()
        .to_view(Point(r.0 + r.2 / 2., r.1 + r.3 / 2.));
    assert!(dispatch(&mut chart, Event::Click(at), t0).handled);
    dispatch(&mut chart, Event::Frame, t0 + Duration::from_millis(200));
    let mut s = Surface::default();
    chart.render(&mut s.painter());
    fnv(m0_prefix(&s.ops))
}

#[test]
fn m0_chart_ops_are_unchanged() {
    let got = [
        case(PRINT.1, PRINT_LYRIC_SIZE, false),
        case(PRINT.1, PRINT_LYRIC_SIZE, true),
        case(IPAD_PORTRAIT.1, 16., false),
        case(MAC_WINDOW.1, 16., true),
    ];
    assert_eq!(got, EXPECTED);
}

/// Recorded on 50b5ca3 (M3), before any M4 change.
const EXPECTED: [u64; 4] = [
    0x56870a427f4bbe75,
    0xafdb99ce88ea6244,
    0x9e3367a2f3ebc359,
    0x64ac7ec0adbc2376,
];
