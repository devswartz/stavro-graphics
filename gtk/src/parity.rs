//! Embedding parity: the drawing area's ops for the M0 chart against the
//! M0 reference path (`demo/tests/m0_ops.rs` `case()`): the fixture chart
//! laid out at the page width, `z` for 125 %, a click on "lamp", a frame
//! 200 ms later, and the last top-level save/restore block of one render.
//! The area runs the same steps through its own calls (`command` for the
//! zoom, `input` for the click, `frame`) and records its pass with
//! `render_with` into the recording Surface. Ops must be identical.

use stavro_application::{dispatch, Event, View};
use stavro_graphics::recording::{top_level_blocks, Offscreen, Op, Surface};
use stavro_graphics::Point;
use stavro_graphics_chart::area::{AreaLayout, ChartArea, PAGE_ORIGIN};
use stavro_graphics_chart::chart::{
    ChartConfig, FixtureChart, IPAD_PORTRAIT, MAC_WINDOW, PRINT, PRINT_LYRIC_SIZE,
};
use stavro_graphics_chart::commands::Command;
use stavro_graphics_skia::FontBook;
use std::time::Duration;

pub const WORD: &str = "lamp";
/// (name, page width, lyric size) as in the M0 reference.
pub const WIDTHS: [(&str, f64, f64); 3] = [
    (PRINT.0, PRINT.1, PRINT_LYRIC_SIZE),
    (IPAD_PORTRAIT.0, IPAD_PORTRAIT.1, 16.),
    (MAC_WINDOW.0, MAC_WINDOW.1, 16.),
];
pub const ZOOMS: [bool; 2] = [false, true];
pub const SCALES: [f64; 3] = [1., 1.25, 2.];

pub fn block(ops: &[Op]) -> Vec<Op> {
    match top_level_blocks(ops).pop() {
        Some(r) => ops[r].to_vec(),
        None => ops.to_vec(),
    }
}

fn word_at(chart: &FixtureChart) -> Option<Point> {
    let r = chart.words().iter().find(|w| w.text == WORD)?.rects[0];
    Some(
        chart
            .transform()
            .to_view(Point(r.0 + r.2 / 2., r.1 + r.3 / 2.)),
    )
}

/// The M0 reference ops (the chart block).
pub fn reference(book: &FontBook, width: f64, lyric: f64, zoom: bool) -> Result<Vec<Op>, String> {
    let mut chart = FixtureChart::new(&ChartConfig::bundled(width, lyric), book)
        .map_err(|e| format!("{e:?}"))?;
    let t0 = Duration::from_secs(1);
    if zoom {
        dispatch(&mut chart, Event::Key("z"), t0);
    }
    let at = word_at(&chart).ok_or("no word")?;
    if !dispatch(&mut chart, Event::Click(at), t0).handled {
        return Err("reference click not handled".into());
    }
    dispatch(&mut chart, Event::Frame, t0 + Duration::from_millis(200));
    let mut s = Surface::default();
    chart.render(&mut s.painter());
    Ok(block(&s.ops))
}

/// The area's logical width for a page width.
/// The area layout that reaches an M0 case: the print case fixes its page
/// and lyric size; the window cases follow the area's width at LYRIC_SIZE.
pub fn layout(page: f64, lyric: f64) -> AreaLayout {
    if lyric == stavro_graphics_chart::area::LYRIC_SIZE {
        AreaLayout::default()
    } else {
        AreaLayout::fixed(page, lyric)
    }
}

pub fn area_width(page: f64) -> f64 {
    page + 2. * PAGE_ORIGIN
}

/// Run the M0 steps on a live area from `t0` and record its chart block.
pub fn drive(area: &mut ChartArea, zoom: bool, t0: Duration) -> Result<Vec<Op>, String> {
    if zoom {
        area.command(Command::Zoom125, t0);
    }
    let at = word_at(area.chart()).ok_or("no word")?;
    if !area.input(Event::Click(at), t0).handled {
        return Err("area click not handled".into());
    }
    area.frame(t0 + Duration::from_millis(200));
    record(area)
}

pub fn record(area: &mut ChartArea) -> Result<Vec<Op>, String> {
    let mut s = Surface::default();
    let mut off = Offscreen::default();
    {
        let mut p = s.painter();
        area.render_with(&mut p, &mut off)?;
    }
    Ok(block(&s.ops))
}

/// First differing op, for the report.
pub fn first_difference(a: &[Op], b: &[Op]) -> Option<String> {
    if a == b {
        return None;
    }
    let i = a
        .iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()));
    Some(format!(
        "op {i} of {}/{}: area {:?} vs reference {:?}",
        a.len(),
        b.len(),
        a.get(i),
        b.get(i)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    #[test]
    fn headless_area_matches_m0() {
        let book = bundled::book().unwrap();
        let mut bad = Vec::new();
        for (name, page, lyric) in WIDTHS {
            for zoom in ZOOMS {
                for scale in SCALES {
                    let want = reference(&book, page, lyric, zoom).unwrap();
                    let mut a = ChartArea::with_layout(
                        (area_width(page), 600.),
                        scale,
                        book.clone(),
                        layout(page, lyric),
                    )
                    .unwrap();
                    let got = drive(&mut a, zoom, Duration::from_secs(1)).unwrap();
                    if let Some(d) = first_difference(&got, &want) {
                        bad.push(format!("{name} zoom={zoom} scale={scale}: {d}"));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
