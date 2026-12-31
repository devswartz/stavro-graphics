//! A CPU frame kept between paints, repainted only where it changed.

use crate::painter::Cull;
use crate::{FontBook, PaintError, RasterSurface};
use stavro_graphics::{Damage, Painter, Rect, Rgba, WorkMeter};

/// A rectangle of whole device pixels.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width.
    pub w: u32,
    /// Height.
    pub h: u32,
}

impl PixelRect {
    /// A whole `w` × `h` frame.
    pub fn full(w: u32, h: u32) -> PixelRect {
        PixelRect { x: 0, y: 0, w, h }
    }

    /// Whether it covers no pixel.
    pub fn is_empty(self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// Without a side it is the empty rectangle, wherever it was.
    fn or_empty(self) -> PixelRect {
        if self.is_empty() {
            PixelRect::default()
        } else {
            self
        }
    }

    /// Pixels inside.
    pub fn area(self) -> u64 {
        u64::from(self.w) * u64::from(self.h)
    }

    /// The smallest rectangle covering both.
    pub fn union(self, o: PixelRect) -> PixelRect {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return self;
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        PixelRect {
            x,
            y,
            w: (self.x + self.w).max(o.x + o.w) - x,
            h: (self.y + self.h).max(o.y + o.h) - y,
        }
    }

    /// The pixels `r` (logical units) can touch at `scale`, with `margin`
    /// pixels around them, inside a `w` × `h` frame.
    fn covering(
        Rect(x, y, rw, rh): Rect,
        scale: f64,
        margin: f64,
        (w, h): (u32, u32),
    ) -> PixelRect {
        if !(rw > 0. && rh > 0.) {
            return PixelRect::default();
        }
        let lo = |v: f64, max: u32| ((v * scale).floor() - margin).clamp(0., f64::from(max)) as u32;
        let hi = |v: f64, max: u32| ((v * scale).ceil() + margin).clamp(0., f64::from(max)) as u32;
        let (x0, y0) = (lo(x, w), lo(y, h));
        PixelRect {
            x: x0,
            y: y0,
            w: hi(x + rw, w).saturating_sub(x0),
            h: hi(y + rh, h).saturating_sub(y0),
        }
        .or_empty()
    }
}

/// The last frame's pixels and the raster surface that repaints them.
///
/// A partial paint is not drawn under a clip: Skia's antialiasing of a shape
/// depends on the clip around it, so a clipped repaint differs from a full
/// one by a few levels, also far from the clip's edge. Instead the painter
/// leaves out every operation that cannot touch the damage and draws the
/// others whole, exactly as a full frame does; only the damaged pixels are
/// then copied out. The surface is scratch space, [RetainedFrame::data] is
/// the frame.
#[derive(Default)]
pub struct RetainedFrame {
    surface: Option<RasterSurface>,
    scale: f64,
    backdrop: Rgba,
    data: Vec<u8>,
    /// `data` holds a finished frame at this size, scale and backdrop.
    valid: bool,
    serial: u64,
    meter: Option<WorkMeter>,
}

/// Pixels around damage for antialiasing.
const MARGIN: f64 = 1.;

/// What to repaint of a `size` frame: the damage with its margin, or all of
/// it if there is no `valid` frame to add to.
pub(crate) fn repaint_areas(
    damage: Damage,
    valid: bool,
    scale: f64,
    size: (u32, u32),
) -> [PixelRect; 2] {
    let full = PixelRect::full(size.0, size.1);
    match damage {
        Damage::Rects(r) if valid => {
            let areas = r.map(|r| PixelRect::covering(r, scale, MARGIN, size));
            if areas.contains(&full) {
                [full, PixelRect::default()]
            } else {
                areas
            }
        }
        _ => [full, PixelRect::default()],
    }
}

/// Count a pass that repaints `areas` because of `damage`.
pub(crate) fn count_pass(
    meter: Option<&WorkMeter>,
    damage: Damage,
    areas: [PixelRect; 2],
    scale: f64,
    size: (u32, u32),
) {
    let Some(m) = meter else { return };
    let changed: u64 = match damage {
        Damage::Rects(r) => r
            .iter()
            .map(|r| PixelRect::covering(*r, scale, 0., size).area())
            .sum(),
        _ => PixelRect::full(size.0, size.1).area(),
    };
    m.record(|work| {
        work.replays += 1;
        work.damage_pixels += changed;
        work.repainted_pixels += areas.iter().map(|a| a.area()).sum::<u64>();
    });
}

impl RetainedFrame {
    /// Count the work of later passes in `meter`, or stop with `None` (the
    /// default). [stavro_graphics::work] tells how the
    /// areas it reports relate.
    pub fn set_meter(&mut self, meter: Option<WorkMeter>) {
        self.meter = meter;
    }

