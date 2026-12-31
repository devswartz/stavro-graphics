//! A large drawing kept as square images, under a budget of bytes.
//!
//! A page image is the simplest way to leave a still page alone while
//! something moves over it. It stops working when the page is larger than a
//! surface may be, or than the memory it is worth. [Tiles] cuts the drawing
//! into squares of device pixels, paints those that are in view, and keeps
//! as many as the budget holds. The least recently used go first.
//!
//! ```
//! use stavro_graphics::{recording, OffscreenError, Painter, Recording, Rect, Tiles, Transform};
//!
//! let page = Recording::new(|p| p.fill(Rect(10., 10., 800., 90_000.), [0, 0, 0, 255]));
//! let mut tiles = Tiles::new(820., 90_020., 32 << 20);
//! let mut offscreen = recording::Offscreen::default();
//! let mut surface = recording::Surface::default();
//! let view = Rect(0., 0., 820., 600.);
//! let mut at = Transform::IDENTITY;
//! for scroll in [0., 1000.] {
//!     at.offset.1 = -scroll;
//!     // Before the frame: paint what is missing. Then draw the frame.
//!     let at = tiles.prepare(&mut offscreen, 2., at, view, &mut |p| page.replay(p))?;
//!     let mut painter = surface.painter();
//!     tiles.draw(&mut painter, &mut |p| page.replay(p));
//!     painter.transform(at);
//!     painter.fill(Rect(20., 2000., 1., 14.), [200, 0, 0, 255]); // a caret on the page
//! }
//! # Ok::<(), OffscreenError>(())
//! ```
//!
//! # Exactness
//!
//! [Tiles::prepare] moves the page by less than half a device pixel, onto
//! the pixel grid, and returns where it put it; draw what lies on the page
//! with that transform. Tiles then fall on whole pixels and are copied, not
//! scaled: there are no seams, and over an opaque background text, upright
//! rectangles, shadows and images have the pixels of drawing directly at that
//! place. A curve or a slanted line that crosses from one tile into another
//! may be antialiased a little differently near its edge, as the CPU renderer
//! does for whatever leaves its surface; the same tile always comes out the
//! same. For this, the painter given to
//! [Tiles::draw] must have no transform of its own but the device scale (or
//! a shift by whole pixels). Painters work in 32-bit floats: far beyond 16
//! million pixels from the origin, neither tiles nor direct drawing are
//! exact.
//!
//! # When a tile is missing
//!
//! [Tiles::draw] is always right, if not always cheap. Where it has no
//! up-to-date tile it runs the drawing code there, clipped to the tile. This
//! happens when the budget is smaller than the view, or when no surface could
//! be had. [TileStats::direct] counts it and should stand still; if not,
//! raise the budget. A view needs up to one row and one column of tiles more
//! than it covers.
//!
//! # Lifetime
//!
//! - After a change of content: [Tiles::invalidate] the area that changed.
//!   Only its tiles are painted again.
//! - A new scale makes every tile out of date.
//! - Before a graphics context ends, or when the window is hidden for long:
//!   [Tiles::clear]. The next [Tiles::prepare] paints again what is in view.
//!   With the drawing in a [Recording](crate::Recording) nothing has to be
//!   shaped or laid out for that.
//!
//! The recovery after an eviction or a loss shows in
//! [TileStats::painted]; while nothing changes and the view stays, neither
//! counter moves.

use crate::cache::{ByteCache, CacheStats};
use crate::{Image, Offscreen, OffscreenError, Painter, Point, Rect, Transform};
use std::cell::Cell;
use std::ops::Range;

/// What a [Tiles] has done so far and holds now.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct TileStats {
    /// The tiles held, against the budget. Each counts its pixels at four
    /// bytes and a third more, for the smaller copies a GPU surface may keep.
    pub cache: CacheStats,
    /// Tiles painted.
    pub painted: u64,
    /// Times a tile was missing in [Tiles::draw] and the drawing code ran in
    /// its place.
    pub direct: u64,
}

/// A drawing cut into tiles. See the [module](self).
#[derive(Debug)]
pub struct Tiles {
    size: (f64, f64),
    side: u32,
    cache: ByteCache<Key, Tile>,
    placed: Option<Placed>,
    /// The scale of the tiles that are not stale. A placement that failed
    /// leaves none, but the tiles stay.
    scale: Option<f64>,
    painted: u64,
    direct: u64,
}

