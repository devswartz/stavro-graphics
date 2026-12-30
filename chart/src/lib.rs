//! The demo application's chart, without a window: one view for every host,
//! the print sheet and the recording tests, with its commands, keys, replay
//! fixtures and headless checks. Only the demo application (this crate and
//! `demo/`) knows what a chord, lyric, zoom shortcut or highlight means.
//!
//! [area::ChartArea] is the chart in the experimental companion's
//! [DrawingArea](stavro_application::DrawingArea), ready for a native host.
#![forbid(unsafe_code)]

use stavro_graphics as graphics;

use graphics::{FontId, PlacedRun, Point, Rect, TextError, TextMeasure, TextStyle, Transform};
use stavro_application::Reply;
use std::time::Duration;

pub mod area;
pub mod board;
pub mod book;
pub mod chart;
pub mod chart_access;
pub mod commands;
pub mod curl;
pub mod curl_check;
pub mod desk;
pub mod doc;
pub mod export;
pub mod gallery;
pub mod host;
pub mod images_check;
pub mod ink;
pub mod integration_check;
pub mod interact;
pub mod motion;
pub mod motion_check;
pub mod nested_check;
pub mod page;
pub mod paths_check;
pub mod perf_check;
pub mod print_check;
pub mod regression_check;
pub mod replay;
pub mod text;
pub mod text_check;
pub mod toolbar;
pub mod viewport_check;

pub use stavro_application::pointers;

use interact::Interaction;

const LYRIC: &str = "We lift our voices together";
/// Byte range of the selectable word "voices".
const WORD_BYTES: std::ops::Range<usize> = 12..18;
/// Chords and the byte of the lyric each one sits over: G over "W", C over "v".
const CHORDS: [(&str, usize); 2] = [("G", 0), ("C", 12)];
const TEXT_LEFT: f64 = 48.;
const LYRIC_BASELINE: f64 = 128.;
const CHORD_BASELINE: f64 = 88.;
/// Vertical extent of the word highlight and hit region.
const WORD_TOP: f64 = 108.;
const WORD_HEIGHT: f64 = 32.;
pub const TEXT_SIZE: f64 = 19.;

/// Portrait US Letter in PDF points. The host creates a page of this size.
pub const PRINT_SHEET_POINTS: (u32, u32) = (612, 792);

pub struct ChartView {
    runs: Vec<PlacedRun>,
    word: Rect,
    state: Interaction,
}

impl ChartView {
    /// Shape the lyric and chords once with the backend's measure. Chords
    /// anchor to the start of their syllable's cluster, so proportional fonts
    /// and kerning move them with the text. `fonts` is the bundled fallback
    /// list. Failure names the first character no bundled face covers.
    pub fn new(fonts: &[FontId], measure: &dyn TextMeasure) -> Result<Self, TextError> {
        let style = TextStyle {
            fonts,
            size: TEXT_SIZE,
        };
        let lyric = measure.layout(LYRIC, style, f64::INFINITY)?;
        let line = lyric.lines.first().ok_or(TextError::InvalidStyle)?;
        let mut runs = Vec::new();
        for (chord, byte) in CHORDS {
            let x = TEXT_LEFT + line.x_at(byte);
            let shaped = measure.layout(chord, style, f64::INFINITY)?;
            for l in &shaped.lines {
                l.place_into(Point(x, CHORD_BASELINE), &mut runs);
            }
        }
        line.place_into(Point(TEXT_LEFT, LYRIC_BASELINE), &mut runs);
        let (start, end) = (line.x_at(WORD_BYTES.start), line.x_at(WORD_BYTES.end));
        Ok(Self {
            runs,
            word: Rect(TEXT_LEFT + start, WORD_TOP, end - start, WORD_HEIGHT),
            state: Interaction::new(),
        })
    }

    /// The highlight and hit region of "voices" in page units.
    pub fn word_bounds(&self) -> Rect {
        self.word
    }

    /// The current page-to-view transform.
    pub fn transform(&self) -> Transform {
        self.state.transform()
    }

    /// Draw both reference states through the normal View implementation.
    /// Consume a dedicated view so printing never changes a live view.
    /// The host supplies a painter in top-left page points and finalizes the PDF.
    pub fn render_print_sheet(mut self, painter: &mut dyn graphics::Painter) {
        for (offset, scale, selected) in [
            (Point(96., 114.), 1., false),
            (Point(43.5, 428.), 1.25, true),
        ] {
            self.state.place(Transform { offset, scale });
            self.state.selected = selected;
            self.state.opacity = if selected { 1. } else { 0. };
            stavro_application::View::render(&self, painter);
        }
    }
}

impl stavro_application::View for ChartView {
    fn render(&self, painter: &mut dyn graphics::Painter) {
        painter.save();
        painter.transform(self.state.transform());
        painter.fill(Rect(0., 0., 420., 200.), [255, 253, 248, 255]);
        painter.save();
        painter.clip(Rect(48., 44., 324., 8.));
        painter.line(Point(24., 48.), Point(396., 48.), 1., [147, 124, 92, 255]);
        painter.restore();
        for run in &self.runs {
            run.draw(painter, [32, 39, 47, 255]);
        }
        if self.state.opacity > 0. {
            painter.fill(
                self.word,
                [228, 161, 47, (96. * self.state.opacity).round() as u8],
            );
        }
        painter.restore();
    }

    fn on_click(&mut self, at: Point, now: Duration) -> Reply {
        self.state.sync(now);
        if !self.word.contains(self.state.transform().to_page(at)) {
            return Reply::default();
        }
        self.state.toggle(now)
    }

    fn on_key(&mut self, key: &str, now: Duration) -> Reply {
        self.state.key(key, now)
    }

    fn on_zoom(&mut self, anchor: Point, factor: f64, now: Duration) -> Reply {
        self.state.zoom(anchor, factor, now)
    }

    fn on_scroll(&mut self, delta: Point, now: Duration) -> Reply {
        self.state.scroll(delta, now)
    }

    fn on_pan(&mut self, delta: Point, now: Duration) -> Reply {
        self.state.pan(delta, now)
    }

    fn on_pan_end(&mut self, velocity: Point, now: Duration) -> Reply {
        self.state.pan_end(velocity, now)
    }

    fn on_frame(&mut self, now: Duration) -> Reply {
        self.state.frame(now)
    }
}
