//! Sole native context boundary. The private device is created, bound, used
//! and destroyed on the SGContext owner thread. No caller pointers cross here.
use skia_safe::{
    gpu, images, surfaces, vertices::VertexMode, AlphaType, BlendMode, Color, ColorType, Data,
    FilterMode, ImageInfo, Paint, Pixmap, Point, Rect, Vertices,
};
use stavro_drawing::{Batch, Texture};
use std::{
    ffi::{c_void, CStr},
    rc::{Rc, Weak},
};
type Handle = *mut c_void;
extern "C" {
    fn stavro_proc(symbol: *const std::ffi::c_char) -> *const c_void;
    fn stavro_device() -> Handle;
    fn stavro_free(h: Handle);
    fn stavro_enter(h: Handle) -> i32;
    fn stavro_leave(h: Handle);
    fn stavro_name() -> *const std::ffi::c_char;
}
struct Current(Handle);
impl Drop for Current {
    fn drop(&mut self) {
        unsafe { stavro_leave(self.0) }
    }
}
pub struct Device {
    raw: Handle,
    gpu: Option<gpu::DirectContext>,
    cache: Vec<(Weak<Texture>, skia_safe::Image)>,
}
impl Drop for Device {
    fn drop(&mut self) {
        if self.raw.is_null() {
            return;
        }
        {
            let current = self.enter();
            if current.is_none() {
                if let Some(g) = &mut self.gpu {
                    g.abandon();
                }
            }
            self.cache.clear();
            self.gpu.take();
        }
        unsafe { stavro_free(self.raw) }
    }
}
fn info((w, h): (usize, usize)) -> ImageInfo {
    ImageInfo::new(
        (w as i32, h as i32),
        ColorType::RGBA8888,
        AlphaType::Premul,
        None,
    )
}
impl Device {
    fn enter(&self) -> Option<Current> {
        // raw belongs to this Device and the guard cannot outlive the surrounding call.
        (unsafe { stavro_enter(self.raw) } != 0).then(|| Current(self.raw))
    }
    pub fn open(mode: u32) -> Option<(Self, String, i32)> {
        let mut d = Self {
            raw: std::ptr::null_mut(),
            gpu: None,
            cache: Vec::new(),
        };
        if mode == 3 {
            return Some((d, "Skia raster".into(), 3));
        }
        d.raw = unsafe { stavro_device() };
        if d.raw.is_null() {
            return None;
        }
        let _scope = d.enter()?;
        // GL_RENDERER is a driver-owned NUL-terminated string while current.
        let p = unsafe { stavro_name() };
        if p.is_null() {
            return None;
        }
        let name = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if lower.contains("gdi generic") {
            return None;
        }
        let known = [
            "nvidia",
            "geforce",
            "radeon",
            "amd ",
            "intel",
            "apple m",
            "apple gpu",
            "quadro",
            "adreno",
        ]
        .iter()
        .any(|x| lower.contains(x));
        let virtualized = [
            "software",
            "llvmpipe",
            "softpipe",
            "swiftshader",
            "basic render",
            "virtual",
            "svga",
            "warp",
            "virgl",
            "zink",
        ]
        .iter()
        .any(|x| lower.contains(x));
        // Names are borrowed C strings during synchronous Skia initialization.
        // The OS loader owns GL entry points for the lifetime of the context.
        let interface = gpu::gl::Interface::new_load_with_cstr(|symbol| unsafe {
            stavro_proc(symbol.as_ptr())
        })?;
        if !interface.validate() {
            return None;
        }
        let mut g = gpu::direct_contexts::make_gl(interface, None)?;
        g.set_resource_cache_limit(32 * 1024 * 1024);
        d.gpu = Some(g);
        Some((d, name, if known && !virtualized { 1 } else { 2 }))
    }
    pub fn draw(
        &mut self,
        size: (usize, usize),
        pixels: &[u8],
        clip: [f32; 4],
        jobs: &[Batch],
    ) -> Option<Vec<u8>> {
        let _scope = if self.raw.is_null() {
            None
        } else {
            Some(self.enter()?)
        };
        let desc = info(size);
        let mut surface = if let Some(g) = &mut self.gpu {
            if g.is_device_lost() {
                return None;
            }
            gpu::surfaces::render_target(
                g,
                gpu::Budgeted::Yes,
                &desc,
                None,
                None,
                None,
                None,
                None,
            )?
        } else {
            surfaces::raster(&desc, None, None)?
        };
        let mut output = pixels.to_vec();
        surface.write_pixels_from_pixmap(&Pixmap::new(&desc, &mut output, size.0 * 4)?, (0, 0));
        let canvas = surface.canvas();
        let [l, t, r, b] = clip.map(|v| (v - 0.5).ceil());
        canvas.clip_rect(Rect::new(l, t, r, b), None, false);
        self.cache.retain(|(k, _)| k.strong_count() > 0);
        for batch in jobs {
            let src = &batch.texture;
            let key = Rc::downgrade(src);
            let image =
                if let Some((_, img)) = self.cache.iter().find(|(k, _)| Weak::ptr_eq(k, &key)) {
                    img.clone()
                } else {
                    let img = images::raster_from_data(
                        &info(src.size()),
                        Data::new_copy(src.pixels()),
                        src.size().0 * 4,
                    )?;
                    if self.cache.len() >= 4 {
                        self.cache.remove(0);
                    }
                    self.cache.push((key, img.clone()));
                    img
                };
            let mut paint = Paint::default();
            paint.set_shader(image.to_shader(None, FilterMode::Linear, None)?);
            let mut pos = Vec::new();
            let mut uv = Vec::new();
            let mut colors = Vec::new();
            for &[x, y, u, v, light, alpha] in &batch.vertices {
                pos.push(Point::new(x, y));
                uv.push(Point::new(u, v));
                let c = light as u8;
                colors.push(Color::from_argb(alpha as u8, c, c, c));
            }
            let vertices = Vertices::new_copy(VertexMode::Triangles, &pos, &uv, &colors, None);
            canvas.draw_vertices(&vertices, BlendMode::Modulate, &paint);
        }
        if !surface.read_pixels(&desc, &mut output, size.0 * 4, (0, 0)) {
            return None;
        }
        if self.gpu.as_mut().is_some_and(|g| g.is_device_lost()) {
            return None;
        }
        Some(output)
    }
}
