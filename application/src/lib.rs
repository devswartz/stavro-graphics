//! The application companion of Stavro Graphics: what an interactive program
//! needs around a drawing, with no window system in it. **Experimental: its
//! API may change in any version.**
//!
//! The host side:
//!
//! - [DrawingArea]: a view as one embeddable control. A GTK widget, a Win32
//!   child window, an `NSView` or a web `<canvas>` owns one per control.
//! - [Session]: a view plus its scheduling state (repaint, next frame) and
//!   frame counters, for a host that paints by itself.
//! - [PointerRouter]: the capture rule, and the tap, pan and pinch fallback.
//!
//! The view side: [View], [Event], [Reply], [Modifiers] and [dispatch], the
//! contacts in [mod@pointer], the accessibility tree in [access], input-method
//! composition in [text_input], and routing to child views in [nest]. Two
//! policies over the graphics geometry: arrow keys in a paragraph ([caret])
//! and wheel and inertia in a viewport ([scroll]).
//!
//! # Which path to import
//!
//! Everything named above is defined here. Drawing (`Painter`, geometry,
//! text, paths, images, `Damage`, `nest::Placement`, `Viewport`) is imported
//! from `stavro_graphics`.
//!
//! The crate knows nothing about what a view draws. The demo's chart, its
//! commands and its keys are in the `stavro-graphics-chart` crate, which
//! depends on this one and never the other way round.
//!
//! `cargo run -p stavro-application --example embed` is a complete host
//! for a small view.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod access;
pub mod area;
pub mod caret;
pub mod nest;
pub mod pointer;
pub mod pointers;
pub mod scroll;
pub mod session;
pub mod text_input;
mod view;

pub use area::{DrawingArea, Hooks};
pub use pointer::{PointerId, PointerKind, PointerPhase, PointerSample, Tilt, VelocityTracker};
pub use pointers::PointerRouter;
pub use session::{Session, Stats};
pub use text_input::{TextEdit, TextTarget};
pub use view::{dispatch, render_offscreen, Event, Modifiers, Reply, View};
