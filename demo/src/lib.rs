//! One demo view for the window, the print sheet and the recording tests.
//! Only the demo knows what a chord, lyric, zoom shortcut or highlight means.
#![forbid(unsafe_code)]

use stavro_graphics as graphics;

use graphics::{FontId, Glyph, Point, Rect, Reply, Transform};
use std::time::Duration;

const WORD: Rect = Rect(192., 108., 72., 32.);
const ORIGIN: Point = Point(24., 24.);
const DURATION: Duration = Duration::from_millis(200);

/// Portrait US Letter in PDF points. The host creates a page of this size.
pub const PRINT_SHEET_POINTS: (u32, u32) = (612, 792);

pub struct ChartView {
    font: FontId,
    run: Vec<Glyph>,
    transform: Transform,
    selected: bool,
    opacity: f64,
    fade: Option<(Duration, f64)>,
}

impl ChartView {
    /// Resolve this fixed ASCII fixture once. The native host supplies actual
    /// font glyph IDs. Failure identifies the first unsupported character.
    pub fn new(font: FontId, mut lookup: impl FnMut(char) -> Option<u32>) -> Result<Self, char> {
        let lyric = "We lift our voices together"
            .chars()
            .enumerate()
            .map(|(i, c)| (c, Point(48. + 12. * i as f64, 128.)));
        let mut run = Vec::new();
        for (c, baseline) in [('G', Point(48., 88.)), ('C', Point(192., 88.))]
            .into_iter()
            .chain(lyric)
        {
            let id = lookup(c).filter(|id| *id != 0).ok_or(c)?;
            run.push(Glyph { id, baseline });
        }
        Ok(Self {
            font,
            run,
            transform: Transform {
                offset: ORIGIN,
                scale: 1.,
            },
            selected: false,
            opacity: 0.,
            fade: None,
        })
    }

    /// Draw both reference states through the normal View implementation.
    /// Consume a dedicated view so printing never changes a live view.
    /// The host supplies a painter in top-left page points and finalizes the PDF.
    pub fn render_print_sheet(mut self, painter: &mut dyn graphics::Painter) {
        self.fade = None;
        for (offset, scale, selected) in [
            (Point(96., 114.), 1., false),
            (Point(43.5, 428.), 1.25, true),
        ] {
            self.transform = Transform { offset, scale };
            self.selected = selected;
            self.opacity = if selected { 1. } else { 0. };
            graphics::View::render(&self, painter);
        }
    }

    fn sample(&mut self, now: Duration) {
        if let Some((start, from)) = self.fade {
            let t = (now.saturating_sub(start).as_secs_f64() / DURATION.as_secs_f64()).min(1.);
            let target = if self.selected { 1. } else { 0. };
            self.opacity = from + (target - from) * t;
            if t >= 1. {
                self.fade = None;
            }
        }
    }
}

impl graphics::View for ChartView {
    fn render(&self, painter: &mut dyn graphics::Painter) {
        painter.save();
        painter.transform(self.transform);
        painter.fill(Rect(0., 0., 420., 200.), [255, 253, 248, 255]);
        painter.save();
        painter.clip(Rect(48., 44., 324., 8.));
        painter.line(Point(24., 48.), Point(396., 48.), 1., [147, 124, 92, 255]);
        painter.restore();
        painter.glyphs(self.font, 19., &self.run, [32, 39, 47, 255]);
        if self.opacity > 0. {
            painter.fill(WORD, [228, 161, 47, (96. * self.opacity).round() as u8]);
        }
        painter.restore();
    }

    fn on_click(&mut self, at: Point, now: Duration) -> Reply {
        if !WORD.contains(self.transform.to_page(at)) {
            return Reply::default();
        }
        self.sample(now);
        self.selected = !self.selected;
        self.fade = Some((now, self.opacity));
        Reply {
            handled: true,
            redraw: true,
            next_frame: true,
        }
    }

    fn on_key(&mut self, key: &str, now: Duration) -> Reply {
        if !key.eq_ignore_ascii_case("z") {
            return Reply::default();
        }
        let scale = if self.transform.scale == 1. { 1.25 } else { 1. };
        self.on_zoom(self.transform.offset, scale / self.transform.scale, now)
    }

    fn on_zoom(&mut self, anchor: Point, factor: f64, _now: Duration) -> Reply {
        let old = self.transform;
        let scale = old.scale * factor;
        if !scale.is_finite() || scale <= 0. {
            return Reply::default();
        }
        let p = old.to_page(anchor);
        let offset = Point(anchor.0 - scale * p.0, anchor.1 - scale * p.1);
        if !offset.0.is_finite() || !offset.1.is_finite() {
            return Reply::default();
        }
        self.transform = Transform { offset, scale };
        Reply {
            handled: true,
            redraw: old != self.transform,
            next_frame: false,
        }
    }

    fn on_frame(&mut self, now: Duration) -> Reply {
        let redraw = self.fade.is_some();
        self.sample(now);
        Reply {
            handled: false,
            redraw,
            next_frame: self.fade.is_some(),
        }
    }
}
