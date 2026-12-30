//! Images and offscreen Surfaces for the Skia backend (M5).
//!
//! - [load_image] decodes a bundled PNG or JPEG into a portable
//!   [Image] backed by a Skia raster image.
//! - [OffscreenPool] owns the bookkeeping of offscreen surfaces (how many
//!   were made, reused and are alive). Its [OffscreenPool::raster] lends a
//!   [SkiaOffscreen] that draws into CPU raster surfaces;
//!   `GlSurface::offscreen` (feature `gl`) lends one that renders into GPU
//!   render targets of the same context, so the cached content never leaves
//!   GPU memory.
//!
//! Each image keeps its surface. When the caller hands a unique image back
//! as `recycle`, its snapshot is dropped first so Skia draws into the same
//! pixels (no copy-on-write) and the pool allocates nothing.

use crate::{FontBook, Pixels, SkiaPainter};
use skia_safe::{surfaces, AlphaType, Color, ColorType, Data, ImageInfo};
use stavro_graphics::image::pixel_size;
use stavro_graphics::{Image, Offscreen, OffscreenError, Painter, View};
use std::cell::Cell;
use std::rc::Rc;

/// Decode PNG or JPEG bytes into an image at `scale` pixels per logical
/// unit (1 for an ordinary bitmap). Decodes now, so the first draw does
/// not. `None` if the bytes do not decode.
pub fn load_image(bytes: &[u8], scale: f64) -> Option<Image> {
    if !(scale.is_finite() && scale > 0.) {
        return None;
    }
    let lazy = skia_safe::Image::from_encoded(Data::new_copy(bytes))?;
    let image = lazy.make_raster_image(None, None)?;
    let (w, h) = (image.width() as u32, image.height() as u32);
    Some(Image::new(
        w,
        h,
        scale,
        SkiaImage {
            image,
            surface: None,
            _live: None,
        },
    ))
}

/// An image from unpremultiplied RGBA8 rows (`width * 4` bytes each), at
/// `scale` pixels per logical unit: pixels a program computed, such as a
/// mask. `None` if the sizes do not match.
pub fn image_from_rgba(width: u32, height: u32, rgba: &[u8], scale: f64) -> Option<Image> {
    if !(scale.is_finite() && scale > 0.) || rgba.len() != (width as usize * height as usize * 4) {
        return None;
    }
    let size = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
    let info = ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Unpremul, None);
    let image =
        skia_safe::images::raster_from_data(&info, Data::new_copy(rgba), width as usize * 4)?;
    Some(Image::new(
        width,
        height,
        scale,
        SkiaImage {
            image,
            surface: None,
            _live: None,
        },
    ))
}

/// Unpremultiplied RGBA of a CPU-resident image (a decoded bitmap or a
/// raster offscreen). `None` for a GPU texture: reading one back is a
/// GPU-to-CPU copy, which only `GlSurface::image_pixels` does, and counts.
pub fn image_pixels(image: &Image) -> Option<Pixels> {
    let sk = image.backend::<SkiaImage>()?;
    if sk.image.is_texture_backed() {
        return None;
    }
    read(&sk.image)
}

fn read(image: &skia_safe::Image) -> Option<Pixels> {
    let (w, h) = (image.width(), image.height());
    let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut data = vec![0u8; usize::try_from(w * h * 4).ok()?];
    let ok = image.read_pixels(
        &info,
        &mut data,
        (w * 4) as usize,
        (0, 0),
        skia_safe::image::CachingHint::Disallow,
    );
    ok.then_some(Pixels {
        width: w as u32,
        height: h as u32,
        data,
    })
}

/// The Skia side of a portable [Image].
pub struct SkiaImage {
    image: skia_safe::Image,
    /// The offscreen surface the image is a snapshot of (kept for reuse).
    surface: Option<skia_safe::Surface>,
    _live: Option<Live>,
}

impl SkiaImage {
    /// The Skia image, for a host that draws with Skia itself.
    pub fn image(&self) -> &skia_safe::Image {
        &self.image
    }

    /// True when the pixels live in GPU memory.
    pub fn is_texture_backed(&self) -> bool {
        self.image.is_texture_backed()
    }
}

/// Counts one live offscreen surface while it exists.
struct Live(Rc<Cell<usize>>);

impl Live {
    fn new(count: &Rc<Cell<usize>>) -> Live {
        count.set(count.get() + 1);
        Live(count.clone())
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

/// Offscreen counters for instrumentation and tests.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OffscreenStats {
    /// Offscreen renders, of a view or a drawing closure.
    pub renders: u64,
    /// Surfaces allocated.
    pub surfaces_created: u64,
    /// Renders that drew into a recycled surface.
    pub surfaces_reused: u64,
    /// Offscreen surfaces alive now (held by images).
    pub live_surfaces: usize,
}

/// Offscreen bookkeeping shared by every [SkiaOffscreen] a host lends.
#[derive(Debug, Default)]
pub struct OffscreenPool {
    renders: u64,
    created: u64,
    reused: u64,
    live: Rc<Cell<usize>>,
}

impl OffscreenPool {
    /// An empty pool.
    pub fn new() -> Self {
        Self::default()
    }

