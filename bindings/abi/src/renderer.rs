//! Owner-thread adapter. Backend failure leaves the portable destination intact.
use super::with;
use stavro_drawing::{Batch, Composite};
use std::ffi::CString;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
#[path = "desktop.rs"]
mod platform;
#[cfg(all(target_arch = "wasm32", feature = "browser"))]
#[path = "browser.rs"]
mod platform;
#[cfg(any(
    target_os = "android",
    target_os = "ios",
    all(target_arch = "wasm32", not(feature = "browser"))
))]
mod platform {
    use super::*;
    pub struct Device;
    impl Device {
        pub fn open(_: u32) -> Option<(Self, String, i32)> {
            None
        }
        pub fn draw(
            &mut self,
            _: (usize, usize),
            _: &[u8],
            _: [f32; 4],
            _: &[Batch],
        ) -> Option<Vec<u8>> {
            None
        }
    }
}
#[derive(Default)]
pub(super) struct Renderer {
    device: Option<platform::Device>,
    name: Option<CString>,
    kind: i32,
    pub active: i32,
}
impl Renderer {
    fn select(&mut self, mode: u32) -> i32 {
        if mode > 3 {
            return -2;
        }
        *self = Self::default();
        if mode == 0 {
            return 0;
        }
        let Some((device, name, kind)) = platform::Device::open(mode) else {
            return 0;
        };
        self.name = CString::new(
            name.chars()
                .filter(|c| c.is_ascii_graphic() || *c == ' ')
                .take(160)
                .collect::<String>(),
        )
        .ok();
        if mode == 1 && kind != 1 {
            return 0;
        }
        self.device = Some(device);
        self.kind = kind;
        kind
    }
}
impl Composite for Renderer {
    fn enabled(&self) -> bool {
        self.device.is_some()
    }
    fn compose(
        &mut self,
        size: (usize, usize),
        pixels: &[u8],
        clip: [f32; 4],
        jobs: &[Batch],
    ) -> Option<Vec<u8>> {
        if size.0 > 4096 || size.1 > 4096 || size.0 * size.1 > 4_194_304 {
            return None;
        }
        let result = self.device.as_mut()?.draw(size, pixels, clip, jobs);
        if result.is_some() {
            self.active = self.kind
        } else {
            self.device = None;
            self.kind = 0;
            self.active = 0
        }
        result
    }
}
#[no_mangle]
pub extern "C" fn sg_renderer(id: u32, mode: u32) -> i32 {
    with(id, -1, |c| {
        if c.pass.is_some() {
            -2
        } else {
            c.renderer.select(mode)
        }
    })
}
#[no_mangle]
pub extern "C" fn sg_acceleration(id: u32) -> i32 {
    with(id, -1, |c| c.renderer.active)
}
#[no_mangle]
pub extern "C" fn sg_adapter(id: u32) -> *const u8 {
    with(id, std::ptr::null(), |c| {
        c.renderer
            .name
            .as_ref()
            .map_or(c"CPU".as_ptr(), |s| s.as_ptr())
            .cast()
    })
}
#[test]
fn renderer_lifecycle() {
    use super::*;
    let id = sg_create(1);
    assert_eq!(sg_renderer(id, 4), -2);
    assert_eq!(sg_acceleration(id), 0);
    assert_eq!(sg_renderer(id, 3), 3);
    let ops = [
        [30, 1, 2, 2, 0, 0, 0, 0],
        [0xff0088ff, 0xff0088ff, 0xff0088ff, 0xff0088ff, 0, 0, 0, 0],
        [33, 1, 0, 0, 8, 8, 255, 0],
    ];
    with(id, (), |c| {
        assert_eq!(render_ops(c, &ops, 8, 8, 0), 0);
        assert_eq!(c.output, [255, 0, 136, 255].repeat(64));
    });
    assert_eq!(sg_acceleration(id), 3);
    assert_eq!(sg_renderer(id, 0), 0);
    assert_eq!(sg_acceleration(id), 0);
    assert_eq!(sg_destroy(id), 0);
    assert_eq!(sg_renderer(id, 0), -1);
    assert!(sg_adapter(id).is_null());
}
