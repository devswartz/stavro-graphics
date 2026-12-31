//! A library that measures. It keeps no fonts of its own: the program lends it
//! the font book.
#![forbid(unsafe_code)]

use stavro_graphics_sdk::fonts::bundled;
use stavro_graphics_sdk::{FontBook, FontId, TextLayout, TextMeasure, TextStyle};

/// `text` on one line.
pub fn label(fonts: &FontBook, text: &str) -> TextLayout {
    let faces: [FontId; 1] = [bundled::TEXT];
    let style = TextStyle {
        fonts: &faces,
        size: 16.,
    };
    fonts
        .layout(text, style, f64::INFINITY)
        .expect("the bundled face has the label")
}
