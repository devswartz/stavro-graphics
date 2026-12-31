//! CPU raster Surface. Needs no GPU or window.

use crate::painter::SkiaPainter;
use crate::{FontBook, PaintError, PixelRect};
use skia_safe::{
    surfaces, AlphaType, ClipOp, Color, ColorType, Data, EncodedImageFormat, Image, ImageInfo,
};
use stavro_graphics::print::{dots_per_metre, PageSize, POINTS_PER_INCH};
use stavro_graphics::{Painter, Rgba, WorkMeter};

/// An RGBA raster target of a fixed pixel size.
pub struct RasterSurface {
    surface: skia_safe::Surface,
    device_scale: f64,
    errors: Vec<PaintError>,
    meter: Option<WorkMeter>,
}

impl RasterSurface {
    /// `device_scale` maps logical units to pixels (2.0 on a Retina display).
    /// Returns `None` for a zero or oversized surface.
    pub fn new(width: u32, height: u32, device_scale: f64) -> Option<Self> {
        if !(device_scale.is_finite() && device_scale > 0.) {
            return None;
        }
        let size = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
        let surface = surfaces::raster_n32_premul(size)?;
        Some(Self {
            surface,
            device_scale,
            errors: Vec::new(),
            meter: None,
        })
    }

    /// A raster of a whole `page` at `dpi` dots per inch (M9): one logical
    /// unit is one point, so a view laid out in points draws at physical
    /// size. Each side is rounded to whole pixels
    /// ([PageSize::pixels_at]); `None` for a bad dpi or an oversized page.
    pub fn page(page: PageSize, dpi: f64) -> Option<Self> {
        let (w, h) = page.pixels_at(dpi)?;
        Self::new(w, h, dpi / POINTS_PER_INCH)
    }

    /// Width in device pixels.
    pub fn width(&self) -> u32 {
        self.surface.width() as u32
    }

    /// Height in device pixels.
    pub fn height(&self) -> u32 {
        self.surface.height() as u32
    }

    /// Fill every pixel, ignoring transforms and clips.
    pub fn clear(&mut self, [r, g, b, a]: Rgba) {
        self.surface.canvas().clear(Color::from_argb(a, r, g, b));
    }

    /// Fill the pixels of `r` only.
    pub(crate) fn clear_rect(&mut self, r: PixelRect, [cr, g, b, a]: Rgba) {
        let canvas = self.surface.canvas();
        canvas.save();
        let r = skia_safe::Rect::from_xywh(r.x as f32, r.y as f32, r.w as f32, r.h as f32);
        canvas.clip_rect(r, ClipOp::Intersect, false);
        canvas.clear(Color::from_argb(a, cr, g, b));
        canvas.restore();
    }

    /// Count the work of later passes in `meter`, or stop with `None` (the
    /// default). Every painter lent is a replay of the whole
    /// surface.
    pub fn set_meter(&mut self, meter: Option<WorkMeter>) {
        self.meter = meter;
    }

    /// Borrow a painter for one draw pass, in logical units.
    pub fn painter<'a>(&'a mut self, fonts: &'a FontBook) -> impl Painter + 'a {
        let meter = self.meter.clone();
        whole_pass(meter.as_ref(), self.width(), self.height());
        self.skia_painter(fonts).with_meter(meter)
    }

    pub(crate) fn skia_painter<'a>(&'a mut self, fonts: &'a FontBook) -> SkiaPainter<'a> {
        let scale = self.device_scale;
        SkiaPainter::new(self.surface.canvas(), fonts, &mut self.errors, scale)
    }

    /// Errors collected since the last check. Call after each pass.
    pub fn take_errors(&mut self) -> Vec<PaintError> {
        std::mem::take(&mut self.errors)
    }

    /// Copy the pixels out as unpremultiplied RGBA.
    pub fn pixels(&mut self) -> Pixels {
        let mut data = Vec::new();
        self.read_rgba_into(&mut data);
        Pixels {
            width: self.width(),
            height: self.height(),
            data,
        }
    }

    /// Copy the pixels as unpremultiplied RGBA into `data`, resized to fit
    /// (`width * height * 4` bytes, rows top first). A host presenting every
    /// frame keeps one buffer instead of allocating a frame's worth each time.
    pub fn read_rgba_into(&mut self, data: &mut Vec<u8>) {
        let (w, h) = (self.surface.width(), self.surface.height());
        let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None);
        data.resize((w * h * 4) as usize, 0);
        let ok = self
            .surface
            .read_pixels(&info, data, (w * 4) as usize, (0, 0));
        assert!(ok, "reading back a CPU raster surface cannot fail");
    }

    /// Copy the pixels as premultiplied RGBA into `data`, resized to fit
    /// (`width * height * 4` bytes, rows top first). Skia keeps the surface
    /// premultiplied, so this is a channel swizzle, about a third of the
    /// cost of [RasterSurface::read_rgba_into], which also divides every
    /// pixel by its alpha. For a surface cleared to an opaque colour every
    /// alpha stays 255 and the bytes are the same as the unpremultiplied
    /// ones.
    pub fn read_premul_rgba_into(&mut self, data: &mut Vec<u8>) {
        self.read_premul_rgba_rect(PixelRect::full(self.width(), self.height()), data);
    }

    /// [RasterSurface::read_premul_rgba_into] for the pixels of `r` (inside
    /// the surface) only; the rest of the frame in `data` stays.
    pub(crate) fn read_premul_rgba_rect(&mut self, r: PixelRect, data: &mut Vec<u8>) {
        let (w, h) = (self.width() as usize, self.height() as usize);
        data.resize(w * h * 4, 0);
        let size = (r.w as i32, r.h as i32);
        let info = ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Premul, None);
        let from = (r.y as usize * w + r.x as usize) * 4;
        let at = (r.x as i32, r.y as i32);
        let ok = self
            .surface
            .read_pixels(&info, &mut data[from..], w * 4, at);
        assert!(ok, "reading back a CPU raster surface cannot fail");
    }

    /// Encode as PNG.
    pub fn encode_png(&mut self) -> Option<Vec<u8>> {
        let image = self.surface.image_snapshot();
        image
            .encode(None, EncodedImageFormat::PNG, None)
            .map(|d| d.as_bytes().to_vec())
    }

    /// Encode as PNG carrying its physical resolution: a `pHYs` chunk of
    /// `dpi` in dots per metre, so image tools and printers place it at
    /// actual size.
    pub fn encode_png_at_dpi(&mut self, dpi: f64) -> Option<Vec<u8>> {
        if !(dpi.is_finite() && dpi > 0.) {
            return None;
        }
        with_phys(&self.encode_png()?, dots_per_metre(dpi))
    }
}

