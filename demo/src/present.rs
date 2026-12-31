//! Partial presents of the CPU windows. softbuffer keeps the last buffer (or
//! the last two), so only the pixels that changed since are copied into it.
//!
//! On Wayland only those pixels are handed to the compositor too, which
//! keeps the rest. X11 and Windows get the whole buffer: they do not keep
//! what another window covered, winit reports such an expose as a redraw
//! like any other and may merge it with ours, and the copy happens beside
//! the application. macOS always gives a new buffer, so everything is copied.

use stavro_graphics_skia::PixelRect;
use std::num::NonZeroU32;
use std::rc::Rc;
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::window::Window;

/// A window's softbuffer surface and what its buffers show.
pub struct Presenter {
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    wayland: bool,
    shown: Shown,
}

/// RGBA pixels to put into the window with their top left at `at`.
pub struct Part<'a> {
    /// Row-major pixels, four bytes each, `size.0 * size.1 * 4` in all.
    pub data: &'a [u8],
    /// Width and height in physical px.
    pub size: (u32, u32),
    /// Top left in the window, physical px.
    pub at: (u32, u32),
}

/// One frame of a window.
pub struct Contents<'a> {
    /// The window's size in pixels.
    pub size: (NonZeroU32, NonZeroU32),
    /// RGBA colour wherever no part covers the window (alpha is not used).
    pub backdrop: [u8; 4],
    /// Drawn over the backdrop in order, so later parts cover earlier ones.
    pub parts: &'a [Part<'a>],
    /// What changed since the frame numbered one less, in window pixels.
    pub changed: &'a [PixelRect],
    /// Frame number, counting from 1. A frame that does not follow the last
    /// one presented by exactly one is copied whole.
    pub serial: u64,
}

impl Presenter {
    /// A softbuffer surface for `window`; `Err` says why it could not be made.
    pub fn new(window: &Rc<Window>) -> Result<Self, String> {
        let surface = softbuffer::Context::new(window.clone())
            .and_then(|ctx| softbuffer::Surface::new(&ctx, window.clone()))
            .map_err(|e| format!("softbuffer: {e}"))?;
        let wayland = window
            .display_handle()
            .is_ok_and(|h| matches!(h.as_raw(), RawDisplayHandle::Wayland(_)));
        Ok(Self {
            surface,
            wayland,
            shown: Shown::default(),
        })
    }

    /// Bring the window's buffer up to date and present it. Returns how many
    /// pixels the window system was told changed.
    pub fn present(&mut self, c: &Contents<'_>) -> Result<u64, String> {
        let (w, h) = c.size;
        self.surface
            .resize(w, h)
            .map_err(|e| format!("resize surface: {e}"))?;
        let mut buffer = self
            .surface
            .buffer_mut()
            .map_err(|e| format!("buffer: {e}"))?;
        let size = (w.get(), h.get());
        // Forgotten until the present succeeded.
        let shown = std::mem::take(&mut self.shown);
        let stale = shown.stale(buffer.age(), size, c.serial, c.changed);
        copy(&mut buffer, size, c.backdrop, c.parts, &stale);
        let known = shown.follows(size, c.serial);
        let mut pixels = u64::from(size.0) * u64::from(size.1);
        let presented = if self.wayland && known {
            pixels = c.changed.iter().map(|r| clipped(*r, size).area()).sum();
            let damage: Vec<_> = c.changed.iter().filter_map(|r| rect(*r, size)).collect();
            buffer.present_with_damage(&damage)
        } else {
            buffer.present()
        };
        presented.map_err(|e| format!("present: {e}"))?;
        self.shown = Shown {
            size,
            serial: c.serial,
            changed: if known {
                c.changed.to_vec()
            } else {
                full(size)
            },
        };
        Ok(pixels)
    }
}

fn rect(r: PixelRect, size: (u32, u32)) -> Option<softbuffer::Rect> {
    let r = clipped(r, size);
    Some(softbuffer::Rect {
        x: r.x,
        y: r.y,
        width: NonZeroU32::new(r.w)?,
        height: NonZeroU32::new(r.h)?,
    })
}

fn full((w, h): (u32, u32)) -> Vec<PixelRect> {
    vec![PixelRect::full(w, h)]
}

/// The last frame presented.
#[derive(Default)]
struct Shown {
    size: (u32, u32),
    serial: u64,
    /// What it changed from the one before.
    changed: Vec<PixelRect>,
}

impl Shown {
    /// True if frame `serial` comes right after this one.
    fn follows(&self, size: (u32, u32), serial: u64) -> bool {
        self.size == size && self.serial != 0 && self.serial + 1 == serial
    }

    /// The pixels a buffer of `age` lacks: `age` 1 holds the last frame, 2
    /// the one before it, 0 nothing known.
    fn stale(
        &self,
        age: u8,
        size: (u32, u32),
        serial: u64,
        changed: &[PixelRect],
    ) -> Vec<PixelRect> {
        match age {
            1 if self.follows(size, serial) => changed.to_vec(),
            2 if self.follows(size, serial) => [&self.changed[..], changed].concat(),
            _ => full(size),
        }
    }
}

