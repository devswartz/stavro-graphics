//! The web host's portable half. The page reports sizes and input as short
//! text lines (CSS pixels, which are the view's logical units, and the
//! `performance.now()` time of each event); this module turns them into
//! `View` events and decides when the chart re-wraps. `devicePixelRatio`
//! only scales the raster surface, so the logical layout never depends on it.

use stavro_graphics::{dispatch, Event, Rect, Reply};
use stavro_graphics_demo::chart::{ChartConfig, FixtureChart};
use stavro_graphics_demo::pointers::PointerRouter;
use stavro_graphics_demo::replay;
use stavro_graphics_skia::{fonts::bundled, FontBook};
use std::time::Duration;

/// Lyric size of the interactive hosts (the native apps use the same).
pub const LYRIC_SIZE: f64 = 16.;
/// The page follows the canvas width minus this margin (as the native apps).
pub const FOLLOW_MARGIN: f64 = 48.;
/// The narrowest page the host lays out.
pub const MIN_PAGE_WIDTH: f64 = 240.;
/// The largest device pixel ratio honoured (bounds the raster surface).
pub const MAX_DPR: f64 = 4.;

/// Page width for a canvas `css_width` CSS pixels wide.
pub fn page_width(css_width: f64) -> f64 {
    (css_width - FOLLOW_MARGIN).max(MIN_PAGE_WIDTH)
}

pub fn config(width: f64, lyric_size: f64) -> ChartConfig<'static> {
    ChartConfig::bundled(width, lyric_size)
}

/// One input line from the page: the shared replay format
/// ([stavro_graphics_demo::replay]), so a recorded page session replays on
/// every target. `resize` is handled here; the rest goes through
/// [replay::apply] with this host's [PointerRouter].
pub use stavro_graphics_demo::replay::Line as Input;

fn time(ms: f64) -> Duration {
    replay::time(ms)
}

/// The chart, its fonts and the canvas geometry.
pub struct Host {
    pub book: FontBook,
    pub chart: FixtureChart,
    /// Canvas size in CSS pixels.
    pub css: (f64, f64),
    pub dpr: f64,
    /// How many times the chart was laid out (1 after `new`).
    pub layouts: u32,
    /// Capture bookkeeping for pointer lines; bounds are the canvas.
    pub router: PointerRouter,
}

fn check(width: f64, height: f64, dpr: f64) -> Result<(), String> {
    let ok = |v: f64| v.is_finite() && v > 0.;
    if ok(width) && ok(height) && ok(dpr) {
        Ok(())
    } else {
        Err(format!("canvas {width} x {height} at ratio {dpr}"))
    }
}

impl Host {
    pub fn new(width: f64, height: f64, dpr: f64) -> Result<Self, String> {
        check(width, height, dpr)?;
        let book = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
        let mut chart = FixtureChart::new(&config(page_width(width), LYRIC_SIZE), &book)
            .map_err(|e| e.to_string())?;
        chart.set_view(Rect(0., 0., width, height));
        // M8: the text card re-lays out its edits with the same fonts.
        chart.set_text_measure(std::rc::Rc::new(book.clone()));
        Ok(Self {
            book,
            chart,
            css: (width, height),
            dpr: dpr.min(MAX_DPR),
            layouts: 1,
            router: PointerRouter::new(Rect(0., 0., width, height)),
        })
    }

    /// New canvas size or pixel ratio. Re-wraps when the page width changes
    /// (keeping zoom, pan and selection). Returns true when a repaint is due.
    pub fn resize(&mut self, width: f64, height: f64, dpr: f64) -> Result<bool, String> {
        check(width, height, dpr)?;
        let dpr = dpr.min(MAX_DPR);
        let changed = (width, height, dpr) != (self.css.0, self.css.1, self.dpr);
        let target = page_width(width);
        if (target - self.chart.page_size().0).abs() >= 0.5 {
            self.chart
                .rewrap(&config(target, LYRIC_SIZE), &self.book)
                .map_err(|e| e.to_string())?;
            self.layouts += 1;
        }
        self.css = (width, height);
        self.dpr = dpr;
        self.router.set_bounds(Rect(0., 0., width, height));
        self.chart.set_view(Rect(0., 0., width, height));
        Ok(changed)
    }

    /// Apply one input line in order.
    pub fn input(&mut self, line: &str) -> Result<Reply, String> {
        match Input::parse(line)? {
            Input::Resize { width, height, dpr } => {
                let redraw = self.resize(width, height, dpr)?;
                Ok(Reply {
                    handled: true,
                    redraw,
                    ..Reply::default()
                })
            }
            other => Ok(replay::apply(&mut self.chart, &mut self.router, &other)),
        }
    }

    /// The ink controls' state for the page's toolbar (JSON).
    pub fn ink_state(&self) -> String {
        let ink = self.chart.ink();
        serde_json::json!({
            "tool": ink.tool.name(),
            "color": ink.color,
            "width": ink.width,
            "smoothing": ink.smoothing,
            "can_undo": ink.can_undo(),
            "can_redo": ink.can_redo(),
            "pen_seen": ink.pen_seen(),
            // M8: while the text card has focus the page sends keys as
            // text keys (no ink shortcuts).
            "text_focused": self.chart.text_focused(),
            // M9: while the print preview is open it takes every key.
            "preview_open": self.chart.preview().is_some(),
            "paper": self.chart.page().map_or("letter", |p| p.paper().name()),
        })
        .to_string()
    }

