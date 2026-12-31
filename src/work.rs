//! Counters for what a frame cost, kept apart by kind of work.
//!
//! A surface does not count until it is given a [WorkMeter], and then adds to
//! the [Work] behind it. Give the offscreen pool that draws the document one
//! meter and the frame above it another, and each reports its own work: a
//! blinking caret over a retained document leaves the document's meter at
//! zero.
//!
//! Two kinds are not here. What a cache did is in
//! [CacheStats](crate::cache::CacheStats), and presentation belongs to the
//! host, which adds what it presented with [WorkMeter::record]:
//!
//! ```
//! use stavro_graphics::WorkMeter;
//!
//! let meter = WorkMeter::new();
//! meter.record(|w| w.presented_pixels += 88);
//! assert_eq!(meter.take().presented_pixels, 88);
//! assert_eq!(meter.work().presented_pixels, 0);
//! ```
//!
//! # How damage grows
//!
//! The four pixel counts of a frame differ on purpose:
//!
//! 1. The caller expands. [Damage](crate::Damage) must hold everything the
//!    change can touch, where it was and where it is: half the width of a
//!    stroke (more at a sharp miter), and for a shadow its offset plus three
//!    times its blur. That is the `margin` of
//!    [Damage::rect](crate::Damage::rect), in the units of the drawing before
//!    [Damage::mapped](crate::Damage::mapped), so it scales with the content.
//!    A margin that is too small leaves old pixels behind.
//! 2. `damage_pixels` is that damage, rounded outward to whole pixels.
//! 3. `repainted_pixels` adds one pixel on every side for antialiasing, so a
//!    1 x 20 caret on whole pixels repaints 3 x 22. The caller does not add
//!    this. More than two areas are joined to two, and the space between the
//!    joined ones is then repainted too.
//! 4. `composited_pixels` is separate. An image that lies on the device's
//!    pixels one on one is composited only where the frame is repainted.
//!    Any other image or layer that touches the damage is drawn whole,
//!    however small the damage is, for a clip could change its pixels.
//!
//! A GPU frame that is repainted in part is then put together from a copy of
//! the frame before. Those copies are in `copied_pixels`, and nowhere else.
//!
//! A surface without damage (a plain raster, or a GPU surface's plain
//! painter) reports all of its pixels in 2 and 3, for each pass.

use std::cell::Cell;
use std::rc::Rc;

/// Work done since the meter was made or last taken. Areas are counted one
/// by one, so pixels where two overlap count twice.
#[non_exhaustive]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Work {
    /// Passes: how often the content was drawn again from its commands.
    pub replays: u64,
    /// Drawing operations left out because they cannot touch the damage.
    pub skipped: u64,
    /// Rectangles, lines and paths rasterized.
    pub shapes: u64,
    /// Glyph runs rasterized. At zero, no glyph was rasterized either.
    pub glyph_runs: u64,
    /// Glyphs in those runs, whether or not their shapes were cached.
    pub glyphs: u64,
    /// Images and textured meshes composited.
    pub images: u64,
    /// Layers composited.
    pub layers: u64,
    /// Device pixels in the bounds of those images, meshes and layers, inside
    /// the clip. A shadow beyond its layer's bounds is not included.
    pub composited_pixels: u64,
    /// Device pixels the caller said had changed. A first frame is repainted
    /// whole whatever the caller said.
    pub damage_pixels: u64,
    /// Device pixels the surface brought up to date.
    pub repainted_pixels: u64,
    /// Device pixels copied within the GPU, unchanged, to keep a frame or to
    /// put one back. Always zero on the CPU.
    pub copied_pixels: u64,
    /// Device pixels presented. Only the host knows, so only the host adds.
    pub presented_pixels: u64,
}

/// A handle to one set of [Work] counters; clones share them.
#[derive(Debug, Default, Clone)]
pub struct WorkMeter(Rc<Cell<Work>>);

impl WorkMeter {
    /// A meter at zero.
    pub fn new() -> WorkMeter {
        WorkMeter::default()
    }

    /// The counts so far.
    pub fn work(&self) -> Work {
        self.0.get()
    }

    /// The counts so far, and start again at zero: once per frame, say.
    pub fn take(&self) -> Work {
        self.0.take()
    }

    /// Add to the counts: a backend for what it draws, a host for what it
    /// presents.
    pub fn record(&self, add: impl FnOnce(&mut Work)) {
        let mut work = self.0.get();
        add(&mut work);
        self.0.set(work);
    }
}
