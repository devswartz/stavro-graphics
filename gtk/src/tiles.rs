//! Tiled presentation of the area's CPU frame.
//!
//! After every render the new frame is compared with the previous one in
//! fixed `TILE`×`TILE` device-pixel tiles, and only the tiles that changed
//! are made again; an unchanged tile keeps the same `GdkTexture` objects, so
//! the GSK renderer finds them in its texture cache and does not upload them
//! again. An unchanged frame keeps everything.
//!
//! A tile is one or more pieces: the parts of it that are one colour (page
//! background, mostly) are colour nodes, which GSK fills without a texture,
//! and the rest are `gdk::MemoryTexture`s. A frame whose every tile changed
//! (a scroll or a zoom) is presented in the same way: with a software GL a
//! texture the size of the area costs more to allocate (10 MB at scale 2)
//! than its tiles do.
//!
//! Tiles are only used where the frame maps 1:1 onto device pixels (the
//! frame's pixel size is exactly the area's logical size times the device
//! scale, and the area starts on a whole device pixel). Then every texel
//! lands on exactly one device pixel and the tiles give the same pixels as
//! one texture. Anywhere else (a fractional scale whose pixel size was
//! rounded up, or an area at a fractional device offset) GSK resamples the
//! frame, a tile edge would clamp where one texture interpolates across it,
//! so the frame stays one texture drawn exactly as before (it is still
//! reused when the frame did not change).
//!
//! One texture is drawn over the area's rectangle; pieces are drawn over
//! their share of it.

use gtk::prelude::*;
use gtk::{gdk, glib, graphene};

/// Tile edge in device pixels.
pub const TILE: u32 = 256;

/// Edge of the cells a tile is searched in for areas of one colour, in
/// device pixels. Smaller cells find more of them but cost a draw each.
pub const CELL: u32 = 128;

/// A tile's rectangle in frame pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// The tile grid of a `width`×`height` frame (`whole`: one tile), row-major;
/// the last column and row hold what is left.
pub fn grid(width: u32, height: u32, whole: bool) -> Vec<Rect> {
    if whole {
        return vec![Rect {
            x: 0,
            y: 0,
            w: width,
            h: height,
        }];
    }
    let mut out = Vec::new();
    for y in (0..height).step_by(TILE as usize) {
        for x in (0..width).step_by(TILE as usize) {
            out.push(Rect {
                x,
                y,
                w: TILE.min(width - x),
                h: TILE.min(height - y),
            });
        }
    }
    out
}

/// Copy `r` out of an RGBA frame `width` pixels wide.
pub fn cut(frame: &[u8], width: u32, r: Rect) -> Vec<u8> {
    let (stride, row) = (width as usize * 4, r.w as usize * 4);
    let mut out = Vec::with_capacity(row * r.h as usize);
    for y in r.y..r.y + r.h {
        let at = y as usize * stride + r.x as usize * 4;
        out.extend_from_slice(&frame[at..at + row]);
    }
    out
}

/// The one colour of region `r` of an RGBA frame `width` pixels wide, or
/// `None` if it holds more than one.
pub fn flat(frame: &[u8], width: u32, r: Rect) -> Option<[u8; 4]> {
    let (stride, row) = (width as usize * 4, r.w as usize * 4);
    let at = r.y as usize * stride + r.x as usize * 4;
    let first = &frame[at..at + row];
    let one = first[4..] == first[..row - 4]
        && (1..r.h as usize).all(|i| frame[at + i * stride..at + i * stride + row] == *first);
    one.then(|| [first[0], first[1], first[2], first[3]])
}

/// True if region `r` of `frame` differs from `tile` (the region's bytes).
pub fn differs(frame: &[u8], width: u32, r: Rect, tile: &[u8]) -> bool {
    let (stride, row) = (width as usize * 4, r.w as usize * 4);
    (0..r.h as usize).any(|i| {
        let at = (r.y as usize + i) * stride + r.x as usize * 4;
        frame[at..at + row] != tile[i * row..(i + 1) * row]
    })
}

