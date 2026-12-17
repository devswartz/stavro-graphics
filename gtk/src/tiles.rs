//! Tiled presentation of the area's CPU frame.
//!
//! After every render the new frame is compared with the previous one in
//! fixed `TILE`×`TILE` device-pixel tiles. If only some tiles changed (a
//! pen stroke, a caret, a selection) the frame is presented as one
//! `gdk::MemoryTexture` per tile and only the changed tiles get a new
//! texture; an unchanged tile keeps the same `GdkTexture` object, so the
//! GSK renderer finds it in its texture cache and does not upload it
//! again. If every tile changed (a first frame, a resize, a scroll, a zoom)
//! the frame is one texture, since one upload is cheaper than many; an
//! unchanged frame keeps its texture. (Before, the host built one
//! full-window texture per frame, about 10 MB at scale 2, and GSK uploaded
//! all of it every frame.)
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
//! One texture is drawn over the same rectangle as before; tiles are drawn
//! over their share of it.

use gtk::prelude::*;
use gtk::{gdk, glib, graphene};

/// Tile edge in device pixels.
pub const TILE: u32 = 256;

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

/// True if region `r` differs between two RGBA frames `width` pixels wide.
pub fn differs_in(a: &[u8], b: &[u8], width: u32, r: Rect) -> bool {
    let (stride, row) = (width as usize * 4, r.w as usize * 4);
    (0..r.h as usize).any(|i| {
        let at = (r.y as usize + i) * stride + r.x as usize * 4;
        a[at..at + row] != b[at..at + row]
    })
}

/// True if region `r` of `frame` differs from `tile` (the region's bytes).
pub fn differs(frame: &[u8], width: u32, r: Rect, tile: &[u8]) -> bool {
    let (stride, row) = (width as usize * 4, r.w as usize * 4);
    (0..r.h as usize).any(|i| {
        let at = (r.y as usize + i) * stride + r.x as usize * 4;
        frame[at..at + row] != tile[i * row..(i + 1) * row]
    })
}

struct Tile {
    rect: Rect,
    bytes: glib::Bytes,
    texture: gdk::MemoryTexture,
}

impl Tile {
    fn new(frame: &[u8], width: u32, rect: Rect) -> Self {
        let bytes = glib::Bytes::from_owned(cut(frame, width, rect));
        let texture = gdk::MemoryTexture::new(
            rect.w as i32,
            rect.h as i32,
            // The frame is cleared to the opaque BACKDROP, so every pixel has
            // alpha 255 and the unpremultiplied bytes are also the
            // premultiplied ones: tagging them premultiplied lets GTK upload
            // them as they are instead of converting every pixel.
            gdk::MemoryFormat::R8g8b8a8Premultiplied,
            &bytes,
            rect.w as usize * 4,
        );
        Tile {
            rect,
            bytes,
            texture,
        }
    }
}

/// What one update did.
#[derive(Debug, Clone, Copy, Default)]
pub struct Update {
    /// Grid tiles whose bytes changed (all of them for a first frame or a
    /// new size).
    pub changed: usize,
    /// Tiles in the grid.
    pub total: usize,
    /// Textures made (each one GSK uploads).
    pub textures: usize,
    /// The frame is now presented as tiles (false: one texture).
    pub tiled: bool,
}

/// The textures of the last frame presented: one texture covering the
/// frame, or one per grid tile.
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
    /// The frame is compared with the previous one tile by tile. When every
    /// tile changed (a first frame, a new size, a scroll or a zoom) it is
    /// one texture: one upload is cheaper than many. When only some changed,
    /// it is tiles and only the changed ones get a new texture (the first
    /// such frame after a whole one builds every tile once). `whole_only`
    /// (the frame does not map 1:1 onto device pixels, see the module
    /// notes) always keeps one texture.
    pub fn update(&mut self, frame: &[u8], width: u32, height: u32, whole_only: bool) -> Update {
        let cells = grid(width, height, false);
        let total = cells.len();
        let same_size = !self.tiles.is_empty() && (width, height) == (self.width, self.height);
        let changed: Vec<usize> = if !same_size {
            (0..total).collect()
        } else if self.tiled {
            (0..total)
                .filter(|i| differs(frame, width, cells[*i], &self.tiles[*i].bytes))
                .collect()
        } else {
            let prev = &self.tiles[0].bytes;
            (0..total)
                .filter(|i| differs_in(frame, prev, width, cells[*i]))
                .collect()
        };
        let mut textures = 0;
        if changed.is_empty() && !(whole_only && self.tiled) {
            // Nothing to do: every texture is still current.
        } else if whole_only || changed.len() == total {
            (self.width, self.height, self.tiled) = (width, height, false);
            self.tiles = vec![Tile::new(frame, width, grid(width, height, true)[0])];
            textures = 1;
        } else if self.tiled {
            for i in &changed {
                self.tiles[*i] = Tile::new(frame, width, cells[*i]);
            }
            textures = changed.len();
        } else {
            self.tiled = true;
            self.tiles = cells.iter().map(|r| Tile::new(frame, width, *r)).collect();
            textures = total;
        }
        Update {
            changed: changed.len(),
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
        for t in &self.tiles {
            let r = t.rect;
            let (x0, y0) = (f64::from(r.x) * kx, f64::from(r.y) * ky);
            let (x1, y1) = (f64::from(r.x + r.w) * kx, f64::from(r.y + r.h) * ky);
            snapshot.append_texture(
                &t.texture,
                &graphene::Rect::new(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32),
            );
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
