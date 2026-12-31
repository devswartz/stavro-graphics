//! A library that draws. It knows neither the surface nor where the label
//! came from.
#![forbid(unsafe_code)]

use stavro_graphics_sdk::{Painter, Point, Rect, Rgba, TextLayout};

/// The colour of the text.
pub const INK: Rgba = [32, 39, 47, 255];
/// The colour of the square.
pub const BLUE: Rgba = [60, 90, 160, 255];

/// A blue square with `label` beside it, in 120 x 50 units.
pub fn draw(painter: &mut dyn Painter, label: &TextLayout) {
    painter.fill(Rect(10., 10., 40., 30.), BLUE);
    for run in label.place(Point(60., 10.)) {
        painter.glyphs(run.font, run.size, &run.glyphs, INK);
    }
}