/// Cut `tile` into rectangles that are each one colour (`Some`) or not
/// (`None`): its `CELL` cells, joined along each row and then down equal
/// runs of the following rows.
pub fn pieces(frame: &[u8], width: u32, tile: Rect) -> Vec<(Rect, Option<[u8; 4]>)> {
    let mut out: Vec<(Rect, Option<[u8; 4]>)> = Vec::new();
    for y in (tile.y..tile.y + tile.h).step_by(CELL as usize) {
        let h = CELL.min(tile.y + tile.h - y);
        let mut runs: Vec<(Rect, Option<[u8; 4]>)> = Vec::new();
        for x in (tile.x..tile.x + tile.w).step_by(CELL as usize) {
            let r = Rect {
                x,
                y,
                w: CELL.min(tile.x + tile.w - x),
                h,
            };
            let colour = flat(frame, width, r);
            match runs.last_mut() {
                Some((run, c)) if *c == colour => run.w += r.w,
                _ => runs.push((r, colour)),
            }
        }
        for (r, colour) in runs {
            match out
                .iter_mut()
                .find(|(p, c)| *c == colour && (p.x, p.w, p.y + p.h) == (r.x, r.w, r.y))
            {
                Some((p, _)) => p.h += r.h,
                None => out.push((r, colour)),
            }
        }
    }
    out
}

/// How a piece is drawn.
enum Paint {
    Colour([u8; 4]),
    /// The texture and its bytes, to compare the next frame with.
    Texture(glib::Bytes, gdk::MemoryTexture),
}

/// One grid tile: pieces that cover it exactly once.
struct Tile {
    pieces: Vec<(Rect, Paint)>,
}

impl Tile {
    fn new(frame: &[u8], width: u32, rect: Rect, whole: bool) -> Self {
        let cut_up = if whole {
            vec![(rect, None)]
        } else {
            pieces(frame, width, rect)
        };
        let pieces = cut_up
            .into_iter()
            .map(|(r, colour)| {
                let paint = match colour {
                    Some(c) => Paint::Colour(c),
                    None => {
                        let bytes = glib::Bytes::from_owned(cut(frame, width, r));
                        let texture = gdk::MemoryTexture::new(
                            r.w as i32,
                            r.h as i32,
                            // The frame is cleared to the opaque BACKDROP, so every pixel has
                            // alpha 255 and the unpremultiplied bytes are also the
                            // premultiplied ones: tagging them premultiplied lets GTK upload
                            // them as they are instead of converting every pixel.
                            gdk::MemoryFormat::R8g8b8a8Premultiplied,
                            &bytes,
                            r.w as usize * 4,
                        );
                        Paint::Texture(bytes, texture)
                    }
                };
                (r, paint)
            })
            .collect();
        Tile { pieces }
    }

    /// True if the tile's region of `frame` is not what the tile shows.
    fn differs(&self, frame: &[u8], width: u32) -> bool {
        self.pieces.iter().any(|(r, p)| match p {
            Paint::Colour(c) => flat(frame, width, *r) != Some(*c),
            Paint::Texture(bytes, _) => differs(frame, width, *r, bytes),
        })
    }

    fn textures(&self) -> usize {
        self.pieces
            .iter()
            .filter(|(_, p)| matches!(p, Paint::Texture(..)))
            .count()
    }
}

/// What one update did.
#[derive(Debug, Clone, Copy, Default)]
pub struct Update {
    /// Tiles whose pixels changed (all of them for a first frame or a
    /// new size).
    pub changed: usize,
    /// Tiles in the grid.
    pub total: usize,
    /// Textures made (each one GSK uploads).
    pub textures: usize,
    /// The frame is presented as tiles (false: one texture).
    pub tiled: bool,
}

/// The last frame presented: one texture covering it, or its grid tiles.
#[derive(Default)]
pub struct Tiles {
    width: u32,
    height: u32,
    tiled: bool,
    tiles: Vec<Tile>,
}

impl Tiles {
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    pub fn clear(&mut self) {
        self.tiles.clear();
    }