/// Count a pass over every pixel of a surface.
pub(crate) fn whole_pass(meter: Option<&WorkMeter>, width: u32, height: u32) {
    if let Some(m) = meter {
        let pixels = PixelRect::full(width, height).area();
        m.record(|w| {
            w.replays += 1;
            w.damage_pixels += pixels;
            w.repainted_pixels += pixels;
        });
    }
}

/// Insert (or replace) the `pHYs` chunk of a PNG right after `IHDR`.
fn with_phys(png: &[u8], per_metre: u32) -> Option<Vec<u8>> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if !png.starts_with(SIGNATURE) {
        return None;
    }
    let mut out = png[..8].to_vec();
    let mut at = 8;
    while at + 12 <= png.len() {
        let len = u32::from_be_bytes(png[at..at + 4].try_into().ok()?) as usize;
        let end = at.checked_add(12 + len).filter(|&e| e <= png.len())?;
        let kind = &png[at + 4..at + 8];
        if kind != b"pHYs" {
            out.extend_from_slice(&png[at..end]);
        }
        if kind == b"IHDR" {
            let mut body = b"pHYs".to_vec();
            body.extend_from_slice(&per_metre.to_be_bytes());
            body.extend_from_slice(&per_metre.to_be_bytes());
            body.push(1); // unit: metre
            out.extend_from_slice(&9u32.to_be_bytes());
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc32(&body).to_be_bytes());
        }
        at = end;
    }
    (at == png.len()).then_some(out)
}

/// The PNG chunk CRC (ISO 3309, reflected polynomial 0xEDB88320).
fn crc32(bytes: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in bytes {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

/// The physical resolution a PNG states in its `pHYs` chunk, in dots per
/// inch `(x, y)`; `None` without one or when its unit is not the metre.
pub fn png_dpi(png: &[u8]) -> Option<(f64, f64)> {
    let mut at = 8;
    while at + 12 <= png.len() {
        let len = u32::from_be_bytes(png[at..at + 4].try_into().ok()?) as usize;
        if &png[at + 4..at + 8] == b"pHYs" && len == 9 && at + 17 <= png.len() {
            let x = u32::from_be_bytes(png[at + 8..at + 12].try_into().ok()?);
            let y = u32::from_be_bytes(png[at + 12..at + 16].try_into().ok()?);
            return (png[at + 16] == 1).then_some((f64::from(x) * 0.0254, f64::from(y) * 0.0254));
        }
        at = at.checked_add(12 + len)?;
    }
    None
}

/// Decode a PNG (or any format Skia's codecs read) into unpremultiplied
/// RGBA8, e.g. a committed reference capture. `None` if it does not decode.
pub fn decode_image(bytes: &[u8]) -> Option<Pixels> {
    let image = Image::from_encoded(Data::new_copy(bytes))?;
    let (w, h) = (image.width(), image.height());
    let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut data = vec![0u8; usize::try_from(w * h * 4).ok()?];
    image
        .read_pixels(
            &info,
            &mut data,
            (w * 4) as usize,
            (0, 0),
            skia_safe::image::CachingHint::Disallow,
        )
        .then_some(Pixels {
            width: w as u32,
            height: h as u32,
            data,
        })
}

/// An RGBA8 unpremultiplied copy of a raster surface.
pub struct Pixels {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes, rows top first.
    pub data: Vec<u8>,
}

impl Pixels {
    /// The pixel at column `x`, row `y`; panics outside the surface.
    pub fn get(&self, x: u32, y: u32) -> Rgba {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_the_png_spec() {
        // The CRC of an IEND chunk's type is the well-known AE426082.
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
    }

    #[test]
    fn page_png_states_its_dpi() {
        let mut s = RasterSurface::page(PageSize::LETTER, 72.).unwrap();
        assert_eq!((s.width(), s.height()), (612, 792));
        s.clear([255, 255, 255, 255]);
        let png = s.encode_png_at_dpi(300.).unwrap();
        let (x, y) = png_dpi(&png).unwrap();
        assert!((x - 300.).abs() < 0.01 && (y - 300.).abs() < 0.01);
        let back = decode_image(&png).unwrap();
        assert_eq!((back.width, back.height), (612, 792));
        // Re-stating replaces the chunk instead of adding a second one.
        let again = with_phys(&png, dots_per_metre(144.)).unwrap();
        assert_eq!(again.len(), png.len());
        assert!((png_dpi(&again).unwrap().0 - 144.).abs() < 0.01);
    }
}
