//! The cards below the page, drawn ahead of time so WebGL has their shader
//! programs before an animation needs them.
//!
//! Skia compiles a program the first time a draw needs it, inside that
//! frame's flush, once per WebGL context. The cards are out of view at the
//! start, so the first ease to them used to compile ten to twenty programs
//! in one frame. The web host draws a slice of a card per idle tick instead (see
//! `Loop::warm_up` in `web.rs`), before the user gets there.
//!
//! The cards come from a scratch chart, never the user's: drawing a card
//! moves its render counters, and the user's view must not scroll.

use std::time::Duration;

use stavro_graphics::{Affine, Painter, Rect, View};
use stavro_graphics_chart::chart::{ChartConfig, ChartError, FixtureChart};
use stavro_graphics_skia::FontBook;

/// The chart's own keys that bring each card into view, top to bottom:
/// gallery, board, desk, book, text card, annotated page.
pub const CARDS: [&str; 6] = ["g", "j", "d", "k", "8", "9"];

/// How an ease moves a card through the view, as a share of the view's
/// height: coming in over the bottom edge and leaving over the top one.
const PASSING: [f64; 2] = [0.45, -0.45];

/// Slices of the whole warm-up. First the left and the right half of each
/// card at rest, because the board alone needs almost twenty programs. Then
/// each card on its way in and out: Skia uses other programs for clips and
/// blurs cut by the view's edge, and for edges off the pixel grid.
pub const SLICES: usize = (2 + PASSING.len()) * CARDS.len();

/// How far off the pixel grid a moving card is drawn, in view units; not a
/// whole pixel at any usual device pixel ratio.
const OFF_GRID: f64 = 0.3;

/// Longer than any ease, so one frame step lands on the card.
const SETTLE: Duration = Duration::from_secs(10);

/// A scratch chart that shows one card at a time.
pub struct Cards {
    chart: FixtureChart,
    size: (f64, f64),
    now: Duration,
}

impl Cards {
    /// A chart `width` page units wide, seen through a view of `size`.
    pub fn new(width: f64, size: (f64, f64), book: &FontBook) -> Result<Self, ChartError> {
        let mut chart = FixtureChart::new(&ChartConfig::bundled(width, 16.), book)?;
        chart.set_view(Rect(0., 0., size.0, size.1));
        Ok(Self {
            chart,
            size,
            now: Duration::ZERO,
        })
    }

    /// The view size the cards are culled to.
    pub fn size(&self) -> (f64, f64) {
        self.size
    }

    /// Scroll the view to card `i` of [CARDS], at rest.
    fn show(&mut self, i: usize) {
        self.chart.on_key(CARDS[i], self.now);
        self.now += SETTLE;
        self.chart.on_frame(self.now);
    }

    /// Draw slice `n` of [SLICES]. The clip lets Skia drop the other
    /// half's draws, and with them their programs.
    pub fn render(&mut self, n: usize, p: &mut dyn Painter) {
        p.save();
        if let Some(n) = n.checked_sub(2 * CARDS.len()) {
            self.show(n / PASSING.len());
            let dy = (PASSING[n % PASSING.len()] * self.size.1).round() + OFF_GRID;
            p.concat(Affine::translate(0., dy));
        } else {
            self.show(n / 2);
            let half = self.size.0 / 2.;
            p.clip(Rect((n % 2) as f64 * half, 0., half, self.size.1));
        }
        self.chart.render(p);
        p.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    #[test]
    fn every_card_comes_into_view_at_rest() {
        let book = bundled::book().unwrap();
        for size in [(1000., 700.), (440., 600.)] {
            let mut cards = Cards::new(size.0, size, &book).unwrap();
            // Twice: a second area reuses the same scratch chart.
            for i in (0..CARDS.len()).chain(0..CARDS.len()) {
                cards.show(i);
                let c = &cards.chart;
                let bounds = [
                    c.gallery_bounds(),
                    c.board_bounds(),
                    c.desk_bounds(),
                    c.book_bounds(),
                    c.text_bounds(),
                    c.page_bounds(),
                ][i];
                let seen = c.visible_page().unwrap();
                assert!(
                    seen.1 < bounds.1 + bounds.3 && bounds.1 < seen.1 + seen.3,
                    "card {} is not in view at {size:?}: {bounds:?} in {seen:?}",
                    CARDS[i]
                );
                assert!(!c.animating(), "card {} still moves", CARDS[i]);
            }
        }
    }
}
