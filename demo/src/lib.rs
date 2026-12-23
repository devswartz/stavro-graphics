//! The desktop demo: a window (feature `window`) around the demo chart. The
//! chart itself, its commands and its headless checks are in
//! `stavro-graphics-chart`, re-exported here; the drawing area, session and
//! pointer routing are the library's `stavro-graphics-host`.
#![forbid(unsafe_code)]

pub use stavro_graphics_chart::*;

#[cfg(feature = "window")]
pub mod perf_window;
#[cfg(feature = "window")]
pub mod window;

/// The name ffi, web and gtk still use until they move to the chart crate.
pub mod area {
    pub use stavro_graphics_chart::area::{ChartArea as DrawingArea, *};
}