    /// Bring the frame up to date: `draw` draws the whole view, of which
    /// `damage` (in logical units) changed since the last paint. Returns the
    /// pixels repainted (up to two areas, perhaps empty). The whole frame is
    /// repainted for [Damage::All], the first time, at a new size, scale or
    /// backdrop and after an error.
    ///
    /// `backdrop` must be opaque (its alpha is ignored), so the pixels are
    /// both premultiplied and unpremultiplied.
    pub fn paint(
        &mut self,
        (w, h): (u32, u32),
        scale: f64,
        [r, g, b, _]: Rgba,
        fonts: &FontBook,
        damage: Damage,
        draw: impl FnOnce(&mut dyn Painter),
    ) -> Result<[PixelRect; 2], RetainedError> {
        let backdrop = [r, g, b, 255];
        let same = self.surface.as_ref().is_some_and(|s| {
            (s.width(), s.height(), self.scale) == (w, h, scale) && self.backdrop == backdrop
        });
        if !same {
            self.valid = false;
            self.surface = None;
            self.surface = Some(RasterSurface::new(w, h, scale).ok_or(RetainedError::Surface)?);
            (self.scale, self.backdrop) = (scale, backdrop);
        }
        let full = PixelRect::full(w, h);
        let areas = repaint_areas(damage, self.valid, scale, (w, h));
        self.serial += 1;
        if areas.iter().all(|a| a.is_empty()) {
            return Ok(areas);
        }
        self.valid = false;
        count_pass(self.meter.as_ref(), damage, areas, scale, (w, h));
        let meter = self.meter.clone();
        let surface = self.surface.as_mut().expect("created above");
        if areas[0] == full {
            surface.clear(backdrop);
            draw(&mut surface.skia_painter(fonts).with_meter(meter));
        } else {
            for a in areas {
                surface.clear_rect(a, backdrop);
            }
            let painter = surface.skia_painter(fonts).with_meter(meter);
            draw(&mut painter.with_cull(Cull::to(areas)));
        }
        let errors = surface.take_errors();
        if !errors.is_empty() {
            return Err(RetainedError::Paint(errors));
        }
        for a in areas.into_iter().filter(|a| !a.is_empty()) {
            surface.read_premul_rgba_rect(a, &mut self.data);
        }
        self.valid = true;
        Ok(areas)
    }

    /// RGBA, rows top first, `width * height * 4` bytes, all opaque.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Counts the paints. A host that copies only the pixels a paint
    /// repainted must copy the whole frame if it missed one.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// True while it holds a raster surface.
    pub fn is_allocated(&self) -> bool {
        self.surface.is_some()
    }
}

/// Why [RetainedFrame::paint] failed.
#[derive(Debug, Clone, PartialEq)]
pub enum RetainedError {
    /// No raster surface of that size.
    Surface,
    /// The view drew something invalid.
    Paint(Vec<PaintError>),
}

impl std::fmt::Display for RetainedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Surface => write!(f, "could not create a raster surface"),
            Self::Paint(e) => write!(f, "paint errors: {e:?}"),
        }
    }
}

impl std::error::Error for RetainedError {}
