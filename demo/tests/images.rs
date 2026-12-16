//! M5: the images check end to end on the CPU raster backend, plus the
//! board's cache policy through public APIs only.

use stavro_graphics::recording::Surface;
use stavro_graphics_demo::chart::{ChartConfig, FixtureChart};
use stavro_graphics_demo::images_check;
use stavro_graphics_skia::{fonts::bundled, OffscreenPool};

#[test]
fn images_check_passes() {
    let book = bundled::book().unwrap();
    let v = images_check::run(&book).unwrap();
    assert_eq!(v["pass"], true);
    let m = &v["moving"];
    assert_eq!(m["layouts_while_moving"], 0);
    assert_eq!(m["page_renders_while_moving"], 0);
    assert_eq!(m["annotation_renders_while_moving"], 0);
    assert_eq!(m["surfaces_created_while_moving"], 0);
    assert_eq!(v["edit"]["refreshed"]["page"], false);
    assert_eq!(v["edit"]["refreshed"]["annotation"], true);
    assert_eq!(v["edit"]["surfaces_created"], 0);
    assert_eq!(v["zoom"]["renders_during_step"], 0);
    assert_eq!(v["idle"]["frames_requested_idle_2s"], 0);
    for case in v["agree"]["cases"].as_array().unwrap() {
        assert!(case["page"]["max_diff"].as_u64().unwrap() <= 2, "{case}");
    }
}

#[test]
fn cached_board_replaces_page_painting_with_one_image() {
    let book = bundled::book().unwrap();
    let mut chart = FixtureChart::new(&ChartConfig::bundled(768., 16.), &book).unwrap();
    // The M6 desk and M7 book below the board keep caches of their own; this test
    // counts the board's alone.
    chart.desk_mut().unwrap().set_caching(false);
    chart.book_mut().unwrap().book.set_caching(false);
    let mut pool = OffscreenPool::new();
    chart.refresh_caches(&mut pool.raster(&book), 1.).unwrap();
    assert_eq!(pool.stats().renders, 2, "page and annotation");
    assert_eq!(pool.stats().live_surfaces, 2);

    let board = chart.board().unwrap();
    let page_renders = board.page().renders();
    let mut s = Surface::default();
    board.render(&mut s.painter());
    assert_eq!(
        board.page().renders(),
        page_renders,
        "cached: page not painted"
    );

    // A second refresh with nothing changed renders nothing.
    chart.refresh_caches(&mut pool.raster(&book), 1.).unwrap();
    assert_eq!(pool.stats().renders, 2);

    // Without the cache the page paints itself every pass, once for the
    // page and once for its thumbnail.
    chart.board_mut().unwrap().set_caching(false);
    let board = chart.board().unwrap();
    board.render(&mut Surface::default().painter());
    assert_eq!(board.page().renders(), page_renders + 2);
    assert_eq!(board.caches(), (None, None));
}

#[test]
fn a_board_out_of_view_keeps_no_fresh_caches() {
    use stavro_graphics::Rect;
    let book = bundled::book().unwrap();
    let mut chart = FixtureChart::new(&ChartConfig::bundled(768., 16.), &book).unwrap();
    // A window at the top of the page: the board, far below, is not shown.
    chart.set_view(Rect(0., 0., 816., 640.));
    assert!(!chart.board_shown());
    let mut pool = OffscreenPool::new();
    chart.refresh_caches(&mut pool.raster(&book), 1.).unwrap();
    assert_eq!(pool.stats().renders, 0);
}
