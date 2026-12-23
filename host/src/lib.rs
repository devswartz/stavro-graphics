//! Host support for Stavro Graphics: what every native host needs around a
//! [View](stavro_graphics::View), with no window system in it.
//!
//! - [DrawingArea]: a view as one embeddable control. A GTK widget, a Win32
//!   child window, an `NSView` or a web `<canvas>` owns one per control.
//! - [Session]: a view plus its scheduling state (repaint, next frame) and
//!   frame counters, for a host that paints by itself.
//! - [PointerRouter]: the capture rule, and the tap, pan and pinch fallback.
//!
//! The crate knows nothing about what a view draws. The demo's chart, its
//! commands and its keys are in the `stavro-graphics-chart` crate, which
//! depends on this one and never the other way round.
//!
//! `cargo run -p stavro-graphics-host --example embed` is a complete host
//! for a small view.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod area;
pub mod pointers;
pub mod session;

pub use area::{DrawingArea, Hooks};
pub use pointers::PointerRouter;
pub use session::{Session, Stats};
