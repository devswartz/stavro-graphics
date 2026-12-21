//! Bounded retained opaque layers per context. No implicit readback or swap.
use super::with;
#[path = "update.rs"]
pub(crate) mod update;
type Size = (u32, u32);
const COUNT: usize = if cfg!(feature = "diagnostics") {
    22
} else {
    17
};
pub(crate) struct Target {
    device: backend::Device,
    size: Size,
    layers: Vec<(u32, Size)>,
    drawn: bool,
    stats: [u32; COUNT],
    scene: Option<Vec<super::Command>>,
    sources: Vec<std::rc::Weak<stavro_drawing::Texture>>,
    mirror: Option<update::Mirror>,
}
const LIMIT: u32 = 64 * 1024 * 1024;
const CAP: usize = 8;
impl Target {
    fn new(device: backend::Device, mode: u32, w: u32, h: u32) -> Self {
        Self {
            device,
            size: (w, h),
            layers: Vec::new(),
            drawn: false,
            stats: {
                let mut stats = [0; COUNT];
                stats[0] = mode;
                stats[10] = LIMIT;
                stats
            },
            scene: None,
            sources: vec![],
            mirror: None,
        }
    }

    // Oldest first. A short ordered list makes eviction deterministic even on Wasm.
    fn index(&self, key: u32) -> Option<usize> {
        self.layers.iter().position(|e| e.0 == key)
    }
    fn remove(&mut self, index: usize, counter: usize) -> bool {
        self.scene = None;
        let (key, (w, h)) = self.layers.remove(index);
        if self.mirror.as_ref().is_some_and(|m| m.key == key) {
            self.mirror = None
        }
        self.stats[6] -= w * h * 4;
        self.stats[7] -= 1;
        self.stats[counter] = self.stats[counter].saturating_add(1);
        self.drawn = false;
        self.device.remove(key)
    }
    fn trim(&mut self, incoming: u32) -> bool {
        while self.stats[6] + incoming > self.stats[10]
            || (incoming > 0 && self.layers.len() >= CAP)
        {
            if !self.remove(0, 8) {
                return false;
            }
        }
        true
    }
}
#[no_mangle]
pub extern "C" fn sg_surface_budget(id: u32, bytes: u32) -> i32 {
    with(id, -1, |c| {
        let Some(t) = &mut c.target else { return -2 };
        if c.pass.is_some() || !(4..=LIMIT).contains(&bytes) {
            return -2;
        }
        t.stats[10] = bytes;
        if !t.trim(0) {
            c.target = None;
            return -5;
        }
        0
    })
}
#[no_mangle]
pub extern "C" fn sg_surface_forget(id: u32, key: u32) -> i32 {
    with(id, -1, |c| {
        let Some(t) = &mut c.target else { return -2 };
        if c.pass.is_some() {
            return -2;
        }
        let Some(i) = t.index(key) else { return -2 };
        if !t.remove(i, 9) {
            c.target = None;
            return -5;
        }
        0
    })
}
fn valid(w: u32, h: u32) -> bool {
    (1..=8192).contains(&w) && (1..=8192).contains(&h) && w * h <= 16777216
}