/// Column and row.
type Key = (u32, u32);

#[derive(Debug)]
struct Tile {
    image: Image,
    stale: Cell<bool>,
}

/// Where the latest [Tiles::prepare] put the page.
#[derive(Debug, Clone)]
struct Placed {
    /// The page's place in surface units, on the pixel grid.
    at: Transform,
    /// Its origin in device pixels, whole numbers.
    origin: (f64, f64),
    /// Device pixels per surface unit.
    device: f64,
    /// Device pixels per page unit.
    scale: f64,
    /// The tiles in view.
    columns: Range<u32>,
    rows: Range<u32>,
}

impl Placed {
    /// A rectangle of device pixels from the page's origin, in surface units.
    fn rect(&self, x: f64, y: f64, w: f64, h: f64) -> Rect {
        let d = self.device;
        Rect(
            (self.origin.0 + x) / d,
            (self.origin.1 + y) / d,
            w / d,
            h / d,
        )
    }
    fn keys(&self) -> impl Iterator<Item = Key> + '_ {
        let row = |r| self.columns.clone().map(move |c| (c, r));
        self.rows.clone().flat_map(row)
    }
}

impl Tiles {
    /// For a drawing of `width` x `height` page units, holding at most
    /// `budget` bytes of tiles. What it draws outside that size is cut off.
    pub fn new(width: f64, height: f64, budget: usize) -> Tiles {
        Tiles {
            size: (width, height),
            side: 512,
            cache: ByteCache::new(budget),
            placed: None,
            scale: None,
            painted: 0,
            direct: 0,
        }
    }

    /// The side of a tile in device pixels: 512 unless set here, and kept
    /// within 64 to 4096. Small tiles waste less at the edges of the view;
    /// large ones run the drawing code less often.
    pub fn with_side(mut self, pixels: u32) -> Tiles {
        self.side = pixels.clamp(64, 4096);
        self
    }

    /// Change the size of the drawing. Tiles stay: [Tiles::invalidate] what
    /// changed in them.
    pub fn resize(&mut self, width: f64, height: f64) {
        self.size = (width, height);
    }

    /// Bytes counted for one tile.
    pub fn tile_bytes(&self) -> usize {
        let pixels = self.side as usize * self.side as usize;
        (pixels * 16).div_ceil(3)
    }

    /// Paint the tiles in view that are missing or out of date, before the
    /// frame. The page is placed at `at` in the units of the surface, which
    /// has `device_scale` pixels per unit, and `visible` is the part of the
    /// surface to fill. Returns `at` moved onto the pixel grid.
    ///
    /// `draw` draws the whole page in page units; it runs once for each tile
    /// painted, clipped to it. If the budget cannot hold the view, the first
    /// rows are kept. On an error the remaining tiles are left out, and
    /// [Tiles::draw] draws there directly; after [OffscreenError::BadSize],
    /// for a size or place that is not finite and positive, it draws nothing.
    pub fn prepare(
        &mut self,
        offscreen: &mut dyn Offscreen,
        device_scale: f64,
        at: Transform,
        visible: Rect,
        draw: &mut dyn FnMut(&mut dyn Painter),
    ) -> Result<Transform, OffscreenError> {
        self.placed = None;
        let placed = self.place(device_scale, at, visible)?;
        if self.scale.replace(placed.scale) != Some(placed.scale) {
            self.mark(|_| true);
        }
        let bytes = self.tile_bytes();
        let capacity = self.cache.stats().budget / bytes;
        let wanted: Vec<Key> = placed.keys().take(capacity).collect();
        let (at, scale) = (placed.at, placed.scale);
        self.placed = Some(placed);
        // Those that are fine first, so that none of them is evicted below.
        let missing: Vec<Key> = wanted.into_iter().filter(|k| !self.touch(k)).collect();
        let side = f64::from(self.side);
        for key in missing {
            let old = self.cache.remove(&key);
            self.cache.get(&key); // Counts a miss, also for one out of date.
            let old = old.or_else(|| self.cache.make_room(bytes).pop());
            let origin = Point(-f64::from(key.0) * side, -f64::from(key.1) * side);
            let image = offscreen.paint(side, side, 1., old.map(|t| t.image), &mut |p| {
                p.save();
                p.transform(Transform {
                    offset: origin,
                    scale,
                });
                draw(p);
                p.restore();
            })?;
            self.painted += 1;
            let stale = Cell::new(false);
            // It fits: there is room for `capacity` tiles.
            let _ = self.cache.insert(key, Tile { image, stale }, bytes);
        }
        Ok(at)
    }

