//! One bounded pass per context. No borrowed application pointers or callbacks.
use super::{render_ops, with, Command, Context, Error};
mod extra;
pub use extra::*;
#[derive(Default)]
pub(super) struct Pass {
    width: u32,
    height: u32,
    ops: Vec<Command>,
    path: bool,
    depth: usize,
    child: Option<usize>,
    paths: [Option<std::ops::Range<usize>>; 16],
    ink_end: usize,
    clip_start: Option<usize>,
}
fn units(v: f64) -> Result<u32, Error> {
    if !(-8192.0..=8192.0).contains(&v) {
        return Err(Error::Invalid);
    }
    Ok((v * 64.).round() as i32 as u32)
}
fn extent(v: f64) -> Result<u32, Error> {
    let n = units(v)?;
    if v <= 0. || n == 0 {
        Err(Error::Invalid)
    } else {
        Ok(n)
    }
}
impl Pass {
    fn add(&mut self, cmd: Command) -> Result<(), Error> {
        if self.ops.len() >= 8192 {
            return Err(Error::Invalid);
        }
        self.ops.push(cmd);
        Ok(())
    }
}
fn edit_path(
    id: u32,
    path: Option<bool>,
    f: impl FnOnce(&mut Pass, &Context) -> Result<(), Error>,
) -> i32 {
    with(id, -1, |ctx| {
        let Some(mut pass) = ctx.pass.take() else {
            return -2;
        };
        let old = pass.ops.len();
        let prior = pass.path;
        let status = if path.is_some_and(|expected| pass.path != expected) {
            Err(Error::Invalid)
        } else {
            f(&mut pass, ctx)
        };
        if status.is_err() {
            pass.ops.truncate(old);
            pass.path = prior;
        }
        let rc = match status {
            Ok(()) => 0,
            Err(Error::Invalid) => -2,
            Err(Error::Font) => -3,
            Err(Error::MissingGlyph) => -4,
        };
        ctx.pass = Some(pass);
        rc
    })
}
#[no_mangle]
pub extern "C" fn sg_begin(id: u32, width: u32, height: u32) -> i32 {
    with(id, -1, |ctx| {
        if ctx.pass.is_some() || !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
            return -2;
        }
        ctx.pass = Some(Pass {
            width,
            height,
            ..Default::default()
        });
        0
    })
}
#[no_mangle]
pub extern "C" fn sg_cancel(id: u32) -> i32 {
    with(id, -1, |ctx| if ctx.pass.take().is_some() { 0 } else { -2 })
}
#[no_mangle]
pub extern "C" fn sg_rect(id: u32, x: f64, y: f64, w: f64, h: f64, color: u32) -> i32 {
    edit(id, false, |p, _| {
        if p.depth != 0 {
            p.add([20, units(x)?, units(y)?, extent(w)?, extent(h)?, 0, 0, 0])?;
            return p.add([17, 0, 0, 0, 0, color, 0, 0]);
        }
        p.add([1, units(x)?, units(y)?, extent(w)?, extent(h)?, color, 0, 0])
    })
}

