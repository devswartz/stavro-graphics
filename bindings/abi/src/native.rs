//! Only platform hosts can borrow a native destination. No graphics object or
//! function pointer enters the portable crate. All calls stay on the owner thread.
use super::{backend::Device, valid, with, Size, Target};
use raw_window_handle as raw;
use std::{
    collections::HashMap,
    ffi::{c_char, CString},
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use wgpu as w;

// Trace only in the dedicated Windows probe. The host redirects stderr.
// Ignore diagnostic I/O errors so tracing cannot unwind across the ABI.
macro_rules! trace {
    ($($arg:tt)*) => {{
        diagnostic!($($arg)*);
        #[cfg(all(target_os="windows",feature="dx12-trace"))]
        {
            use std::io::Write;
            let _=writeln!(std::io::stderr(), "[SDK] {}", format_args!($($arg)*));
        }
    }};
}
#[path = "mesh_gpu.rs"]
mod mesh_gpu;
#[cfg(all(feature = "gpu-overlay", not(target_arch = "wasm32")))]
#[path = "overlay.rs"]
mod overlay;

#[cfg(target_os = "windows")]
const API: (u32, w::Backends) = (4, w::Backends::DX12);
#[cfg(target_os = "macos")]
const API: (u32, w::Backends) = (5, w::Backends::METAL);
#[cfg(target_os = "linux")]
const API: (u32, w::Backends) = (6, w::Backends::VULKAN);

#[cfg(target_os = "ios")]
const API: (u32, w::Backends) = (7, w::Backends::METAL);
#[cfg(target_os = "android")]
const API: (u32, w::Backends) = (8, w::Backends::VULKAN);

pub fn guard<T: Default>(f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        trace!("panic caught at native boundary");
        T::default()
    })
}
fn handles(display: usize, window: usize) -> Option<w::SurfaceTargetUnsafe> {
    if window == 0 {
        return None;
    }
    #[cfg(not(target_os = "linux"))]
    if display != 0 {
        return None;
    }
    #[cfg(target_os = "windows")]
    let (d, h) = (
        raw::WindowsDisplayHandle::new().into(),
        raw::Win32WindowHandle::new(std::num::NonZeroIsize::new(window as isize)?).into(),
    );
    #[cfg(target_os = "macos")]
    let (d, h) = (
        raw::AppKitDisplayHandle::new().into(),
        raw::AppKitWindowHandle::new(std::ptr::NonNull::new(window as *mut _)?).into(),
    );
    #[cfg(target_os = "linux")]
    let (d, h) = (
        raw::XlibDisplayHandle::new(Some(std::ptr::NonNull::new(display as *mut _)?), 0).into(),
        raw::XlibWindowHandle::new(window as _).into(),
    );
    #[cfg(target_os = "ios")]
    let (d, h) = (
        raw::UiKitDisplayHandle::new().into(),
        raw::UiKitWindowHandle::new(std::ptr::NonNull::new(window as *mut _)?).into(),
    );
    #[cfg(target_os = "android")]
    let (d, h) = (
        raw::AndroidDisplayHandle::new().into(),
        raw::AndroidNdkWindowHandle::new(std::ptr::NonNull::new(window as *mut _)?).into(),
    );
    Some(w::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: d,
        raw_window_handle: h,
    })
}

