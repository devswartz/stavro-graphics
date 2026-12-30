//! Host support for Stavro Graphics: what every native host needs around a
//! `View`, with no window system in it.
//!
//! - [DrawingArea]: a view as one embeddable control. A GTK widget, a Win32
//!   child window, an `NSView` or a web `<canvas>` owns one per control.
//! - [Session]: a view plus its scheduling state (repaint, next frame) and
//!   frame counters, for a host that paints by itself.
//! - [PointerRouter]: the capture rule, and the tap, pan and pinch fallback.
//!
//! This crate only forwards to `stavro-application`, which holds the code;
//! every path here names the same item there. It keeps existing users
//! compiling. New code in this repository imports `stavro_application`.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

// packaging/check-api.sh compiles this file with stavro_application as a
// module, to compare the whole API with the baseline.
#[doc(inline)]
pub use stavro_application::{area, pointers, session};
#[doc(inline)]
pub use stavro_application::{DrawingArea, Hooks, PointerRouter, Session, Stats};