fn edit(id: u32, path: bool, f: impl FnOnce(&mut Pass, &Context) -> Result<(), Error>) -> i32 {
    edit_path(id, Some(path), f)
}
fn contour(id: u32, build: impl FnOnce() -> Result<Command, Error>) -> i32 {
    edit_path(id, None, |p, _| {
        let cmd = build()?;
        if !p.path {
            p.add([10, 0, 0, 65536, 0, 0, 0, 0])?;
        }
        p.add(cmd)?;
        p.path = true;
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_move_to(id: u32, x: f64, y: f64) -> i32 {
    contour(id, || Ok([13, units(x)?, units(y)?, 0, 0, 0, 0, 0]))
}
#[no_mangle]
pub extern "C" fn sg_rounded_rect(id: u32, x: f64, y: f64, w: f64, h: f64, r: f64) -> i32 {
    contour(id, || {
        let (width, height, radius) = (extent(w)?, extent(h)?, units(r)?);
        if r < 0. || radius > width.min(height) / 2 {
            return Err(Error::Invalid);
        }
        Ok([20, units(x)?, units(y)?, width, height, radius, 0, 0])
    })
}
#[no_mangle]
pub extern "C" fn sg_arc(id: u32, x: f64, y: f64, rx: f64, ry: f64, start: f64, sweep: f64) -> i32 {
    contour(id, || {
        let angle = units(sweep)?;
        if angle == 0 || sweep.abs() > 360. {
            return Err(Error::Invalid);
        }
        Ok([
            19,
            units(x)?,
            units(y)?,
            extent(rx)?,
            extent(ry)?,
            units(start)?,
            angle,
            0,
        ])
    })
}
#[no_mangle]
pub extern "C" fn sg_close_path(id: u32) -> i32 {
    edit(id, true, |p, _| p.add([16, 0, 0, 0, 0, 0, 0, 0]))
}
#[no_mangle]
pub extern "C" fn sg_fill(id: u32, color: u32, rule: u32) -> i32 {
    edit(id, true, |p, _| {
        if rule > 1 {
            return Err(Error::Invalid);
        }
        p.add([17, rule, 0, 0, 0, color, 0, 0])?;
        p.add([11, 0, 0, 0, 0, 0, 0, 0])?;
        p.path = false;
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_line_to(id: u32, x: f64, y: f64) -> i32 {
    edit(id, true, |p, _| {
        p.add([14, units(x)?, units(y)?, 0, 0, 0, 0, 0])
    })
}
#[no_mangle]
pub extern "C" fn sg_cubic_to(id: u32, a: f64, b: f64, c: f64, d: f64, x: f64, y: f64) -> i32 {
    edit(id, true, |p, _| {
        p.add([
            15,
            units(a)?,
            units(b)?,
            units(c)?,
            units(d)?,
            units(x)?,
            units(y)?,
            0,
        ])
    })
}
#[no_mangle]
pub extern "C" fn sg_stroke(id: u32, width: f64, color: u32) -> i32 {
    edit(id, true, |p, _| {
        p.add([18, extent(width)?, 1, 1, 0, color, 0, 0])?;
        p.add([11, 0, 0, 0, 0, 0, 0, 0])?;
        p.path = false;
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_label(id: u32, x: f64, y: f64, font: u32, size: f64, color: u32) -> i32 {
    edit(id, false, |p, ctx| {
        if p.depth != 0 {
            return Err(Error::Invalid);
        }
        let (x, y, size) = (units(x)? as i32, units(y)? as i32, extent(size)?);
        let mut text = stavro_drawing::text::Layout::default();
        let s = std::str::from_utf8(&ctx.input).map_err(|_| Error::Invalid)?;
        for ch in s.chars() {
            text.push(ch as u32, font, size, color)?;
        }
        text.build(&ctx.fonts, 8192 * 64)?;
        for [face, g, a, b, em, rgba, line, _] in text.glyphs {
            if line != 0 {
                return Err(Error::Invalid);
            }
            p.add([
                6,
                (x + a) as u32,
                (y + b) as u32,
                em as u32,
                face as u32,
                rgba as u32,
                g as u32,
                0,
            ])?;
        }
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_finish(id: u32, format: u32) -> i32 {
    with(id, -1, |ctx| {
        if !matches!(format, 96..=98) {
            ctx.rgba = None;
            ctx.output.clear();
            ctx.regional = 0;
        }
        let Some(p) = ctx.pass.take() else { return -2 };
        if p.path || p.depth != 0 || p.child.is_some() || !matches!(format, 0..=2 | 96..=98) {
            return -2;
        }
        diagnostic!(
            "finish format={} size={}x{} commands={} clip_marker={}",
            format,
            p.width,
            p.height,
            p.ops.len(),
            p.clip_start.is_some()
        );
        if format == 98 {
            if p.clip_start.is_none() {
                diagnostic!("retained skipped reason=no-final-mesh-clip");
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(i) = p.clip_start {
                if super::surface::retained(ctx, &p.ops, i, (p.width, p.height)) {
                    return 1;
                }
            }
            // A retained caller may submit a new mesh without regional damage.
            // Never skip validation or reuse a stale image in that case.
            if p.clip_start.is_some() && ctx.nodes.regions(p.width, p.height, 1, false).is_empty() {
                ctx.regional = 0;
            }
            return render_ops(ctx, &p.ops, p.width, p.height, 96);
        }
        render_ops(ctx, &p.ops, p.width, p.height, format)
    })
}

#[test]
fn rejected_edits_are_atomic() {
    let id = super::sg_create(1);
    assert_eq!(sg_begin(id, 32, 32), 0);
    assert_eq!(sg_move_to(id, 1., 1.), 0);
    assert_eq!(sg_rect(id, 0., 0., 1., 1., 0), -2);
    assert_eq!(sg_line_to(id, 5., 5.), 0);
    assert_eq!(sg_stroke(id, 2., 255), 0);
    assert_eq!(sg_finish(id, 0), 0);
    assert_eq!(sg_begin(id, 1, 1), 0);
    assert_eq!(sg_cancel(id), 0);
    assert_eq!(sg_cancel(id), -2);
    assert_eq!(super::sg_destroy(id), 0);
}

#[test]
fn compound_paths_recover_and_finish() {
    let id = super::sg_create(1);
    assert_eq!(sg_begin(id, 32, 32), 0);
    assert_eq!(sg_close_path(id), -2);
    assert_eq!(sg_fill(id, 255, 0), -2);
    assert_eq!(sg_rounded_rect(id, 1., 1., 30., 30., 16.), -2);
    assert_eq!(sg_rounded_rect(id, 1., 1., 30., 30., 4.), 0);
    for sweep in [0., 361., f64::NAN] {
        assert_eq!(sg_arc(id, 16., 16., 5., 5., 0., sweep), -2);
    }
    assert_eq!(sg_arc(id, 16., 16., 5., 5., 0., 360.), 0);
    assert_eq!(sg_fill(id, 255, 2), -2);
    assert_eq!(sg_fill(id, 255, 1), 0);
    assert_eq!(sg_close_path(id), -2);
    assert_eq!(sg_finish(id, 0), 0);
    assert_eq!(sg_begin(id, 32, 32), 0);
    assert_eq!(sg_arc(id, 16., 16., 5., 5., 0., -90.), 0);
    assert_eq!(sg_finish(id, 0), -2);
    assert_eq!(super::sg_destroy(id), 0);
}

#[test]
fn retained_without_target_replays_and_rejects_invalid_uv() {
    let id = super::sg_create(1);
    for uv in [2., 3.] {
        assert_eq!(sg_begin(id, 8, 8), 0);
        assert_eq!(sg_begin_layer(id, 1, 2, 2, 0), 0);
        assert_eq!(sg_rect(id, 0., 0., 2., 2., 0xff0000ff), 0);
        assert_eq!(sg_end_layer(id), 0);
        assert_eq!(sg_set_clip(id, 0., 0., 8., 4.), 0);
        assert_eq!(
            sg_triangle(
                id, 1, 0., 0., 0., 0., 255, 255, 8., 0., uv, 0., 255, 255, 0., 8., 0., 2., 255, 255
            ),
            0
        );
        if uv == 2. {
            assert_eq!(sg_finish(id, 98), 0);
            with(id, (), |c| {
                assert_eq!(&c.output[..4], &[255, 0, 0, 255]);
                assert_eq!(c.output[8 * 5 * 4 + 1], 255)
            });
        } else {
            assert_eq!(sg_finish(id, 98), -2);
        }
    }
    assert_eq!(super::sg_destroy(id), 0);
}