/// # Safety
/// A trusted native host must supply a live window on its UI thread and keep it
/// and its display alive, exclusively attached, until detach or context teardown.
#[no_mangle]
pub unsafe extern "C" fn sg_native_target(
    id: u32,
    mode: u32,
    width: u32,
    height: u32,
    display: usize,
    window: usize,
) -> i32 {
    with(id, -1, |c| {
        if mode != API.0 || !valid(width, height) || c.pass.is_some() {
            return -2;
        }
        let Some(raw) = handles(display, window) else {
            return -2;
        };
        c.target = None;
        let Some(g) = guard(|| Gpu::open(raw, width, height)) else {
            return -5;
        };
        c.target = Some(Target::new(
            Device::Native(Box::new(g)),
            mode,
            width,
            height,
        ));
        0
    })
}
#[no_mangle]
pub extern "C" fn sg_native_present(id: u32) -> i32 {
    with(id, -1, |c| {
        let Some(t) = &mut c.target else { return -2 };
        if !t.drawn || c.pass.is_some() {
            return -2;
        }
        let Device::Native(g) = &mut t.device else {
            return -2;
        };
        t.drawn = false;
        if !guard(|| g.present()) {
            c.target = None;
            return -5;
        }
        0
    })
}
#[no_mangle]
pub extern "C" fn sg_native_adapter(id: u32) -> *const c_char {
    with(id, std::ptr::null(), |c| {
        match c.target.as_ref().map(|t| &t.device) {
            Some(Device::Native(g)) => g.name.as_ptr(),
            _ => std::ptr::null(),
        }
    })
}
#[no_mangle]
pub extern "C" fn sg_native_kind(id: u32) -> u32 {
    with(id, 0, |c| match c.target.as_ref().map(|t| &t.device) {
        Some(Device::Native(g)) => g.kind,
        _ => 0,
    })
}

