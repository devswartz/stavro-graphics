//! Painter extensions. Every operation copies values into the bounded pass.
use super::*;
use Error::Invalid;

fn require(ok: bool) -> Result<(), Error> {
    if ok {
        Ok(())
    } else {
        Err(Invalid)
    }
}
fn layer(slot: u32) -> Result<(), Error> {
    require((1..=16).contains(&slot))
}
fn ambient(id: u32, f: impl FnOnce(&mut Pass, &Context) -> Result<(), Error>) -> i32 {
    edit(id, false, |p, c| {
        require(p.depth == 0)?;
        f(p, c)
    })
}
#[no_mangle]
pub extern "C" fn sg_push_transform(id: u32, x: f64, y: f64, scale: f64, degrees: f64) -> i32 {
    edit(id, false, |p, _| {
        require(p.depth < 31 && (0.01..=128.).contains(&scale) && degrees.is_finite())?;
        let (sin, cos) = (degrees % 360.).to_radians().sin_cos();
        let fixed = |v: f64| (v * scale * 65536.).round() as i32 as u32;
        p.add([10, units(x)?, units(y)?, fixed(cos), fixed(sin), 0, 0, 0])?;
        p.depth += 1;
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_pop_transform(id: u32) -> i32 {
    edit(id, false, |p, _| {
        require(p.depth > 0)?;
        p.add([11, 0, 0, 0, 0, 0, 0, 0])?;
        p.depth -= 1;
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_clip_rect(id: u32, x: f64, y: f64, w: f64, h: f64) -> i32 {
    edit(id, false, |p, _| {
        require(p.depth > 0)?;
        p.add([12, units(x)?, units(y)?, extent(w)?, extent(h)?, 0, 0, 0])
    })
}
#[no_mangle]
pub extern "C" fn sg_save_path(id: u32, key: u32) -> i32 {
    edit(id, true, |p, _| {
        layer(key)?;
        let index = p.ops.iter().rposition(|cmd| cmd[0] == 10).ok_or(Invalid)?;
        p.paths[key as usize - 1] = Some(index + 1..p.ops.len());
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_use_path(id: u32, key: u32) -> i32 {
    edit(id, false, |p, _| {
        layer(key)?;
        let range = p.paths[key as usize - 1].clone().ok_or(Invalid)?;
        require(p.ops.len() + range.len() < 8192)?;
        p.add([10, 0, 0, 65536, 0, 0, 0, 0])?;
        p.ops.extend_from_within(range);
        p.path = true;
        Ok(())
    })
}
fn consume(p: &mut Pass, cmd: Command) -> Result<(), Error> {
    p.add(cmd)?;
    p.add([11, 0, 0, 0, 0, 0, 0, 0])?;
    p.path = false;
    Ok(())
}
#[no_mangle]
pub extern "C" fn sg_linear_fill(
    id: u32,
    x: f64,
    y: f64,
    x2: f64,
    y2: f64,
    start: u32,
    end: u32,
) -> i32 {
    edit(id, true, |p, _| {
        let a = (units(x)?, units(y)?);
        let b = (units(x2)?, units(y2)?);
        require(a != b && start & 255 == end & 255)?;
        p.add([21, a.0, a.1, b.0, b.1, end, 0, 0])?;
        consume(p, [17, 0, 0, 0, 0, start, 0, 0])
    })
}
#[no_mangle]
pub extern "C" fn sg_pen(
    id: u32,
    width: f64,
    color: u32,
    cap: u32,
    join: u32,
    dash: f64,
    gap: f64,
) -> i32 {
    edit(id, true, |p, _| {
        require(cap <= 2 && join <= 2 && width <= 128.)?;
        let (on, off) = if dash == 0. && gap == 0. {
            (0, 0)
        } else {
            (extent(dash)?, extent(gap)?)
        };
        consume(p, [18, extent(width)?, cap, join, on, color, off, 0])
    })
}
#[no_mangle]
pub extern "C" fn sg_begin_layer(id: u32, slot: u32, w: u32, h: u32, transparent: u32) -> i32 {
    ambient(id, |p, _| {
        layer(slot)?;
        require(
            p.child.is_none()
                && transparent < 2
                && (1..=4096).contains(&w)
                && (1..=4096).contains(&h),
        )?;
        p.add([31, slot, w, h, 0, transparent, 0, 0])?;
        p.child = Some(p.ops.len() - 1);
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_end_layer(id: u32) -> i32 {
    ambient(id, |p, _| {
        let index = p.child.ok_or(Invalid)?;
        let count = p.ops.len() - index - 1;
        require(count > 0)?;
        p.ops[index][4] = count as u32;
        p.child = None;
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_image_rgba(id: u32, slot: u32, w: u32, h: u32) -> i32 {
    ambient(id, |p, c| {
        layer(slot)?;
        require(
            p.child.is_none()
                && (1..=4096).contains(&w)
                && (1..=4096).contains(&h)
                && w * h <= 65528
                && c.input.len() == (4 * w * h) as usize,
        )?;
        p.add([30, slot, w, h, 0, 0, 0, 0])?;
        for chunk in c.input.chunks(32) {
            let mut cmd = [0; 8];
            for (dst, src) in cmd.iter_mut().zip(chunk.chunks_exact(4)) {
                *dst = u32::from_be_bytes([src[0], src[1], src[2], src[3]]);
            }
            p.add(cmd)?;
        }
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_release_layer(id: u32, slot: u32) -> i32 {
    ambient(id, |p, _| {
        layer(slot)?;
        require(p.child.is_none())?;
        p.add([34, slot, 0, 0, 0, 0, 0, 0])
    })
}
fn composite(p: &mut Pass, cmd: Command) -> Result<(), Error> {
    let [_, _, _, _, w, h, a, r] = cmd;
    require((1..=8192).contains(&w) && (1..=8192).contains(&h) && a <= 255 && r <= w.min(h) / 2)?;
    p.add(cmd)
}
#[no_mangle]
pub extern "C" fn sg_draw_layer(
    id: u32,
    slot: u32,
    x: f64,
    y: f64,
    w: u32,
    h: u32,
    alpha: u32,
    radius: u32,
) -> i32 {
    ambient(id, |p, _| {
        layer(slot)?;
        composite(p, [36, slot, units(x)?, units(y)?, w, h, alpha, radius])
    })
}
#[no_mangle]
pub extern "C" fn sg_crop_layer(
    id: u32,
    slot: u32,
    left: u32,
    top: u32,
    sw: u32,
    sh: u32,
    x: f64,
    y: f64,
    w: u32,
    h: u32,
    alpha: u32,
    radius: u32,
) -> i32 {
    ambient(id, |p, _| {
        layer(slot)?;
        require(sw > 0 && sh > 0)?;
        p.add([32, left, top, sw, sh, 0, 0, 0])?;
        composite(p, [36, slot, units(x)?, units(y)?, w, h, alpha, radius])
    })
}
#[no_mangle]
pub extern "C" fn sg_shadow(
    id: u32,
    spread: u32,
    x: f64,
    y: f64,
    w: u32,
    h: u32,
    alpha: u32,
    radius: u32,
) -> i32 {
    ambient(id, |p, _| {
        require(spread <= 128)?;
        composite(p, [37, spread, units(x)?, units(y)?, w, h, alpha, radius])
    })
}
#[no_mangle]
pub extern "C" fn sg_triangle(
    id: u32,
    slot: u32,
    ax: f64,
    ay: f64,
    au: f64,
    av: f64,
    al: u32,
    aa: u32,
    bx: f64,
    by: f64,
    bu: f64,
    bv: f64,
    bl: u32,
    ba: u32,
    cx: f64,
    cy: f64,
    cu: f64,
    cv: f64,
    cl: u32,
    ca: u32,
) -> i32 {
    ambient(id, |p, _| {
        layer(slot)?;
        p.add([38, slot, 1, 0, 0, 0, 0, 0])?;
        for (x, y, u, v, l, a) in [
            (ax, ay, au, av, al, aa),
            (bx, by, bu, bv, bl, ba),
            (cx, cy, cu, cv, cl, ca),
        ] {
            require(l <= 255 && a <= 255 && u >= 0. && v >= 0.)?;
            p.add([units(x)?, units(y)?, units(u)?, units(v)?, l, a, 0, 0])?;
        }
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_ink(
    id: u32,
    x: f64,
    y: f64,
    x2: f64,
    y2: f64,
    diameter: f64,
    color: u32,
) -> i32 {
    ambient(id, |p, _| {
        require(diameter <= 128. && (x2 - x).abs() <= 2048. && (y2 - y).abs() <= 2048.)?;
        p.add([
            4,
            units(x)?,
            units(y)?,
            units(x2)?,
            units(y2)?,
            color,
            extent(diameter)?,
            0,
        ])?;
        p.ink_end = p.ops.len();
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_ink_to(id: u32, x: f64, y: f64, diameter: f64) -> i32 {
    ambient(id, |p, _| {
        require(p.ink_end == p.ops.len() && p.ink_end > 0 && diameter <= 128.)?;
        let last = p.ops[p.ink_end - 1];
        let (x, y) = (units(x)?, units(y)?);
        require(
            (last[3] as i32).abs_diff(x as i32) <= 2048 * 64
                && (last[4] as i32).abs_diff(y as i32) <= 2048 * 64,
        )?;
        p.add([5, last[3], last[4], x, y, last[5], extent(diameter)?, 0])?;
        p.ink_end = p.ops.len();
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_append_run(id: u32, font: u32, size: f64, color: u32) -> i32 {
    with(id, -1, |c| {
        let Ok(text) = std::str::from_utf8(&c.input) else {
            return -2;
        };
        let Ok(em) = extent(size) else { return -2 };
        if text.is_empty() {
            return -2;
        }
        let mut layout = c.text.clone();
        for ch in text.chars() {
            if layout.push(ch as u32, font, em, color).is_err() {
                return -2;
            }
        }
        c.text = layout;
        0
    })
}
#[no_mangle]
pub extern "C" fn sg_draw_layout(id: u32, x: f64, baseline: f64, leading: f64) -> i32 {
    ambient(id, |p, c| {
        let x = units(x)? as i32;
        let y = units(baseline)? as i32;
        let step = extent(leading)? as i64;
        require(!c.text.cells.is_empty())?;
        for &[face, g, a, b, em, color, line, _] in &c.text.glyphs {
            let dy = i64::from(y) + i64::from(b) + i64::from(line) * step;
            require(dy.abs() <= 8192 * 64)?;
            p.add([
                6,
                (x + a) as u32,
                dy as u32,
                em as u32,
                face as u32,
                color as u32,
                g as u32,
                0,
            ])?;
        }
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_wrap(id: u32, width: f64) -> i32 {
    match extent(width) {
        Ok(w) => super::super::sg_text(id, 2, w, 0, 0, 0),
        Err(_) => -2,
    }
}
#[no_mangle]
pub extern "C" fn sg_hit_text(id: u32, line: u32, x: f64, side: u32) -> i32 {
    match units(x) {
        Ok(v) => super::super::sg_text(id, 6, line, v, side, 0),
        Err(_) => -2,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sg_create, sg_destroy};
    #[test]
    fn scopes_and_paths() {
        let id = sg_create(1);
        assert_eq!(sg_begin(id, 32, 32), 0);
        assert_eq!(sg_pop_transform(id), -2);
        assert_eq!(sg_push_transform(id, 0., 0., 1., 0.), 0);
        assert_eq!(sg_clip_rect(id, 0., 0., 10., 10.), 0);
        assert_eq!(sg_rounded_rect(id, 0., 0., 20., 20., 0.), 0);
        assert_eq!(sg_save_path(id, 1), 0);
        assert_eq!(sg_linear_fill(id, 0., 0., 0., 0., 255, 255), -2);
        assert_eq!(sg_linear_fill(id, 0., 0., 10., 10., 255, 65535), 0);
        assert_eq!(sg_pop_transform(id), 0);
        assert_eq!(sg_use_path(id, 1), 0);
        assert_eq!(sg_pen(id, 1., 255, 0, 1, 2., 0.), -2);
        assert_eq!(sg_pen(id, 1., 255, 0, 1, 2., 2.), 0);
        assert_eq!(sg_finish(id, 0), 0);
        assert_eq!(sg_begin(id, 32, 32), 0);
        assert_eq!(sg_use_path(id, 1), -2);
        assert_eq!(sg_push_transform(id, 0., 0., 1., 0.), 0);
        assert_eq!(sg_finish(id, 0), -2);
        assert_eq!(sg_destroy(id), 0);
    }
    #[test]
    fn layers_and_ink() {
        let id = sg_create(1);
        assert_eq!(sg_begin(id, 32, 32), 0);
        assert_eq!(sg_image_rgba(id, 1, 1, 1), -2);
        assert_eq!(sg_begin_layer(id, 1, 8, 8, 1), 0);
        assert_eq!(sg_begin_layer(id, 2, 8, 8, 1), -2);
        assert_eq!(sg_end_layer(id), -2);
        assert_eq!(sg_rect(id, 0., 0., 8., 8., 255), 0);
        assert_eq!(sg_end_layer(id), 0);
        assert_eq!(sg_crop_layer(id, 1, 0, 0, 4, 4, 0., 0., 4, 4, 256, 0), -2);
        assert_eq!(sg_draw_layer(id, 1, 0., 0., 8, 8, 255, 0), 0);
        assert_eq!(sg_ink_to(id, 2., 3., 2.), -2);
        assert_eq!(sg_ink(id, 1., 1., 2., 2., 3., 128), 0);
        assert_eq!(sg_ink_to(id, 4., 4., 2.), 0);
        assert_eq!(sg_finish(id, 0), 0);
        assert_eq!(sg_begin(id, 32, 32), 0);
        assert_eq!(sg_draw_layer(id, 1, 0., 0., 8, 8, 255, 0), 0);
        assert_eq!(sg_release_layer(id, 1), 0);
        assert_eq!(sg_finish(id, 0), 0);
        assert_eq!(sg_destroy(id), 0);
    }
}
#[no_mangle]
pub extern "C" fn sg_set_clip(id: u32, x: f64, y: f64, w: f64, h: f64) -> i32 {
    ambient(id, |p, _| {
        p.add([2, units(x)?, units(y)?, extent(w)?, extent(h)?, 0, 0, 0])?;
        p.clip_start = p.child.is_none().then_some(p.ops.len() - 1);
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_bitmap(
    id: u32,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    columns: u32,
    rows: u32,
) -> i32 {
    ambient(id, |p, c| {
        require(
            x.unsigned_abs() <= 8192
                && y.unsigned_abs() <= 8192
                && [w, h, columns, rows].iter().all(|n| (1..=8192).contains(n))
                && columns * rows <= 65528
                && c.input.len() == (4 * columns * rows) as usize,
        )?;
        p.add([39, x as u32, y as u32, w, h, columns, rows, 0])?;
        for chunk in c.input.chunks(32) {
            let mut cmd = [0; 8];
            for (dst, src) in cmd.iter_mut().zip(chunk.chunks_exact(4)) {
                require(src[3] == 255)?;
                *dst = u32::from_be_bytes([src[0], src[1], src[2], src[3]]);
            }
            p.add(cmd)?;
        }
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn sg_draw_glyph(id: u32, index: u32, x: f64, baseline: f64) -> i32 {
    ambient(id, |p, c| {
        let &[face, g, _, _, em, color, _, _] = c.text.glyphs.get(index as usize).ok_or(Invalid)?;
        p.add([
            6,
            units(x)?,
            units(baseline)?,
            em as u32,
            face as u32,
            color as u32,
            g as u32,
            0,
        ])
    })
}
#[no_mangle]
pub extern "C" fn sg_glyph_x(id: u32, index: u32) -> f64 {
    with(id, f64::NAN, |c| {
        c.text
            .glyphs
            .get(index as usize)
            .map_or(f64::NAN, |g| g[2] as f64 / 64.)
    })
}
#[no_mangle]
pub extern "C" fn sg_glyph_y(id: u32, index: u32) -> f64 {
    with(id, f64::NAN, |c| {
        c.text
            .glyphs
            .get(index as usize)
            .map_or(f64::NAN, |g| g[3] as f64 / 64.)
    })
}
