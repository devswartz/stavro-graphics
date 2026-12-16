//! CPU raster Surface. Needs no GPU or window.

use crate::{FontBook, PaintError, SkiaPainter};
use skia_safe::{
    surfaces, AlphaType, Color, ColorType, Data, EncodedImageFormat, Image, ImageInfo,
};
use stavro_graphics::Rgba;

/// An RGBA raster target of a fixed pixel size.
pub struct RasterSurface {
    surface: skia_safe::Surface,
    device_scale: f64,
    errors: Vec<PaintError>,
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
        })
    }

    pub fn width(&self) -> u32 {
        self.surface.width() as u32
    }

    pub fn height(&self) -> u32 {
        self.surface.height() as u32
    }

    /// Fill every pixel, ignoring transforms and clips.
    pub fn clear(&mut self, [r, g, b, a]: Rgba) {
        self.surface.canvas().clear(Color::from_argb(a, r, g, b));
    }

    /// Borrow a painter for one draw pass, in logical units.
    pub fn painter<'a>(&'a mut self, fonts: &'a FontBook) -> SkiaPainter<'a> {
        let scale = self.device_scale;
        SkiaPainter::new(self.surface.canvas(), fonts, &mut self.errors, scale)
    }

    /// Errors collected since the last check. Call after each pass.
    pub fn take_errors(&mut self) -> Vec<PaintError> {
        std::mem::take(&mut self.errors)
    }

    /// Copy the pixels out as unpremultiplied RGBA.
    pub fn pixels(&mut self) -> Pixels {
        let (w, h) = (self.surface.width(), self.surface.height());
        let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None);
        let mut data = vec![0u8; (w * h * 4) as usize];
        let ok = self
            .surface
            .read_pixels(&info, &mut data, (w * 4) as usize, (0, 0));
        assert!(ok, "reading back a CPU raster surface cannot fail");
        Pixels {
            width: w as u32,
            height: h as u32,
            data,
        }
    }

    /// Encode as PNG.
    pub fn encode_png(&mut self) -> Option<Vec<u8>> {
        let image = self.surface.image_snapshot();
        image
            .encode(None, EncodedImageFormat::PNG, None)
            .map(|d| d.as_bytes().to_vec())
    }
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
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Pixels {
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