    /// The counters so far.
    pub fn stats(&self) -> OffscreenStats {
        OffscreenStats {
            renders: self.renders,
            surfaces_created: self.created,
            surfaces_reused: self.reused,
            live_surfaces: self.live.get(),
        }
    }

    /// Lend an [Offscreen] that renders into CPU raster surfaces.
    pub fn raster<'a>(&'a mut self, fonts: &'a FontBook) -> SkiaOffscreen<'a> {
        SkiaOffscreen {
            pool: self,
            fonts,
            #[cfg(any(feature = "gl", windows, target_os = "linux"))]
            context: None,
        }
    }
}

/// An [Offscreen] lent for one refresh: CPU raster, or (feature `gl`) GPU
/// render targets of a GL context.
pub struct SkiaOffscreen<'a> {
    pool: &'a mut OffscreenPool,
    fonts: &'a FontBook,
    #[cfg(any(feature = "gl", windows, target_os = "linux"))]
    context: Option<&'a mut skia_safe::gpu::DirectContext>,
}

impl<'a> SkiaOffscreen<'a> {
    #[cfg(any(feature = "gl", windows, target_os = "linux"))]
    pub(crate) fn gl(
        pool: &'a mut OffscreenPool,
        fonts: &'a FontBook,
        context: &'a mut skia_safe::gpu::DirectContext,
    ) -> Self {
        SkiaOffscreen {
            pool,
            fonts,
            context: Some(context),
        }
    }

    fn gpu(&self) -> bool {
        #[cfg(any(feature = "gl", windows, target_os = "linux"))]
        {
            self.context.is_some()
        }
        #[cfg(not(any(feature = "gl", windows, target_os = "linux")))]
        {
            false
        }
    }

    fn allocate(&mut self, w: i32, h: i32) -> Option<skia_safe::Surface> {
        #[cfg(any(feature = "gl", windows, target_os = "linux"))]
        if let Some(context) = self.context.as_deref_mut() {
            use skia_safe::gpu;
            let info = ImageInfo::new_n32_premul((w, h), None);
            // Top-left origin like a raster surface; mipmapped so a
            // thumbnail of the cache samples cleanly.
            return gpu::surfaces::render_target(
                context,
                gpu::Budgeted::Yes,
                &info,
                None,
                gpu::SurfaceOrigin::TopLeft,
                None,
                true,
                false,
            );
        }
        surfaces::raster_n32_premul((w, h))
    }
}

impl Offscreen for SkiaOffscreen<'_> {
    fn render(
        &mut self,
        view: &dyn View,
        width: f64,
        height: f64,
        scale: f64,
        recycle: Option<Image>,
    ) -> Result<Image, OffscreenError> {
        self.paint(width, height, scale, recycle, &mut |p| view.render(p))
    }

    fn paint(
        &mut self,
        width: f64,
        height: f64,
        scale: f64,
        recycle: Option<Image>,
        draw: &mut dyn FnMut(&mut dyn Painter),
    ) -> Result<Image, OffscreenError> {
        let (w, h) = pixel_size(width, height, scale)?;
        let gpu = self.gpu();
        let reusable = recycle
            .filter(|i| i.pixel_size() == (w, h))
            .and_then(|i| i.into_backend::<SkiaImage>().ok())
            .filter(|b| b.surface.is_some() && b.image.is_texture_backed() == gpu);
        let (mut surface, live) = match reusable {
            Some(SkiaImage {
                image,
                surface: Some(surface),
                _live,
            }) => {
                // Drop the snapshot first: the surface is then the only
                // owner of its pixels and draws in place.
                drop(image);
                self.pool.reused += 1;
                (surface, _live)
            }
            _ => {
                let surface = self
                    .allocate(w as i32, h as i32)
                    .ok_or_else(|| OffscreenError::Unavailable(format!("{w} x {h} px surface")))?;
                self.pool.created += 1;
                (surface, Some(Live::new(&self.pool.live)))
            }
        };
        surface.canvas().clear(Color::TRANSPARENT);
        let mut errors = Vec::new();
        {
            let mut painter = SkiaPainter::new(surface.canvas(), self.fonts, &mut errors, scale);
            draw(&mut painter);
        }
        self.pool.renders += 1;
        if !errors.is_empty() {
            return Err(OffscreenError::Paint(
                errors.iter().map(|e| e.to_string()).collect(),
            ));
        }
        let image = surface.image_snapshot();
        Ok(Image::new(
            w,
            h,
            scale,
            SkiaImage {
                image,
                surface: Some(surface),
                _live: live,
            },
        ))
    }
}