    /// One display frame at `ms`.
    pub fn frame(&mut self, ms: f64) -> Reply {
        dispatch(&mut self.chart, Event::Frame, time(ms))
    }

    /// Raster size in device pixels.
    pub fn pixel_size(&self) -> (u32, u32) {
        let px = |v: f64| (v * self.dpr).ceil().clamp(1., 16384.) as u32;
        (px(self.css.0), px(self.css.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics::Point;

    #[test]
    fn parses_input_lines() {
        assert_eq!(
            Input::parse("zoom 10.5 20 1.0625 33.25").unwrap(),
            Input::Zoom(Point(10.5, 20.), 1.0625, 33.25)
        );
        assert_eq!(Input::parse("key z 5").unwrap(), Input::Key("z".into(), 5.));
        assert!(Input::parse("click 1 NaN 3").is_err());
        assert!(Input::parse("click 1 2").is_err());
        assert!(Input::parse("warp 1").is_err());
        assert!(Input::parse("pointer 1 pen down 1 2 NaN").is_err());
        assert!(Input::parse("").is_err());
    }

    #[test]
    fn page_follows_css_width_not_pixel_ratio() {
        let mut host = Host::new(816., 600., 1.).unwrap();
        assert_eq!(host.chart.page_size().0, 768.);
        let lines: Vec<_> = host.chart.lyric_lines().to_vec();
        for dpr in [1.25, 2., 3.] {
            host.resize(816., 600., dpr).unwrap();
            assert_eq!(host.layouts, 1, "a pixel-ratio change must not re-wrap");
            assert_eq!(host.chart.lyric_lines(), &lines[..]);
        }
        assert_eq!(host.pixel_size(), (2448, 1800));
        host.resize(488., 600., 3.).unwrap();
        assert_eq!((host.layouts, host.chart.page_size().0), (2, 440.));
        host.resize(100., 600., 1.).unwrap();
        assert_eq!(host.chart.page_size().0, MIN_PAGE_WIDTH);
    }

    #[test]
    fn click_fades_and_zoom_keeps_its_anchor() {
        let mut host = Host::new(816., 600., 1.25).unwrap();
        let word = host.chart.words()[0].rects[0];
        let t = host.chart.transform();
        let at = t.to_view(Point(word.0 + word.2 / 2., word.1 + word.3 / 2.));
        let r = host
            .input(&format!("click {} {} 1000", at.0, at.1))
            .unwrap();
        assert!(r.handled && r.next_frame);
        assert!(host.frame(1100.).next_frame);
        assert!(!host.frame(1200.).next_frame);
        assert!(host.chart.selected_word().is_some());

        let anchor = Point(300., 200.);
        let before = host.chart.transform().to_page(anchor);
        host.input("zoom 300 200 1.1 1300").unwrap();
        host.input("zoom 300 200 1.0227272727 1301").unwrap();
        // M3: both ease over 200 ms; the anchor holds on every frame.
        host.frame(1400.);
        let mid = host.chart.transform();
        assert!(mid.scale > 1. && mid.scale < 1.125);
        let p = mid.to_page(anchor);
        assert!((p.0 - before.0).abs() < 1e-9 && (p.1 - before.1).abs() < 1e-9);
        assert!(!host.frame(1501.).next_frame);
        let t = host.chart.transform();
        assert!((t.scale - 1.125).abs() < 1e-9);
        let after = t.to_page(anchor);
        assert!((after.0 - before.0).abs() < 1e-9 && (after.1 - before.1).abs() < 1e-9);

        // Re-wrapping on resize keeps zoom and selection.
        host.resize(1048., 600., 1.25).unwrap();
        assert_eq!(host.chart.page_size().0, 1000.);
        assert!((host.chart.transform().scale - 1.125).abs() < 1e-9);
        assert!(host.chart.selected_word().is_some());
    }
}

#[cfg(test)]
mod ink_tests {
    use super::*;

    #[test]
    fn pointer_lines_ink_with_capture_and_blur_cancels() {
        let mut host = Host::new(816., 640., 2.).unwrap();
        for l in [
            "control pen 0",
            "pointer 1 pen down 100 100 10 p=0.5",
            "pointer 1 pen move 900 120 12 p=0.6",
            "predict 1 12 950,130",
            "pointer 1 pen move 140 120 14 p=0.7",
            "pointer 1 pen up 140 120 16 p=0.7",
            "pointer 2 touch down 100 300 20",
            "pointer 2 touch move 160 300 22",
            "blur 24",
        ] {
            host.input(l).unwrap();
        }
        let ink = host.chart.ink();
        assert_eq!(ink.strokes().len(), 1);
        assert_eq!(
            ink.strokes()[0].points.len(),
            3,
            "captured outside the canvas"
        );
        assert!(ink.open_stroke().is_none(), "blur cancelled the touch");
        assert!(host.ink_state().contains("\"can_undo\":true"));
    }

    #[test]
    fn bundled_fixtures_match_through_the_web_host() {
        for (name, script, expected) in replay::FIXTURES {
            let mut host = Host::new(replay::VIEW.0, replay::VIEW.1, 1.).unwrap();
            assert_eq!(host.chart.page_size().0, replay::PAGE_WIDTH, "{name}");
            for l in replay::parse_script(script).unwrap() {
                host.input(&l.to_string()).unwrap();
            }
            let want: serde_json::Value = serde_json::from_str(expected).unwrap();
            replay::compare(&want, &replay::ink_summary(&host.chart), 1e-3)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}
