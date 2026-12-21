//! The SDK owns every allocation. No caller pointer is dereferenced here.
use stavro_drawing::{Command, Error, Fonts, Layers};
#[cfg(feature = "diagnostics")]
mod diagnostics;
macro_rules! diagnostic {
    ($($arg:tt)*) => {{
        #[cfg(feature="diagnostics")]
        if crate::diagnostics::enabled(){crate::diagnostics::emit(format_args!($($arg)*));}
    }};
}
use std::{
    cell::RefCell,
    collections::HashMap,
    ptr,
    sync::atomic::{AtomicU32, Ordering},
};
mod painter;
mod renderer;
mod surface;
pub use painter::*;
const ABI: u32 = 1;
static NEXT: AtomicU32 = AtomicU32::new(1);
#[derive(Default)]
struct Context {
    pass: Option<painter::Pass>,
    text: stavro_drawing::text::Layout,
    nodes: stavro_drawing::nodes::Nodes,
    tracks: [stavro_drawing::animation::Track; 16],
    viewport: stavro_drawing::viewport::Viewport,
    fonts: Fonts,
    layers: Layers,
    renderer: renderer::Renderer,
    input: Vec<u8>,
    output: Vec<u8>,
    regional: u32,
    rgba: Option<(u32, u32)>,
    target: Option<surface::Target>,
}
thread_local! {static LIVE:RefCell<HashMap<u32,Context>>=RefCell::new(HashMap::new());}
fn with<T>(id: u32, invalid: T, f: impl FnOnce(&mut Context) -> T) -> T {
    LIVE.with(|m| m.borrow_mut().get_mut(&id).map_or(invalid, f))
}
#[no_mangle]
pub extern "C" fn sg_abi() -> u32 {
    ABI
}
#[no_mangle]
pub extern "C" fn sg_version() -> *const u8 {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr()
}
#[no_mangle]
pub extern "C" fn sg_commit() -> *const u8 {
    concat!(env!("SG_REVISION"), "\0").as_ptr()
}
#[no_mangle]
pub extern "C" fn sg_create(abi: u32) -> u32 {
    if abi != ABI {
        return 0;
    }
    let Ok(id) = NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
    else {
        return 0;
    };
    LIVE.with(|m| {
        m.borrow_mut().insert(id, Context::default());
    });
    id
}
#[no_mangle]
pub extern "C" fn sg_destroy(id: u32) -> i32 {
    LIVE.with(|m| {
        if m.borrow_mut().remove(&id).is_some() {
            0
        } else {
            -1
        }
    })
}
#[no_mangle]
pub extern "C" fn sg_input(id: u32, bytes: u32) -> *mut u8 {
    with(id, ptr::null_mut(), |ctx| {
        ctx.input.clear();
        if bytes == 0 || bytes > 32 * 1024 * 1024 {
            return ptr::null_mut();
        }
        ctx.input.resize(bytes as usize, 0);
        ctx.input.as_mut_ptr()
    })
}
#[no_mangle]
pub extern "C" fn sg_font(id: u32) -> u32 {
    with(id, 0, |ctx| ctx.fonts.insert(&ctx.input).unwrap_or(0))
}
#[no_mangle]
pub extern "C" fn sg_advance(id: u32, font: u32, ch: u32, size: u32) -> i32 {
    with(id, -1, |ctx| {
        ctx.fonts.advance(font, ch, size).map_or(-2, |v| v as i32)
    })
}
#[no_mangle]
pub extern "C" fn sg_render(id: u32, width: u32, height: u32, format: u32) -> i32 {
    with(id, -1, |ctx| {
        if !matches!(format, 96 | 97) {
            ctx.regional = 0;
            ctx.rgba = None;
            ctx.output.clear();
        }
        if !matches!(format, 0..=2 | 96 | 97)
            || ctx.input.len() % 32 != 0
            || ctx.input.len() > 8192 * 32
        {
            return -2;
        }
        let ops: Vec<Command> = ctx
            .input
            .chunks_exact(32)
            .map(|chunk| {
                std::array::from_fn(|i| {
                    let j = i * 4;
                    u32::from_le_bytes([chunk[j], chunk[j + 1], chunk[j + 2], chunk[j + 3]])
                })
            })
            .collect();
        render_ops(ctx, &ops, width, height, format)
    })
}
fn render_ops(ctx: &mut Context, ops: &[Command], width: u32, height: u32, format: u32) -> i32 {
    if let Some(t) = ctx.target.as_mut() {
        t.invalidate_scene()
    }
    if matches!(format, 96 | 97) {
        let force = ctx.regional != format || ctx.rgba != Some((width, height));
        ctx.regional = 0;
        ctx.rgba = None;
        ctx.renderer.active = 0;
        if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) || ctx.pass.is_some() {
            ctx.output.clear();
            return -2;
        }
        let regions = ctx.nodes.regions(width, height, format - 95, force);
        let mut pixels = std::mem::take(&mut ctx.output);
        pixels.resize((width * height * 4) as usize, 255);
        #[cfg(feature = "diagnostics")]
        let began = crate::diagnostics::enabled().then(std::time::Instant::now);
        match ctx.layers.repaint(
            ops,
            &ctx.fonts,
            width as usize,
            height as usize,
            pixels,
            &regions,
        ) {
            Ok(bytes) => {
                ctx.output = bytes;
                ctx.rgba = Some((width, height));
                ctx.regional = format;
                diagnostic!(
                    "path=regional-cpu raster_us={} pixels={} regions={} forced={}",
                    began.map_or(0, |v| v.elapsed().as_micros()),
                    regions
                        .iter()
                        .copied()
                        .map(stavro_drawing::damage::area)
                        .sum::<u32>(),
                    regions.len(),
                    force
                );
                #[cfg(all(feature = "gpu-overlay", not(target_arch = "wasm32")))]
                if let Some(t) = ctx.target.as_mut() {
                    t.cpu_regions(&regions);
                }
                ctx.nodes.committed(regions);
                return 0;
            }
            Err(_) => return -2,
        }
    }
    ctx.regional = 0;
    // Keep slot updates transactional if encoding fails.
    let mut staged = ctx.layers.clone();
    ctx.renderer.active = 0;
    let backend: &mut dyn stavro_drawing::Composite = if format == 0 {
        &mut ctx.renderer
    } else {
        &mut ()
    };
    match staged.render_with(
        ops,
        &ctx.fonts,
        width as usize,
        height as usize,
        format == 1,
        backend,
    ) {
        Ok(data) => {
            ctx.output = if format == 2 {
                let Ok(bytes) = encode_png(width, height, &data) else {
                    return -2;
                };
                bytes
            } else {
                data
            };
            ctx.rgba = (format == 0).then_some((width, height));
            ctx.layers = staged;
            0
        }
        Err(Error::Invalid) => -2,
        Err(Error::Font) => -3,
        Err(Error::MissingGlyph) => -4,
    }
}
#[no_mangle]
pub extern "C" fn sg_output(id: u32) -> *const u8 {
    with(id, ptr::null(), |ctx| {
        if ctx.output.is_empty() {
            ptr::null()
        } else {
            ctx.output.as_ptr()
        }
    })
}
#[no_mangle]
pub extern "C" fn sg_length(id: u32) -> u32 {
    with(id, 0, |ctx| ctx.output.len() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifetime() {
        assert_eq!(sg_create(ABI + 1), 0);
        let id = sg_create(ABI);
        assert_ne!(id, 0);
        assert!(sg_input(id, 0).is_null());
        assert!(sg_input(id, u32::MAX).is_null());
        assert!(!sg_input(id, 7).is_null());
        assert_eq!(sg_render(id, 1, 1, 0), -2);
        assert_eq!(sg_font(id), 0);
        assert_eq!(
            std::thread::spawn(move || sg_destroy(id)).join().unwrap(),
            -1
        );
        assert_eq!(sg_destroy(id), 0);
        assert_eq!(sg_destroy(id), -1);
        assert!(sg_output(id).is_null());
        assert_eq!(sg_render(id, 1, 1, 0), -1);
    }
}

#[no_mangle]
pub extern "C" fn sg_animate(
    id: u32,
    channel: u32,
    op: u32,
    ms: u32,
    value: f64,
    duration: u32,
    curve: u32,
) -> f64 {
    with(id, f64::NAN, |ctx| {
        ctx.tracks
            .get_mut(channel as usize)
            .map_or(f64::NAN, |t| t.apply(op, ms, value, duration, curve))
    })
}

#[cfg(test)]
mod animation_contract {
    use super::*;

    #[test]
    fn overlap_settles_once() {
        let id = sg_create(1);
        for ms in [0, 50, 100, 150, 200] {
            assert!(sg_animate(id, 0, 2, ms, 100., 200, 1).is_finite());
        }
        let read = |op, ms| sg_animate(id, 0, op, ms, 0., 0, 0);
        assert_eq!(read(0, 200), 250.);
        assert_eq!(read(0, 400), 500.);
        assert_eq!(read(6, 400), 0.);
        assert_eq!(read(7, 400), 5.);
        assert_eq!(read(7, 401), 0.);
        assert_eq!(read(8, 401), 0.);
        assert_eq!(sg_destroy(id), 0);
        assert!(read(0, 402).is_nan());
    }
}

#[no_mangle]
pub extern "C" fn sg_view(
    id: u32,
    op: u32,
    ms: u32,
    x: f64,
    y: f64,
    k: f64,
    duration: u32,
    curve: u32,
) -> f64 {
    with(id, f64::NAN, |ctx| {
        ctx.viewport.apply(op, ms, x, y, k, duration, curve)
    })
}

#[cfg(test)]
mod viewport_contract {
    use super::*;

    #[test]
    fn focal_zoom() {
        let id = sg_create(1);
        for ms in [0, 50, 100, 150, 200] {
            assert!(sg_view(id, 4, ms, 135.5, 70.25, 1.1, 200, 1).is_finite());
        }
        let read = |op, ms| sg_view(id, op, ms, 135.5, 70.25, 1., 0, 0);
        assert_eq!(read(6, 399), 1.);
        assert!((read(2, 400) - 1.61051).abs() < 1e-12);
        assert!((read(8, 400) - 135.5).abs() < 1e-10);
        assert!((read(9, 400) - 70.25).abs() < 1e-10);
        assert_eq!(read(6, 400), 0.);
        assert_eq!(sg_destroy(id), 0);
        assert!(read(2, 400).is_nan());
    }
}

#[no_mangle]
pub extern "C" fn sg_node(
    ctx: u32,
    op: u32,
    id: u32,
    arg: u32,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    k: f64,
) -> f64 {
    with(ctx, f64::NAN, |c| c.nodes.apply(op, id, arg, x, y, w, h, k))
}
#[cfg(test)]
#[test]
fn independent_trees() {
    let a = sg_create(1);
    let b = sg_create(1);
    let node = |ctx, op, id| sg_node(ctx, op, id, 0, 0., 0., 10., 10., 1.);
    assert_eq!(node(a, 1, 1), 1.);
    assert_eq!(node(a, 3, 0), 1.);
    assert_eq!(node(b, 9, 0), 0.);
    assert_eq!(node(a, 5, 0), 1.);
    assert_eq!(node(a, 9, 0), 0.);
    assert_eq!(sg_destroy(a), 0);
    assert!(node(a, 2, 0).is_nan());
    assert_eq!(sg_destroy(b), 0);
}

#[no_mangle]
pub extern "C" fn sg_text(id: u32, op: u32, a: u32, b: u32, c: u32, d: u32) -> i32 {
    with(id, -1, |ctx| {
        let t = &mut ctx.text;
        match op {
            0 => {
                *t = Default::default();
                0
            }
            1 => t.push(a, b, c, d).map_or(-2, |_| 0),
            2 => t
                .build(&ctx.fonts, a as i32)
                .map_or(-2, |_| t.cells.len() as i32),
            3 => t.glyphs.len() as i32,
            4 | 5 => {
                let rows = if op == 4 { &t.cells } else { &t.glyphs };
                rows.get(a as usize)
                    .and_then(|r| r.get(b as usize))
                    .copied()
                    .unwrap_or(-2)
            }
            6 => t.hit(a as i32, b as i32, c as i32).map_or(-2, |v| v as i32),
            7 => t.caret(a as i32, b as i32).map_or(-2, |v| v as i32),
            _ => -2,
        }
    })
}
#[test]
fn text_is_local() {
    let a = sg_create(1);
    assert_eq!(sg_text(a, 1, 97, 1, 1024, 0), 0);
    assert_eq!(sg_text(a, 2, 10240, 0, 0, 0), -2);
    assert_eq!(sg_text(a, 4, 0, 99, 0, 0), -2);
    assert_eq!(sg_destroy(a), 0);
    assert_eq!(sg_text(a, 3, 0, 0, 0, 0), -1);
}

#[test]
fn print_surfaces() {
    let id = sg_create(1);
    let upload = |cmds: &[Command]| {
        with(id, (), |ctx| {
            ctx.input = cmds
                .iter()
                .flatten()
                .flat_map(|n| n.to_le_bytes())
                .collect()
        })
    };
    let header = [39, 0, 0, 2, 2, 2, 2, 0];
    let data = [0xff0000ff, 0x00ff00ff, 0x0000ffff, 0xffffffff, 0, 0, 0, 0];
    upload(&[header, data]);
    assert_eq!(sg_render(id, 2, 2, 2), 0);
    with(id, (), |ctx| {
        assert!(ctx.output.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(ctx.output.windows(4).any(|b| b == b"pHYs"));
    });
    assert_eq!(sg_render(id, 612, 792, 1), 0);
    with(id, (), |ctx| assert!(ctx.output.starts_with(b"%PDF-")));
    assert_eq!(sg_render(id, 2, 2, 0), 0);
    with(id, (), |ctx| {
        assert_eq!(&ctx.output[..4], &[255, 0, 0, 255])
    });
    upload(&[header]);
    assert_eq!(sg_render(id, 612, 792, 1), -2);
    assert_eq!(sg_length(id), 0);
    assert_eq!(sg_destroy(id), 0);
}

fn encode_png(w: u32, h: u32, data: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: 5669,
        yppu: 5669,
        unit: png::Unit::Meter,
    }));
    let mut writer = encoder.write_header()?;
    writer.write_image_data(data)?;
    writer.finish()?;
    Ok(bytes)
}

