//! The web host's portable half. The page reports sizes and input as short
//! text lines (CSS pixels, which are the view's logical units, and the
//! `performance.now()` time of each event); this module turns them into
//! `View` events and decides when the chart re-wraps. `devicePixelRatio`
//! only scales the raster surface, so the logical layout never depends on it.

use stavro_graphics::{dispatch, Event, Point, Reply};
use stavro_graphics_demo::chart::{ChartConfig, FixtureChart};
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
    ChartConfig {
        text_fonts: &bundled::TEXT_FALLBACK,
        music_font: bundled::MUSIC,
        smufl_metadata: bundled::BRAVURA_METADATA,
        width,
        lyric_size,
    }
}

/// One input line from the page.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// `resize <css width> <css height> <devicePixelRatio>`
    Resize { width: f64, height: f64, dpr: f64 },
    /// `click <x> <y> <ms>`
    Click(Point, f64),
    /// `key <key> <ms>`
    Key(String, f64),
    /// `zoom <anchor x> <anchor y> <factor> <ms>`: one ctrl-wheel or pinch
    /// sample with its own anchor and fractional factor.
    Zoom(Point, f64, f64),
    /// `pan <dx> <dy> <ms>`
    Pan(Point, f64),
}

impl Input {
    pub fn parse(line: &str) -> Result<Self, String> {
        let mut it = line.split_whitespace();
        let kind = it.next().ok_or("empty input line")?;
        let rest: Vec<&str> = it.collect();
        let num = |i: usize| -> Result<f64, String> {
            let s = rest
                .get(i)
                .ok_or_else(|| format!("{line:?}: missing field"))?;
            let v: f64 = s
                .parse()
                .map_err(|_| format!("{line:?}: bad number {s:?}"))?;
            if v.is_finite() {
                Ok(v)
            } else {
                Err(format!("{line:?}: non-finite {s:?}"))
            }
        };
        let arity = |n: usize| {
            if rest.len() == n {
                Ok(())
            } else {
                Err(format!("{line:?}: expected {n} fields"))
            }
        };
        match kind {
            "resize" => arity(3).and_then(|()| {
                Ok(Input::Resize {
                    width: num(0)?,
                    height: num(1)?,
                    dpr: num(2)?,
                })
            }),
            "click" => arity(3).and_then(|()| Ok(Input::Click(Point(num(0)?, num(1)?), num(2)?))),
            "key" => arity(2).and_then(|()| Ok(Input::Key(rest[0].to_string(), num(1)?))),
            "zoom" => {
                arity(4).and_then(|()| Ok(Input::Zoom(Point(num(0)?, num(1)?), num(2)?, num(3)?)))
            }
            "pan" => arity(3).and_then(|()| Ok(Input::Pan(Point(num(0)?, num(1)?), num(2)?))),
            other => Err(format!("unknown input {other:?}")),
        }
    }
}

fn time(ms: f64) -> Duration {
    Duration::from_secs_f64(ms.max(0.) / 1000.)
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
        let chart = FixtureChart::new(&config(page_width(width), LYRIC_SIZE), &book)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            book,
            chart,
            css: (width, height),
            dpr: dpr.min(MAX_DPR),
            layouts: 1,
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
        Ok(changed)
    }

    /// Apply one input line in order.
    pub fn input(&mut self, line: &str) -> Result<Reply, String> {
        let (event, ms) = match Input::parse(line)? {
            Input::Resize { width, height, dpr } => {
                let redraw = self.resize(width, height, dpr)?;
                return Ok(Reply {
                    handled: true,
                    redraw,
                    next_frame: false,
                });
            }
            Input::Click(at, ms) => (Event::Click(at), ms),
            Input::Zoom(anchor, factor, ms) => (Event::Zoom { anchor, factor }, ms),
            Input::Pan(delta, ms) => (Event::Pan { delta }, ms),
            Input::Key(key, ms) => {
                return Ok(dispatch(&mut self.chart, Event::Key(&key), time(ms)));
            }
        };
        Ok(dispatch(&mut self.chart, event, time(ms)))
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