    /// Bring the textures up to `frame` (`width`×`height` RGBA).
    ///
    /// The frame is compared with the previous one tile by tile, and the
    /// tiles that changed are made again. `whole_only` (the frame does not
    /// map 1:1 onto device pixels, see the module notes) makes the frame one
    /// tile that is always one texture.
    pub fn update(&mut self, frame: &[u8], width: u32, height: u32, whole_only: bool) -> Update {
        let cells = grid(width, height, whole_only);
        let total = cells.len();
        let same = !self.tiles.is_empty()
            && (width, height, !whole_only) == (self.width, self.height, self.tiled);
        if !same {
            (self.width, self.height, self.tiled) = (width, height, !whole_only);
            self.tiles.clear();
        }
        let (mut changed, mut textures) = (0, 0);
        for (i, r) in cells.into_iter().enumerate() {
            if self.tiles.get(i).is_some_and(|t| !t.differs(frame, width)) {
                continue;
            }
            let t = Tile::new(frame, width, r, whole_only);
            changed += 1;
            textures += t.textures();
            match self.tiles.get_mut(i) {
                Some(old) => *old = t,
                None => self.tiles.push(t),
            }
        }
        Update {
            changed,
            total,
            textures,
            tiled: self.tiled,
        }
    }

    /// Append the frame to `snapshot`, filling the area's logical
    /// `w`×`h` as one full-frame texture always has.
    pub fn append(&self, snapshot: &gtk::Snapshot, w: f64, h: f64) {
        if self.tiles.is_empty() {
            return;
        }
        let (kx, ky) = (w / f64::from(self.width), h / f64::from(self.height));
        let at = |r: &Rect| {
            let (x0, y0) = (f64::from(r.x) * kx, f64::from(r.y) * ky);
            let (x1, y1) = (f64::from(r.x + r.w) * kx, f64::from(r.y + r.h) * ky);
            graphene::Rect::new(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32)
        };
        let all = || self.tiles.iter().flat_map(|t| &t.pieces);
        // The colours first: GSK then draws them all in one batch.
        for (r, p) in all() {
            if let Paint::Colour(c) = p {
                let [red, green, blue, alpha] = c.map(|v| f32::from(v) / 255.);
                snapshot.append_color(&gdk::RGBA::new(red, green, blue, alpha), &at(r));
            }
        }
        for (r, p) in all() {
            if let Paint::Texture(_, texture) = p {
                snapshot.append_texture(texture, &at(r));
            }
        }
    }
}