#[no_mangle]
pub extern "C" fn sg_surface_target(id: u32, mode: u32, w: u32, h: u32) -> i32 {
    with(id, -1, |c| {
        if c.pass.is_some() {
            return -2;
        }
        if mode == 0 {
            c.target = None;
            return 0;
        }
        if !valid(w, h) || !matches!(mode, 2 | 3) {
            return -2;
        }
        c.target = None;
        let Some(device) = backend::Device::open(mode, (w, h)) else {
            return -5;
        };
        c.target = Some(Target::new(device, mode, w, h));
        0
    })
}
#[no_mangle]
pub extern "C" fn sg_surface_store(id: u32) -> i32 {
    sg_surface_put(id, 0)
}
#[no_mangle]
pub extern "C" fn sg_surface_put(id: u32, key: u32) -> i32 {
    with(id, -1, |c| {
        let (Some(t), Some((w, h)), None) = (&mut c.target, c.rgba, &c.pass) else {
            return -2;
        };
        if !valid(w, h)
            || w * h * 4 > t.stats[10]
            || c.output.len() != (w * h * 4) as usize
            || c.output.chunks_exact(4).any(|p| p[3] != 255)
        {
            return -2;
        }
        if let Some(i) = t.index(key) {
            if !t.remove(i, 4) {
                c.target = None;
                return -5;
            }
        }
        if !t.trim(w * h * 4) || !t.device.store(key, (w, h), &c.output) {
            c.target = None;
            return -5;
        }
        t.layers.push((key, (w, h)));
        t.stats[6] += w * h * 4;
        t.stats[7] += 1;
        t.stats[1] = t.stats[1].saturating_add(1);
        t.stats[5] = t.stats[5].saturating_add(w * h * 4);
        t.drawn = false;
        0
    })
}
#[no_mangle]
pub extern "C" fn sg_surface_draw(id: u32, x: i32, y: i32, w: u32, h: u32) -> i32 {
    sg_surface_blit(id, 0, x, y, w, h, 1)
}
#[no_mangle]
pub extern "C" fn sg_surface_blit(
    id: u32,
    key: u32,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    clear: u32,
) -> i32 {
    with(id, -1, |c| {
        let Some(t) = &mut c.target else { return -2 };
        let Some(index) = t.index(key) else { return -2 };
        if c.pass.is_some()
            || clear > 1
            || (clear == 0 && !t.drawn)
            || x.unsigned_abs() > 32768
            || y.unsigned_abs() > 32768
            || !(1..=32768).contains(&w)
            || !(1..=32768).contains(&h)
        {
            return -2;
        }
        t.invalidate_scene();
        let entry = t.layers.remove(index);
        t.layers.push(entry);
        if !t.device.draw(key, entry.1, x, y, w, h, clear) {
            c.target = None;
            return -5;
        }
        #[cfg(all(feature = "gpu-overlay", not(target_arch = "wasm32")))]
        if let backend::Device::Native(g) = &mut t.device {
            if !native::guard(|| g.outlines()) {
                c.target = None;
                return -5;
            }
        }
        t.stats[2] = t.stats[2].saturating_add(1);
        t.drawn = true;
        0
    })
}
// Borrow the SDK-owned raster allocation. Never map or read back GL targets.
#[cfg(not(target_arch = "wasm32"))]
#[no_mangle]
pub extern "C" fn sg_surface_pixels(id: u32) -> *const u8 {
    with(id, std::ptr::null(), |c| {
        let Some(t) = &mut c.target else {
            return std::ptr::null();
        };
        if !t.drawn || c.pass.is_some() || t.stats[0] != 3 {
            return std::ptr::null();
        }
        t.device.pixels(t.size.0)
    })
}
#[no_mangle]
pub extern "C" fn sg_surface_capture(id: u32) -> i32 {
    with(id, -1, |c| {
        let Some(t) = &mut c.target else { return -2 };
        if !t.drawn || c.pass.is_some() {
            return -2;
        }
        let (w, h) = t.size;
        c.rgba = None;
        c.output.resize((w * h * 4) as usize, 0);
        if !t.device.capture(t.size, &mut c.output) {
            c.output.clear();
            c.target = None;
            return -5;
        }
        t.stats[3] = t.stats[3].saturating_add(1);
        0
    })
}
#[no_mangle]
pub extern "C" fn sg_surface_stat(id: u32, key: u32) -> u32 {
    with(id, 0, |c| {
        c.target
            .as_ref()
            .and_then(|t| t.stats.get(key as usize))
            .copied()
            .unwrap_or_default()
    })
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "native.rs"]
mod native;
#[cfg(not(target_arch = "wasm32"))]
mod backend {
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    use super::legacy;
    use super::{native, Size};
    pub enum Device {
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        Legacy(legacy::Device),
        Native(Box<native::Gpu>),
    }
    impl Device {
        pub fn can_patch(&self) -> bool {
            matches!(self, Self::Native(_))
        }
        pub fn patch(&mut self, key: u32, r: [u32; 4], data: &[u8]) -> bool {
            match self {
                Self::Native(g) => native::guard(|| g.patch(key, r, data)),
                _ => false,
            }
        }
        pub fn open(mode: u32, size: Size) -> Option<Self> {
            #[cfg(any(target_os = "ios", target_os = "android"))]
            {
                let _ = (mode, size);
                None
            }
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            {
                legacy::Device::open(mode, size).map(Self::Legacy)
            }
        }
        pub fn remove(&mut self, key: u32) -> bool {
            match self {
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                Self::Legacy(d) => d.remove(key),
                Self::Native(d) => d.remove(key),
            }
        }
        pub fn pixels(&mut self, w: u32) -> *const u8 {
            match self {
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                Self::Legacy(d) => d.pixels(w),
                Self::Native(_) => std::ptr::null(),
            }
        }
        pub fn store(&mut self, key: u32, size: Size, data: &[u8]) -> bool {
            match self {
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                Self::Legacy(d) => d.store(key, size, data),
                Self::Native(d) => native::guard(|| d.store(key, size, data)),
            }
        }
        pub fn draw(
            &mut self,
            key: u32,
            size: Size,
            x: i32,
            y: i32,
            w: u32,
            h: u32,
            clear: u32,
        ) -> bool {
            match self {
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                Self::Legacy(d) => d.draw(key, size, x, y, w, h, clear),
                Self::Native(d) => native::guard(|| {
                    d.draw(key, [x as f32, y as f32, w as f32, h as f32], clear == 1)
                }),
            }
        }
        pub fn capture(&mut self, size: Size, out: &mut [u8]) -> bool {
            match self {
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                Self::Legacy(d) => d.capture(size, out),
                Self::Native(d) => native::guard(|| d.capture(out)),
            }
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod legacy {
    use super::Size;
    use skia_safe::{
        gpu, images, surfaces, AlphaType, Color, ColorType, Data, FilterMode, Image, ImageInfo,
        Paint, Rect, Surface,
    };
    use std::ffi::c_void;
    extern "C" {
        fn stavro_current() -> *mut c_void;
    }
    pub struct Device {
        frames: std::collections::HashMap<u32, Image>,
        dest: Surface,
        gpu: Option<gpu::DirectContext>,
        owner: *mut c_void,
    }
    fn info((w, h): Size) -> ImageInfo {
        ImageInfo::new(
            (w as i32, h as i32),
            ColorType::RGBA8888,
            AlphaType::Premul,
            None,
        )
    }
    impl Drop for Device {
        fn drop(&mut self) {
            if let Some(g) = &mut self.gpu {
                if self.owner != unsafe { stavro_current() } {
                    g.abandon();
                }
            }
        }
    }
    impl Device {
        pub fn open(mode: u32, size: Size) -> Option<Self> {
            if mode == 3 {
                return Some(Self {
                    frames: Default::default(),
                    dest: surfaces::raster(&info(size), None, None)?,
                    gpu: None,
                    owner: std::ptr::null_mut(),
                });
            }
            let owner = unsafe { stavro_current() };
            if owner.is_null() {
                return None;
            }
            let mut g = gpu::direct_contexts::make_gl(gpu::gl::Interface::new_native()?, None)?;
            g.set_resource_cache_limit(super::LIMIT as usize);
            let fb = gpu::gl::FramebufferInfo {
                fboid: 0,
                format: gpu::gl::Format::RGBA8.into(),
                ..Default::default()
            };
            let rt = gpu::backend_render_targets::make_gl((size.0 as i32, size.1 as i32), 0, 8, fb);
            let dest = gpu::surfaces::wrap_backend_render_target(
                &mut g,
                &rt,
                gpu::SurfaceOrigin::BottomLeft,
                ColorType::RGBA8888,
                None,
                None,
            )?;
            Some(Self {
                frames: Default::default(),
                dest,
                gpu: Some(g),
                owner,
            })
        }
        fn ready(&mut self) -> bool {
            match &mut self.gpu {
                None => true,
                Some(g) => self.owner == unsafe { stavro_current() } && !g.is_device_lost(),
            }
        }
        pub fn remove(&mut self, key: u32) -> bool {
            self.ready() && self.frames.remove(&key).is_some()
        }
        pub fn store(&mut self, key: u32, size: Size, data: &[u8]) -> bool {
            if !self.ready() {
                return false;
            }
            let Some(img) =
                images::raster_from_data(&info(size), Data::new_copy(data), size.0 as usize * 4)
            else {
                return false;
            };
            let frame = match &mut self.gpu {
                Some(g) => {
                    gpu::images::texture_from_image(g, &img, gpu::Mipmapped::No, gpu::Budgeted::Yes)
                }
                None => Some(img),
            };
            let Some(image) = frame else { return false };
            self.frames.insert(key, image);
            true
        }
        pub fn draw(
            &mut self,
            key: u32,
            _: Size,
            x: i32,
            y: i32,
            w: u32,
            h: u32,
            clear: u32,
        ) -> bool {
            if !self.ready() {
                return false;
            }
            let Some(img) = self.frames.get(&key) else {
                return false;
            };
            let canvas = self.dest.canvas();
            if clear == 1 {
                canvas.clear(Color::WHITE);
            }
            canvas.draw_image_rect_with_sampling_options(
                img,
                None,
                Rect::from_xywh(x as f32, y as f32, w as f32, h as f32),
                FilterMode::Linear,
                &Paint::default(),
            );
            if let Some(g) = &mut self.gpu {
                g.flush_and_submit();
            }
            self.ready()
        }
        pub fn pixels(&mut self, width: u32) -> *const u8 {
            if self.gpu.is_some() {
                return std::ptr::null();
            }
            self.dest
                .peek_pixels()
                .filter(|p| p.row_bytes() == width as usize * 4)
                .map_or(std::ptr::null(), |p| p.addr().cast::<u8>())
        }
        pub fn capture(&mut self, size: Size, out: &mut [u8]) -> bool {
            self.ready()
                && self
                    .dest
                    .read_pixels(&info(size), out, size.0 as usize * 4, (0, 0))
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod backend {
    use super::Size;
    #[cfg(feature = "browser")]
    #[link(wasm_import_module = "compositor")]
    extern "C" {
        fn surface_patch(key: u32, x: u32, y: u32, w: u32, h: u32, p: *const u8) -> i32;
        fn surface_open(w: u32, h: u32) -> i32;
        fn surface_remove(key: u32) -> i32;
        fn surface_store(key: u32, w: u32, h: u32, p: *const u8) -> i32;
        fn surface_draw(
            key: u32,
            sw: u32,
            sh: u32,
            x: i32,
            y: i32,
            w: u32,
            h: u32,
            clear: u32,
        ) -> i32;
        fn surface_capture(p: *mut u8) -> i32;
        fn surface_close();
    }
    pub struct Device;
    #[cfg(feature = "browser")]
    impl Drop for Device {
        fn drop(&mut self) {
            unsafe { surface_close() }
        }
    }
    #[allow(unused_variables)]
    impl Device {
        pub fn can_patch(&self) -> bool {
            true
        }
        pub fn patch(&mut self, key: u32, [x, y, r, b]: [u32; 4], data: &[u8]) -> bool {
            #[cfg(feature = "browser")]
            return unsafe { surface_patch(key, x, y, r - x, b - y, data.as_ptr()) == 1 };
            #[cfg(not(feature = "browser"))]
            false
        }
        pub fn open(mode: u32, s: Size) -> Option<Self> {
            #[cfg(feature = "browser")]
            if mode == 2 && unsafe { surface_open(s.0, s.1) } == 1 {
                return Some(Self);
            }
            None
        }
        pub fn remove(&mut self, key: u32) -> bool {
            #[cfg(feature = "browser")]
            return unsafe { surface_remove(key) == 1 };
            #[cfg(not(feature = "browser"))]
            false
        }
        pub fn store(&mut self, key: u32, s: Size, data: &[u8]) -> bool {
            #[cfg(feature = "browser")]
            return unsafe { surface_store(key, s.0, s.1, data.as_ptr()) == 1 };
            #[cfg(not(feature = "browser"))]
            false
        }
        pub fn draw(
            &mut self,
            key: u32,
            s: Size,
            x: i32,
            y: i32,
            w: u32,
            h: u32,
            clear: u32,
        ) -> bool {
            #[cfg(feature = "browser")]
            return unsafe { surface_draw(key, s.0, s.1, x, y, w, h, clear) == 1 };
            #[cfg(not(feature = "browser"))]
            false
        }
        pub fn capture(&mut self, _: Size, out: &mut [u8]) -> bool {
            #[cfg(feature = "browser")]
            return unsafe { surface_capture(out.as_mut_ptr()) == 1 };
            #[cfg(not(feature = "browser"))]
            false
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn retained_frame() {
    use super::*;
    let id = sg_create(1);
    assert_eq!(sg_surface_target(id, 3, 0, 4), -2);
    assert_eq!(sg_surface_target(id, 3, 4, 4), 0);
    assert!(sg_surface_pixels(id).is_null());
    assert_eq!(sg_surface_draw(id, 0, 0, 4, 4), -2);
    assert_eq!(sg_begin(id, 2, 2), 0);
    assert_eq!(sg_rect(id, 0., 0., 2., 2., 0xff0000ff), 0);
    assert_eq!(sg_finish(id, 0), 0);
    for _ in 0..2 {
        assert_eq!(sg_surface_store(id), 0);
    }
    assert_eq!(sg_surface_stat(id, 4), 1);
    assert_eq!(sg_surface_draw(id, i32::MIN, 0, 4, 4), -2);
    assert_eq!(sg_surface_draw(id, 1, 1, 3, 3), 0);
    let ptr = sg_surface_pixels(id);
    assert!(!ptr.is_null());
    // The pointer remains valid on this thread until the next context call.
    let owned = unsafe { std::slice::from_raw_parts(ptr, 64) }.to_vec();
    assert_eq!(sg_surface_stat(id, 3), 0);
    assert_eq!(sg_surface_capture(id), 0);
    with(id, (), |c| {
        assert_eq!(owned, c.output);
        assert_eq!(&c.output[..4], &[255; 4]);
        assert_eq!(&c.output[60..], &[255, 0, 0, 255]);
    });
    assert_eq!(sg_surface_store(id), -2);
    assert_eq!(sg_surface_target(id, 0, 0, 0), 0);
    assert!(sg_surface_pixels(id).is_null());
    assert_eq!(sg_surface_stat(id, 0), 0);
    assert_eq!(sg_destroy(id), 0);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn layer_limits() {
    use super::*;
    let id = sg_create(1);
    assert_eq!(sg_surface_target(id, 3, 2, 2), 0);
    assert_eq!(sg_begin(id, 2, 2), 0);
    assert_eq!(sg_surface_budget(id, 16), -2);
    assert_eq!(sg_rect(id, 0., 0., 2., 2., 0xff0000ff), 0);
    assert_eq!(sg_finish(id, 0), 0);
    for i in 0..8 {
        assert_eq!(sg_surface_put(id, i), 0)
    }
    assert_eq!(sg_surface_draw(id, 0, 0, 2, 2), 0);
    assert_eq!(sg_surface_put(id, 8), 0);
    assert_eq!(sg_surface_forget(id, 1), -2);
    assert_eq!(sg_surface_stat(id, 8), 1);
    assert_eq!(sg_surface_stat(id, 6), 128);
    assert_eq!(sg_surface_budget(id, 0), -2);
    assert_eq!(sg_surface_budget(id, 32), 0);
    assert_eq!(sg_surface_stat(id, 8), 7);
    assert_eq!(sg_surface_blit(id, 8, 0, 0, 2, 2, 0), -2);
    assert_eq!(sg_surface_draw(id, 0, 0, 2, 2), 0);
    assert_eq!(sg_surface_forget(id, 8), 0);
    assert_eq!(sg_surface_stat(id, 9), 1);
    assert_eq!(sg_begin(id, 4, 4), 0);
    assert_eq!(sg_rect(id, 0., 0., 4., 4., 0x0000ffff), 0);
    assert_eq!(sg_finish(id, 0), 0);
    assert_eq!(sg_surface_put(id, 0), -2);
    assert_eq!(sg_surface_stat(id, 6), 16);
    assert_eq!(sg_surface_draw(id, 0, 0, 2, 2), 0);
    assert_eq!(sg_surface_capture(id), 0);
    with(id, (), |c| assert_eq!(c.output, [255, 0, 0, 255].repeat(4)));
    assert_eq!(sg_destroy(id), 0);
}

impl Target {
    #[cfg(all(feature = "gpu-overlay", not(target_arch = "wasm32")))]
    pub(super) fn cpu_regions(&mut self, regions: &[stavro_drawing::damage::Region]) {
        if let backend::Device::Native(g) = &mut self.device {
            g.overlay.cpu(regions);
        }
    }
    pub(super) fn invalidate_scene(&mut self) {
        self.scene = None;
        self.stats[15..].fill(0);
    }
}
#[cfg(not(target_arch = "wasm32"))]
#[path = "retained.rs"]
mod retained;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use retained::retained;
