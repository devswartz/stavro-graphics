//! M4 keeps the M0 page unchanged: the painter calls the chart records for
//! the M0 content (its last balanced top-level save/restore block; the M4
//! gallery card is drawn as an earlier block) hash to pinned values.
//!
//! Glyph advances come from each OS's font scaler, so the exact coordinates,
//! and the hashes, differ by platform (M0 compares targets with tolerances).
//! The Linux values were recorded on the M3 revision, before any M4 code;
//! the M4 revision reproduces them, so the chart's block is unchanged. The
//! Windows and macOS values were recorded by CI on that first M4 revision
//! (`3a1cfa9`), whose chart code is the one Linux proved unchanged; from
//! then on they catch any drift on those platforms too.

use stavro_application::{dispatch, Event, View};
use stavro_graphics::recording::{top_level_blocks, Op, Surface};
use stavro_graphics::Point;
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

/// The ops of the last balanced top-level save/restore block (the chart's).
fn m0_prefix(ops: &[Op]) -> &[Op] {
    match top_level_blocks(ops).pop() {
        Some(r) => &ops[r],
        None => ops,
    }
}

fn case(width: f64, lyric: f64, zoom: bool) -> u64 {
    let book = bundled::book().unwrap();
    let mut chart = FixtureChart::new(&ChartConfig::bundled(width, lyric), &book).unwrap();
    let t0 = Duration::from_secs(1);
    if zoom {
        dispatch(&mut chart, Event::Key("z"), t0);
    }
    let r = chart
        .words()
        .iter()
        .find(|w| w.text == "lamp")
        .unwrap()
        .rects[0];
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
    assert_eq!(
        got,
        EXPECTED,
        "M0 chart ops hashes on {}",
        std::env::consts::OS
    );
}

/// Linux: recorded on 50b5ca3 (M3), before any M4 change.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const EXPECTED: [u64; 4] = [
    0x56870a427f4bbe75,
    0xafdb99ce88ea6244,
    0x9e3367a2f3ebc359,
    0x64ac7ec0adbc2376,
];

/// Windows (x86_64): recorded by CI on 3a1cfa9.
#[cfg(target_os = "windows")]
const EXPECTED: [u64; 4] = [
    13465681791626709456,
    4236935261645903803,
    13453405096557196074,
    17186385103210220727,
];

/// macOS (arm64): recorded by CI on 3a1cfa9.
#[cfg(target_os = "macos")]
const EXPECTED: [u64; 4] = [
    16456492247520781607,
    3990742907200175310,
    2926144744929184141,
    4426057379357406332,
];