    /// Draw the page where the latest [Tiles::prepare] put it: its tiles, and
    /// `draw`, the same drawing code, where one is missing.
    pub fn draw(&mut self, painter: &mut dyn Painter, draw: &mut dyn FnMut(&mut dyn Painter)) {
        let Some(placed) = &self.placed else { return };
        let side = f64::from(self.side);
        let (w, h) = (self.size.0 * placed.scale, self.size.1 * placed.scale);
        painter.save();
        painter.clip(placed.rect(0., 0., w.ceil(), h.ceil()));
        for key in placed.keys() {
            let (x, y) = (f64::from(key.0) * side, f64::from(key.1) * side);
            let rect = placed.rect(x, y, side, side);
            match self.cache.peek(&key).filter(|t| !t.stale.get()) {
                Some(tile) => painter.draw_image(&tile.image, tile.image.bounds(), rect, 1.),
                None => {
                    self.direct += 1;
                    painter.save();
                    painter.clip(rect);
                    painter.transform(placed.at);
                    draw(painter);
                    painter.restore();
                }
            }
        }
        painter.restore();
    }

    /// The drawing changed inside `area`, in page units: paint the tiles it
    /// touches again when they are next in view. Include what sticks out of a
    /// shape, such as its stroke, shadow or the overhang of its letters.
    pub fn invalidate(&mut self, area: Rect) {
        let Some(placed) = &self.placed else {
            // No tile is newer than the latest placement that worked.
            return self.mark(|_| true);
        };
        // A pixel more on each side, for antialiasing.
        let span = |start: f64, length: f64| {
            let to_tile = |v: f64| v / f64::from(self.side);
            let (a, b) = (start * placed.scale, (start + length) * placed.scale);
            if a.is_nan() || b.is_nan() {
                return (f64::NEG_INFINITY, f64::INFINITY);
            }
            (to_tile(a.min(b) - 1.), to_tile(a.max(b) + 1.))
        };
        let (x, y) = (span(area.0, area.2), span(area.1, area.3));
        let apart = |i: u32, (a, b): (f64, f64)| f64::from(i) >= b || f64::from(i) + 1. <= a;
        self.mark(|(c, r)| !(apart(c, x) || apart(r, y)));
    }

    /// Drop every tile, for a graphics context that is about to end, a
    /// hidden window or a memory warning. The counters keep their totals.
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// Change the budget, evicting the least recently used tiles beyond it.
    pub fn set_budget(&mut self, bytes: usize) {
        self.cache.set_budget(bytes);
    }

    /// The counters and what is held now.
    pub fn stats(&self) -> TileStats {
        TileStats {
            cache: self.cache.stats(),
            painted: self.painted,
            direct: self.direct,
        }
    }

    fn place(&self, device: f64, at: Transform, view: Rect) -> Result<Placed, OffscreenError> {
        let scale = at.scale * device;
        let (w, h) = self.size;
        let origin = (
            (at.offset.0 * device).round(),
            (at.offset.1 * device).round(),
        );
        let finite = [origin.0, origin.1, view.0, view.1, w * scale, h * scale];
        let positive = [device, scale, w, h];
        if !finite
            .iter()
            .chain([&view.2, &view.3])
            .all(|v| v.is_finite())
            || !positive.iter().all(|v| v.is_finite() && *v > 0.)
        {
            return Err(OffscreenError::BadSize(w, h, scale));
        }
        // The tiles that `length` page units have in the view.
        let range = |start: f64, extent: f64, origin: f64, length: f64| {
            let tile = |v: f64| v / f64::from(self.side);
            let (a, b) = (start * device - origin, (start + extent) * device - origin);
            let end = tile(b.min((length * scale).ceil())).ceil().max(0.) as u32;
            (tile(a).floor().max(0.) as u32).min(end)..end
        };
        Ok(Placed {
            at: Transform {
                offset: Point(origin.0 / device, origin.1 / device),
                scale: at.scale,
            },
            columns: range(view.0, view.2, origin.0, w),
            rows: range(view.1, view.3, origin.1, h),
            origin,
            device,
            scale,
        })
    }

