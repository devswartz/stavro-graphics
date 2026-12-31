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
//! composition in [text_input], and routing to child views in [nest].
//!
//! # Which path to import
//!
//! Import everything named above from this crate. The view side is still
//! defined in `stavro_graphics` and re-exported here, so both paths name the
//! same items and code on either works together. The definitions are planned
//! to move here, and the `stavro_graphics` paths will then end. Drawing
//! (`Painter`, geometry, text, paths, images, `Damage`, `nest::Placement`)
//! is imported from `stavro_graphics`.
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
pub mod nest;
pub mod pointers;
pub mod session;
mod view;

pub use area::{DrawingArea, Hooks};
pub use pointers::PointerRouter;
pub use session::{Session, Stats};
pub use view::{dispatch, render_offscreen, Event, Reply, View};

pub use stavro_graphics::pointer;
pub use stavro_graphics::Modifiers;
pub use stavro_graphics::{
    PointerId, PointerKind, PointerPhase, PointerSample, TextEdit, TextTarget, Tilt,
    VelocityTracker,
};

/// Text input from an input method. The conversions between UTF-8 and UTF-16
/// offsets are text geometry and stay in `stavro_graphics::text_input`.
pub mod text_input {
    pub use stavro_graphics::text_input::{TextEdit, TextTarget};
}