pub struct Gpu {
    // Release any unpresented frame before the swap chain.
    frame: Option<w::SurfaceTexture>,
    layers: HashMap<u32, (w::Texture, w::BindGroup)>,
    surface: w::Surface<'static>,
    device: w::Device,
    queue: w::Queue,
    config: w::SurfaceConfiguration,
    pipeline: w::RenderPipeline,
    #[cfg(feature = "diagnostics")]
    pub(crate) gpu_ns: Arc<std::sync::atomic::AtomicU32>,
    #[cfg(all(feature = "gpu-overlay", not(target_arch = "wasm32")))]
    pub(crate) overlay: overlay::Overlay,
    mesh_pipeline: Option<w::RenderPipeline>,
    rect: w::Buffer,
    sampler: w::Sampler,
    failed: Arc<AtomicBool>,
    name: CString,
    kind: u32,
}
impl Gpu {
    fn open(raw: w::SurfaceTargetUnsafe, width: u32, height: u32) -> Option<Self> {
        trace!("creating DX12 instance for {width}x{height}");
        let instance = w::Instance::new(&w::InstanceDescriptor {
            backends: API.1,
            ..Default::default()
        });
        trace!("instance created. Enumerating DX12 adapters");
        #[cfg(all(target_os = "windows", feature = "dx12-trace"))]
        for (index, candidate) in instance.enumerate_adapters(API.1).iter().enumerate() {
            trace!("adapter {index}: {:?}", candidate.get_info());
        }
        trace!("creating window surface");
        // SAFETY: sg_native_target's caller owns the exclusive destination through detach.
        let surface = unsafe { instance.create_surface_unsafe(raw) }
            .inspect_err(|_e| trace!("surface creation failed: {_e:?}"))
            .ok()?;
        trace!(
            "surface created. Requesting compatible high-performance adapter, force_fallback=false"
        );
        let adapter = pollster::block_on(instance.request_adapter(&w::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: w::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            trace!("no compatible adapter returned");
            None
        })?;
        let info = adapter.get_info();
        trace!(
            "selected {:?}, max_texture_dimension_2d={}, timestamp_query={}",
            info,
            adapter.limits().max_texture_dimension_2d,
            adapter.features().contains(w::Features::TIMESTAMP_QUERY)
        );
        let name = CString::new(info.name)
            .inspect_err(|_e| trace!("adapter name error: {_e:?}"))
            .ok()?;
        let kind = match info.device_type {
            w::DeviceType::DiscreteGpu => 1,
            w::DeviceType::IntegratedGpu => 2,
            w::DeviceType::VirtualGpu => 3,
            w::DeviceType::Cpu => 4,
            _ => 5,
        };
        let caps = surface.get_capabilities(&adapter);
        trace!(
            "formats={:?} present_modes={:?} usages={:?}",
            caps.formats,
            caps.present_modes,
            caps.usages
        );
        let mut config = surface
            .get_default_config(&adapter, width, height)
            .or_else(|| {
                trace!("no default surface configuration");
                None
            })?;
        config.format = [
            w::TextureFormat::Bgra8Unorm,
            w::TextureFormat::Rgba8Unorm,
            w::TextureFormat::Bgra8UnormSrgb,
            w::TextureFormat::Rgba8UnormSrgb,
        ]
        .into_iter()
        .find(|f| caps.formats.contains(f))
        .or_else(|| {
            trace!("no compatible RGBA/BGRA format");
            None
        })?;
        if caps.usages.contains(w::TextureUsages::COPY_SRC) {
            config.usage |= w::TextureUsages::COPY_SRC;
        }
        let mut desc = w::DeviceDescriptor::default();
        #[cfg(any(feature = "diagnostics", feature = "dx12-trace"))]
        {
            desc.required_features = adapter.features() & w::Features::TIMESTAMP_QUERY;
        }
        desc.required_limits = w::Limits::downlevel_defaults().using_resolution(adapter.limits());
        trace!("requesting device, features={:?}", desc.required_features);
        let (device, queue) = pollster::block_on(adapter.request_device(&desc, None))
            .inspect_err(|_e| trace!("device request failed: {_e:?}"))
            .ok()?;
        trace!("device and queue created");
        let failed = Arc::new(AtomicBool::new(false));
        let err = failed.clone();
        device.on_uncaptured_error(Box::new(move |_e| {
            #[cfg(feature = "dx12-trace")]
            eprintln!("Stavro native target: {_e}");
            diagnostic!("uncaptured device error: {_e}");
            err.store(true, Ordering::Release)
        }));
        let lost = failed.clone();
        device.set_device_lost_callback(move |_reason, _message| {
            trace!("device callback: {_reason:?} {_message}");
            lost.store(true, Ordering::Release)
        });
        trace!("configuring surface: {config:?}");
        surface.configure(&device, &config);
        trace!("configure returned. Creating presentation shader");
        let shader = device.create_shader_module(w::include_wgsl!("native.wgsl"));
        trace!("shader creation returned. Creating presentation pipeline");
        let pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: w::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: w::PrimitiveState {
                topology: w::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(w::FragmentState {
                module: &shader,
                entry_point: Some(if config.format.is_srgb() {
                    "srgb"
                } else {
                    "fragment"
                }),
                targets: &[Some(config.format.into())],
                compilation_options: Default::default(),
            }),
            multiview: None,
            cache: None,
        });
        trace!("pipeline creation returned. Creating sampler and uniform buffer");
        let sampler = device.create_sampler(&w::SamplerDescriptor {
            min_filter: w::FilterMode::Linear,
            mag_filter: w::FilterMode::Linear,
            ..Default::default()
        });
        let rect = device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: 16,
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if failed.load(Ordering::Acquire) {
            trace!("initialization failed after device callback");
            return None;
        }
        trace!(
            "initialization complete. mesh format eligible={}",
            !config.format.is_srgb()
        );
        Some(Self {
            frame: None,
            layers: HashMap::new(),
            surface,
            device,
            queue,
            config,
            pipeline,
            #[cfg(all(feature = "gpu-overlay", not(target_arch = "wasm32")))]
            overlay: Default::default(),
            mesh_pipeline: None,
            #[cfg(feature = "diagnostics")]
            gpu_ns: Arc::new(std::sync::atomic::AtomicU32::new(0)),
            rect,
            sampler,
            failed,
            name,
            kind,
        })
    }
    fn ok(&self) -> bool {
        !self.failed.load(Ordering::Acquire)
    }
    pub fn remove(&mut self, key: u32) -> bool {
        self.ok() && self.layers.remove(&key).is_some()
    }
    pub fn patch(&mut self, key: u32, [x, y, r, b]: [u32; 4], data: &[u8]) -> bool {
        if !self.ok() {
            return false;
        }
        let Some((texture, _)) = self.layers.get(&key) else {
            return false;
        };
        let mut dest = texture.as_image_copy();
        dest.origin = w::Origin3d { x, y, z: 0 };
        self.queue.write_texture(
            dest,
            data,
            w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((r - x) * 4),
                rows_per_image: None,
            },
            w::Extent3d {
                width: r - x,
                height: b - y,
                depth_or_array_layers: 1,
            },
        );
        self.ok()
    }
    pub fn store(&mut self, key: u32, (width, height): Size, data: &[u8]) -> bool {
        if !self.ok() {
            return false;
        }
        let size = w::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&w::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: w::TextureFormat::Rgba8Unorm,
            usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            texture.as_image_copy(),
            data,
            w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            size,
        );
        let view = texture.create_view(&Default::default());
        let group = self.device.create_bind_group(&w::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry {
                    binding: 0,
                    resource: w::BindingResource::TextureView(&view),
                },
                w::BindGroupEntry {
                    binding: 1,
                    resource: w::BindingResource::Sampler(&self.sampler),
                },
                w::BindGroupEntry {
                    binding: 2,
                    resource: self.rect.as_entire_binding(),
                },
            ],
        });
        self.layers.insert(key, (texture, group));
        self.ok()
    }
    pub fn draw(&mut self, key: u32, [x, y, wid, hei]: [f32; 4], clear: bool) -> bool {
        if !self.ok() {
            return false;
        }
        let Some((_, group)) = self.layers.get(&key) else {
            return false;
        };
        if self.frame.is_none() {
            self.frame = self
                .surface
                .get_current_texture()
                .inspect_err(|_e| trace!("acquire failed: {_e:?}"))
                .ok()
        }
        let Some(frame) = &self.frame else {
            return false;
        };
        let view = frame.texture.create_view(&Default::default());
        let (w, h) = (self.config.width as f32, self.config.height as f32);
        let mut bytes = [0; 16];
        for (chunk, v) in bytes
            .chunks_exact_mut(4)
            .zip([x / w, y / h, wid / w, hei / h])
        {
            chunk.copy_from_slice(&v.to_le_bytes());
        }
        self.queue.write_buffer(&self.rect, 0, &bytes);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: w::Operations {
                        load: if clear {
                            w::LoadOp::Clear(w::Color::WHITE)
                        } else {
                            w::LoadOp::Load
                        },
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..4, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.ok()
    }
    fn present(&mut self) -> bool {
        let Some(frame) = self.frame.take() else {
            return false;
        };
        if !self.ok() {
            return false;
        }
        trace!("present requested");
        frame.present();
        trace!("present returned");
        self.device.poll(w::Maintain::Poll);
        self.ok()
    }
    pub fn capture(&mut self, out: &mut [u8]) -> bool {
        let Some(frame) = &self.frame else {
            return false;
        };
        if !self.ok() || !self.config.usage.contains(w::TextureUsages::COPY_SRC) {
            return false;
        }
        let row = self.config.width * 4;
        let stride = row.div_ceil(256) * 256;
        let buffer = self.device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: (stride * self.config.height) as u64,
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            frame.texture.as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            frame.texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        let slice = buffer.slice(..);
        slice.map_async(w::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(w::Maintain::Wait);
        if !matches!(rx.try_recv(), Ok(Ok(()))) {
            return false;
        }
        let data = slice.get_mapped_range();
        for (dst, src) in out
            .chunks_exact_mut(row as usize)
            .zip(data.chunks_exact(stride as usize))
        {
            dst.copy_from_slice(&src[..row as usize]);
        }
        drop(data);
        buffer.unmap();
        if matches!(
            self.config.format,
            w::TextureFormat::Bgra8Unorm | w::TextureFormat::Bgra8UnormSrgb
        ) {
            for p in out.chunks_exact_mut(4) {
                p.swap(0, 2)
            }
        }
        self.ok()
    }
}
#[test]
fn reject_invalid_native_destination() {
    let id = crate::sg_create(1);
    assert_eq!(unsafe { sg_native_target(id, API.0, 16, 16, 0, 0) }, -2);
    assert_eq!(unsafe { sg_native_target(id, 99, 16, 16, 0, 0) }, -2);
    assert_eq!(sg_native_present(id), -2);
    assert_eq!(sg_native_kind(id), 0);
    assert!(sg_native_adapter(id).is_null());
    assert_eq!(crate::sg_destroy(id), 0);
    assert_eq!(sg_native_present(id), -1);
}