/// True if a `px_w`×`px_h` frame drawn over a logical `w`×`h` area at
/// device `scale`, whose origin is at logical `origin` in its surface,
/// maps 1:1 onto device pixels (so it may be tiled).
pub fn one_to_one(px_w: u32, px_h: u32, w: f64, h: f64, scale: f64, origin: (f64, f64)) -> bool {
    let whole = |v: f64| v.fract() == 0.;
    w * scale == f64::from(px_w)
        && h * scale == f64::from(px_h)
        && whole(origin.0 * scale)
        && whole(origin.1 * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: u32, h: u32, seed: u8) -> Vec<u8> {
        (0..w * h * 4)
            .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
            .collect()
    }

    #[test]
    fn grid_covers_every_pixel_once() {
        for (w, h) in [(1, 1), (256, 256), (257, 255), (2000, 1200), (1250, 750)] {
            let g = grid(w, h, false);
            let mut seen = vec![0u8; (w * h) as usize];
            for r in &g {
                assert!(r.w > 0 && r.h > 0 && r.w <= TILE && r.h <= TILE);
                for y in r.y..r.y + r.h {
                    for x in r.x..r.x + r.w {
                        seen[(y * w + x) as usize] += 1;
                    }
                }
            }
            assert!(seen.iter().all(|s| *s == 1), "{w}x{h}");
            assert_eq!(grid(w, h, true).len(), 1);
        }
    }

    #[test]
    fn cut_tiles_reassemble_the_frame() {
        let (w, h) = (600, 300);
        let f = frame(w, h, 7);
        let mut back = vec![0u8; f.len()];
        for r in grid(w, h, false) {
            let t = cut(&f, w, r);
            assert!(!differs(&f, w, r, &t));
            for (i, row) in t.chunks(r.w as usize * 4).enumerate() {
                let at = ((r.y as usize + i) * w as usize + r.x as usize) * 4;
                back[at..at + row.len()].copy_from_slice(row);
            }
        }
        assert_eq!(back, f);
    }

    /// A frame of one colour with a few marks.
    fn page(w: u32, h: u32, marks: &[(u32, u32)]) -> Vec<u8> {
        let mut f = [250, 249, 247, 255].repeat((w * h) as usize);
        for (x, y) in marks {
            f[((y * w + x) * 4) as usize] = 0;
        }
        f
    }

    #[test]
    fn pieces_cover_a_tile_once_and_their_colours_are_exact() {
        let (w, h) = (700, 520);
        let f = page(w, h, &[(0, 0), (255, 255), (300, 200), (699, 519)]);
        let mut seen = vec![0u8; (w * h) as usize];
        let mut flats = 0;
        for (r, colour) in grid(w, h, false).iter().flat_map(|t| pieces(&f, w, *t)) {
            assert_eq!(colour, flat(&f, w, r), "{r:?}");
            flats += usize::from(colour.is_some());
            for y in r.y..r.y + r.h {
                for x in r.x..r.x + r.w {
                    seen[(y * w + x) as usize] += 1;
                }
            }
        }
        assert!(seen.iter().all(|s| *s == 1));
        assert!(flats > 0);
    }

    #[test]
    fn flat_sees_one_pixel_anywhere_in_the_region() {
        let (w, h) = (40, 30);
        let r = Rect {
            x: 5,
            y: 4,
            w: 20,
            h: 10,
        };
        assert_eq!(flat(&page(w, h, &[]), w, r), Some([250, 249, 247, 255]));
        for at in [(5, 4), (24, 4), (5, 13), (24, 13), (11, 9)] {
            assert_eq!(flat(&page(w, h, &[at]), w, r), None, "{at:?}");
        }
        for at in [(4, 4), (25, 4), (5, 3), (5, 14)] {
            assert!(flat(&page(w, h, &[at]), w, r).is_some(), "{at:?}");
        }
    }

    #[test]
    fn update_makes_only_the_changed_tiles_again() {
        let (w, h) = (700, 520);
        let mut t = Tiles::default();
        let sum = |u: Update| (u.changed, u.total, u.textures, u.tiled);
        // Nine tiles, none with anything on it: no textures at all.
        assert_eq!(
            sum(t.update(&page(w, h, &[]), w, h, false)),
            (9, 9, 0, true)
        );
        let marked = page(w, h, &[(10, 10)]);
        assert_eq!(sum(t.update(&marked, w, h, false)), (1, 9, 1, true));
        assert_eq!(sum(t.update(&marked, w, h, false)), (0, 9, 0, true));
        // Not 1:1 with device pixels: one texture, whatever is on it.
        assert_eq!(sum(t.update(&marked, w, h, true)), (1, 1, 1, false));
        assert_eq!(sum(t.update(&marked, w, h, true)), (0, 1, 0, false));
        // A new size makes every tile again.
        assert_eq!(
            sum(t.update(&page(w, 256, &[]), w, 256, false)),
            (3, 3, 0, true)
        );
    }

    #[test]
    fn one_changed_pixel_marks_only_its_tile() {
        let (w, h) = (700, 520);
        let f = frame(w, h, 1);
        let mut g = f.clone();
        let (px, py) = (513u32, 300u32);
        g[((py * w + px) * 4 + 2) as usize] ^= 1;
        let changed: Vec<Rect> = grid(w, h, false)
            .into_iter()
            .filter(|r| differs(&g, w, *r, &cut(&f, w, *r)))
            .collect();
        assert_eq!(
            changed,
            vec![Rect {
                x: 512,
                y: 256,
                w: 188,
                h: 256
            }]
        );
    }

    #[test]
    fn one_to_one_mapping() {
        assert!(one_to_one(2000, 1200, 1000., 600., 2., (0., 46.)));
        assert!(one_to_one(1250, 750, 1000., 600., 1.25, (0., 48.)));
        // Pixel size rounded up: GSK resamples, so no tiles.
        assert!(!one_to_one(1251, 750, 1001., 600., 1.25, (0., 48.)));
        // Origin on a fractional device pixel.
        assert!(!one_to_one(1250, 750, 1000., 600., 1.25, (0., 47.)));
    }
}