    /// Whether the tile is held and up to date; if so it was used just now.
    fn touch(&mut self, key: &Key) -> bool {
        let fresh = |t: &Tile| !t.stale.get();
        self.cache.peek(key).is_some_and(fresh) && self.cache.get(key).is_some()
    }

    fn mark(&self, stale: impl Fn(Key) -> bool) {
        for key in self.cache.keys_by_age() {
            if let Some(tile) = self.cache.peek(&key).filter(|_| stale(key)) {
                tile.stale.set(true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::{self, Op, Surface};

    const VIEW: Rect = Rect(0., 0., 200., 200.);
    const TILE: usize = (64 * 64 * 16usize).div_ceil(3);

    fn page(p: &mut dyn Painter) {
        p.fill(Rect(0., 0., 1000., 1000.), [1, 2, 3, 255]);
    }

    struct Bench {
        tiles: Tiles,
        offscreen: recording::Offscreen,
    }

    impl Bench {
        fn new(budget: usize) -> Bench {
            Bench {
                tiles: Tiles::new(1000., 1000., budget).with_side(1),
                offscreen: recording::Offscreen::default(),
            }
        }
        /// Prepare and draw at `(x, y)`; the images and the direct draws.
        fn frame(&mut self, scale: f64, x: f64, y: f64) -> (Vec<Rect>, usize) {
            let at = Transform {
                offset: Point(x, y),
                scale,
            };
            self.tiles
                .prepare(&mut self.offscreen, 1.25, at, VIEW, &mut page)
                .unwrap();
            self.draw()
        }
        fn draw(&mut self) -> (Vec<Rect>, usize) {
            let mut surface = Surface::default();
            self.tiles.draw(&mut surface.painter(), &mut page);
            let mut drawn = (Vec::new(), 0);
            for op in &surface.ops {
                match op {
                    Op::Image(_, _, dst, _) => drawn.0.push(*dst),
                    Op::Fill(..) => drawn.1 += 1,
                    _ => {}
                }
            }
            drawn
        }
        fn painted(&mut self) -> u64 {
            self.tiles.stats().painted
        }
    }

    #[test]
    fn tiles_cover_the_view_on_whole_pixels_and_stay() {
        let mut b = Bench::new(100 * TILE);
        // 250 pixels of view from pixel 10 (12.5 rounds up to 13) of tiles
        // of 64: columns 0 to 3.
        let (images, direct) = b.frame(1., 10.3, 10.3);
        assert_eq!((images.len(), direct, b.painted()), (16, 0, 16));
        for r in &images {
            for v in [r.0 * 1.25, r.1 * 1.25] {
                assert!((v - v.round()).abs() < 1e-9, "{r:?}");
            }
            assert_eq!((r.2 * 1.25, r.3 * 1.25), (64., 64.));
        }
        assert_eq!(b.frame(1., 10.3, 10.3).0.len(), 16);
        assert_eq!(b.painted(), 16, "nothing changed");
        // Down by one tile: one new row.
        b.frame(1., 10.3, 10.3 - 64. / 1.25);
        let s = b.tiles.stats();
        assert!((20..=24).contains(&s.painted), "{s:?}");
        assert_eq!(s.cache.misses, s.painted);
        assert_eq!(s.cache.bytes, s.painted as usize * TILE);
    }

    #[test]
    fn the_budget_holds_while_a_tile_is_painted() {
        let mut b = Bench::new(20 * TILE + 5);
        for i in 0..12 {
            assert_eq!(b.frame(1., 0., -60. * f64::from(i)).1, 0);
            let s = b.tiles.stats().cache;
            assert!(s.peak_bytes <= s.budget, "{s:?}");
        }
        // Every surface beyond the budget's twenty is an evicted one.
        assert_eq!(b.offscreen.surfaces_created, 20);
        assert!(b.offscreen.surfaces_reused > 20);
        assert!(b.tiles.stats().cache.evictions > 20);
    }

    #[test]
    fn a_small_budget_draws_the_rest_directly() {
        let mut b = Bench::new(5 * TILE);
        let (images, direct) = b.frame(1., 0., 0.);
        assert_eq!((images.len(), direct), (5, 11));
        assert_eq!(b.tiles.stats().direct, 11);
        assert_eq!(b.frame(1., 0., 0.).0, images, "the same ones are kept");
        assert_eq!(b.painted(), 5);
    }

    #[test]
    fn only_what_changed_is_painted_again() {
        let mut b = Bench::new(100 * TILE);
        b.frame(1., 0., 0.);
        // 64 pixels are 51.2 page units; the area ends in the first tile, a
        // little before the second.
        b.tiles.invalidate(Rect(10., 10., 41., 20.));
        assert_eq!(b.draw().1, 2, "a stale tile is not shown");
        b.frame(1., 0., 0.);
        assert_eq!(b.painted(), 18);
        assert_eq!(b.offscreen.surfaces_reused, 2);
        b.tiles.invalidate(Rect(10., 10., 20., 20.));
        b.frame(1., 0., 0.);
        assert_eq!(b.painted(), 19);
        b.tiles.invalidate(Rect(500., 500., 20., 20.));
        b.frame(1., 0., 0.);
        assert_eq!(b.painted(), 19);
        let (all, half) = (f64::INFINITY, f64::NEG_INFINITY);
        b.tiles.invalidate(Rect(half, half, all, all));
        b.frame(1., 0., 0.);
        assert_eq!(b.painted(), 35);
    }

    #[test]
    fn scale_loss_and_size() {
        let mut b = Bench::new(100 * TILE);
        b.frame(1., 0., 0.);
        b.frame(2., 0., 0.);
        assert_eq!(b.painted(), 32, "a new scale");
        b.tiles.clear();
        assert_eq!(b.tiles.stats().cache.bytes, 0);
        assert_eq!(b.draw(), (vec![], 16), "right without tiles");
        b.frame(2., 0., 0.);
        assert_eq!(b.painted(), 48);
        b.tiles.resize(30., 30.);
        // 30 units are 75 pixels.
        assert_eq!(b.frame(2., 0., 0.).0.len(), 4);
        assert_eq!(b.painted(), 48);
        assert_eq!(b.frame(2., -500., 0.), (vec![], 0), "out of view");
        assert_eq!(b.frame(2., 300., 0.), (vec![], 0));
    }

    #[test]
    fn bad_places_and_failures() {
        let mut b = Bench::new(100 * TILE);
        b.frame(1., 0., 0.);
        for (scale, x) in [(0., 0.), (f64::NAN, 0.), (1., f64::INFINITY), (-1., 0.)] {
            let at = Transform {
                offset: Point(x, 0.),
                scale,
            };
            let r = b.tiles.prepare(&mut b.offscreen, 1., at, VIEW, &mut page);
            assert!(matches!(r, Err(OffscreenError::BadSize(..))), "{r:?}");
            assert_eq!(b.draw(), (vec![], 0));
        }
        // The tiles of before are still right at their scale, and no other.
        b.frame(1., 0., 0.);
        assert_eq!(b.painted(), 16);
        let bad = Transform {
            offset: Point(0., 0.),
            scale: 0.,
        };
        let r = b.tiles.prepare(&mut b.offscreen, 1., bad, VIEW, &mut page);
        assert!(r.is_err());
        b.frame(2., 0., 0.);
        assert_eq!(b.painted(), 32, "a new scale after a failure");
        b.tiles.clear();

        /// No memory after the first few.
        struct Few(recording::Offscreen, u32);
        impl Offscreen for Few {
            fn paint(
                &mut self,
                w: f64,
                h: f64,
                scale: f64,
                recycle: Option<Image>,
                draw: &mut dyn FnMut(&mut dyn Painter),
            ) -> Result<Image, OffscreenError> {
                if self.1 == 0 {
                    return Err(OffscreenError::Unavailable("none left".into()));
                }
                self.1 -= 1;
                self.0.paint(w, h, scale, recycle, draw)
            }
        }
        let mut few = Few(recording::Offscreen::default(), 3);
        let r = b
            .tiles
            .prepare(&mut few, 1.25, Transform::IDENTITY, VIEW, &mut page);
        assert!(matches!(r, Err(OffscreenError::Unavailable(_))));
        let (images, direct) = b.draw();
        assert_eq!((images.len(), direct), (3, 13));
    }
}
