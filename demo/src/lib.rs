//! The desktop demo: a window (feature `window`) around the demo chart. The
//! chart itself, its commands and its headless checks are in
//! `stavro-graphics-chart`, re-exported here; the drawing area, session and
//! pointer routing are the experimental companion, `stavro-application`.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub use stavro_graphics_chart::*;

#[cfg(feature = "window")]
pub mod create_steps;
#[cfg(feature = "window")]
pub mod device_check;
pub mod gpu_targets;
#[cfg(feature = "window")]
pub mod ime;
#[cfg(feature = "window")]
pub mod launch;
pub mod os_peak;
#[cfg(feature = "window")]
pub mod perf_window;
#[cfg(feature = "window")]
pub mod present;
#[cfg(feature = "window")]
pub mod window;
