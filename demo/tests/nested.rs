//! M6: the nested-views check end to end on the CPU raster backend, plus
//! the desk's parent move through public APIs only.

use stavro_graphics::Point;
use stavro_graphics_demo::chart::{ChartConfig, FixtureChart};
use stavro_graphics_demo::desk::{Kid, SLIDE, SLIDE_TIME};
use stavro_graphics_demo::nested_check;
use stavro_graphics_skia::fonts::bundled;
use std::time::Duration;

#[test]
fn nested_check_passes() {
    let book = bundled::book().unwrap();
    let v = nested_check::run(&book).unwrap();
    assert_eq!(v["pass"], true);
    assert_eq!(v["parent_move"]["ops_changed"], 1);
    for row in v["routing"]["rows"].as_array().unwrap() {
        assert_eq!(row["pass"], true, "{row}");
    }
    assert_eq!(v["capture"]["captures_after_cancel"], 0);
    assert_eq!(v["capture"]["open_after_cancel"], false);
    for case in v["cache"]["cases"].as_array().unwrap() {
        assert_eq!(case["surfaces_created"], 0, "{case}");
    }
    assert_eq!(v["idle"]["frames_requested_idle_2s"], 0);
}

#[test]
fn sliding_the_page_carries_every_child() {
    let book = bundled::book().unwrap();
    let mut chart = FixtureChart::new(&ChartConfig::bundled(768., 16.), &book).unwrap();
    let desk = chart.desk_mut().unwrap();
    let before: Vec<_> = Kid::ALL
        .iter()
        .map(|&k| desk.placement_in_card(k).to_parent(Point(0., 0.)))
        .collect();
    let mut now = Duration::ZERO;
    desk.toggle_slide(now);
    while desk.animating() {
        now += Duration::from_millis(16);
        desk.frame(now);
        assert!(now <= SLIDE_TIME * 2, "slide settles");
    }
    assert_eq!(desk.slide(), SLIDE);
    for (k, b) in Kid::ALL.iter().zip(before) {
        let a = desk.placement_in_card(*k).to_parent(Point(0., 0.));
        assert_eq!((a.0 - b.0, a.1 - b.1), (SLIDE, 0.), "{}", k.name());
    }
}