#[test]
fn typed_pass_lifetime() {
    let id = sg_create(1);
    assert_eq!(sg_finish(id, 0), -2);
    assert_eq!(sg_begin(id, 16, 16), 0);
    assert_eq!(sg_begin(id, 16, 16), -2);
    assert_eq!(sg_rect(id, f64::NAN, 0., 1., 1., 255), -2);
    assert_eq!(sg_line_to(id, 1., 1.), -2);
    assert_eq!(sg_rect(id, 0., 0., 16., 16., 255), 0);
    assert_eq!(sg_finish(id, 0), 0);
    assert_eq!(sg_length(id), 1024);
    assert_eq!(sg_finish(id, 0), -2);
    assert_eq!(sg_begin(id, 16, 16), 0);
    assert_eq!(sg_move_to(id, 4., 4.), 0);
    assert_eq!(sg_finish(id, 0), -2);
    assert_eq!(sg_length(id), 0);
    assert_eq!(sg_begin(id, 0, 16), -2);
    assert_eq!(
        std::thread::spawn(move || sg_begin(id, 16, 16))
            .join()
            .unwrap(),
        -1
    );
    assert_eq!(sg_destroy(id), 0);
    assert_eq!(sg_begin(id, 16, 16), -1);
}

#[cfg(test)]
mod regions_test;

#[no_mangle]
pub extern "C" fn sg_effect_v1(
    ms: f64,
    start: f64,
    duration: u32,
    curve: u32,
    from: f64,
    to: f64,
) -> f64 {
    stavro_drawing::animation::effect(ms, start, duration, curve, from, to)
}