fn clipped(r: PixelRect, (w, h): (u32, u32)) -> PixelRect {
    let (x, y) = (r.x.min(w), r.y.min(h));
    PixelRect {
        x,
        y,
        w: r.w.min(w - x),
        h: r.h.min(h - y),
    }
}

/// Fill `areas` of the `w` × `h` buffer with the parts over the backdrop.
fn copy(
    buffer: &mut [u32],
    (w, h): (u32, u32),
    backdrop: [u8; 4],
    parts: &[Part<'_>],
    areas: &[PixelRect],
) {
    let pack = |px: &[u8; 4]| (u32::from(px[0]) << 16) | (u32::from(px[1]) << 8) | u32::from(px[2]);
    let row = |y: u32, x0: u32, x1: u32| (y * w + x0) as usize..(y * w + x1) as usize;
    for area in areas.iter().map(|r| clipped(*r, (w, h))) {
        let (right, bottom) = (area.x + area.w, area.y + area.h);
        for y in area.y..bottom {
            buffer[row(y, area.x, right)].fill(pack(&backdrop));
        }
        for p in parts {
            let ((px, py), (pw, ph)) = (p.at, p.size);
            let (x0, x1) = (area.x.max(px), right.min(px + pw));
            if x0 >= x1 {
                continue;
            }
            for y in area.y.max(py)..bottom.min(py + ph) {
                let from = ((y - py) * pw + x0 - px) as usize * 4;
                let src = &p.data[from..from + (x1 - x0) as usize * 4];
                let dst = &mut buffer[row(y, x0, x1)];
                for (d, s) in dst.iter_mut().zip(src.as_chunks::<4>().0) {
                    *d = pack(s);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (12, 9);
    const BACKDROP: [u8; 4] = [9, 9, 9, 255];

    /// A strip above an area that is smaller than the window.
    fn parts<'a>(strip: &'a [u8], area: &'a [u8]) -> [Part<'a>; 2] {
        [
            Part {
                data: strip,
                size: (12, 2),
                at: (0, 0),
            },
            Part {
                data: area,
                size: (10, 6),
                at: (0, 2),
            },
        ]
    }

    /// Frames that each change a few pixels, presented through one, two or
    /// three buffers in turn: every buffer shown is what a full copy gives.
    #[test]
    fn buffers_of_any_age_end_up_as_a_full_copy() {
        let mut seed = 5_u32;
        let mut next = |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % n
        };
        for buffers in 1..=3_usize {
            let (mut strip, mut area) = (vec![1; 12 * 2 * 4], vec![2; 10 * 6 * 4]);
            let mut chain = vec![vec![0_u32; 12 * 9]; buffers];
            let mut shown = Shown::default();
            let mut partial = 0;
            for serial in 1..60_u64 {
                let at = PixelRect {
                    x: next(10),
                    y: next(6),
                    w: 1,
                    h: 1,
                };
                area[((at.y * 10 + at.x) * 4) as usize] = next(200) as u8;
                let mut changed = vec![PixelRect { y: at.y + 2, ..at }];
                if next(4) == 0 {
                    strip.fill(next(200) as u8);
                    changed.push(PixelRect::full(12, 2));
                }
                if next(9) == 0 {
                    continue; // Rendered but never presented.
                }
                let i = serial as usize % buffers;
                // Skipped frames make the real age unknown here: report it
                // only while each buffer was used in turn.
                let used = chain[i].iter().any(|p| *p != 0);
                let age = match (used, shown.follows(SIZE, serial)) {
                    (true, true) => buffers as u8,
                    _ => 0,
                };
                let stale = shown.stale(age, SIZE, serial, &changed);
                partial += usize::from(stale != full(SIZE));
                copy(&mut chain[i], SIZE, BACKDROP, &parts(&strip, &area), &stale);
                let mut want = vec![0; 12 * 9];
                let all = full(SIZE);
                copy(&mut want, SIZE, BACKDROP, &parts(&strip, &area), &all);
                assert_eq!(chain[i], want, "{buffers} buffers, frame {serial}");
                let known = shown.follows(SIZE, serial);
                shown = Shown {
                    size: SIZE,
                    serial,
                    changed: if known { changed } else { full(SIZE) },
                };
            }
            assert_eq!(partial > 20, buffers < 3, "{buffers} buffers: {partial}");
        }
    }

    #[test]
    fn a_new_size_a_missed_frame_or_an_unknown_buffer_is_copied_whole() {
        let changed = [PixelRect::full(1, 1)];
        let shown = Shown {
            size: SIZE,
            serial: 4,
            changed: vec![PixelRect::full(2, 2)],
        };
        let whole = full(SIZE);
        assert_eq!(shown.stale(1, SIZE, 5, &changed), changed);
        assert_eq!(shown.stale(2, SIZE, 5, &changed).len(), 2);
        assert_eq!(shown.stale(0, SIZE, 5, &changed), whole);
        assert_eq!(shown.stale(3, SIZE, 5, &changed), whole);
        assert_eq!(shown.stale(1, SIZE, 6, &changed), whole);
        assert_eq!(shown.stale(1, (9, 12), 5, &changed), full((9, 12)));
        let first = Shown::default().stale(1, SIZE, 1, &changed);
        assert_eq!(first, whole);
    }
}
