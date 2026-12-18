//! Fixed point edge tests with a half-open fill rule shared by both windings.
use super::{Command, Image, Invalid, Result, Surface};
pub(super) type Vertex = [i64; 6];
pub(super) fn vertex(img: &Image, [x, y, u, v, light, alpha, a, b]: Command) -> Result<Vertex> {
    if (x as i32).unsigned_abs() > 524288
        || (y as i32).unsigned_abs() > 524288
        || u as usize > img.w * 64
        || v as usize > img.h * 64
        || light > 255
        || alpha > 255
        || a != 0
        || b != 0
    {
        return Err(Invalid);
    }
    Ok([
        x as i32 as i64,
        y as i32 as i64,
        u as i64,
        v as i64,
        light as i64,
        alpha as i64,
    ])
}
fn edge(a: Vertex, b: Vertex, x: i64, y: i64) -> i64 {
    (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
}
pub(super) fn triangle(
    surface: &mut Surface,
    clip: [f32; 4],
    img: &Image,
    [a, mut b, mut c]: [Vertex; 3],
    budget: &mut usize,
) -> Result<()> {
    let Surface::Pixels {
        width,
        height,
        rgba,
    } = surface
    else {
        return Err(Invalid);
    };
    let mut area = edge(a, b, c[0], c[1]);
    if area == 0 {
        return Ok(());
    }
    if area < 0 {
        std::mem::swap(&mut b, &mut c);
        area = -area
    }
    let [l, t, r, bot] = clip.map(|f| (f - 0.5).ceil() as i64);
    let top = t.max(0).max((a[1].min(b[1]).min(c[1]) + 31).div_euclid(64));
    let end = bot
        .min(*height as i64)
        .min((a[1].max(b[1]).max(c[1]) + 31).div_euclid(64));
    let edges = [(b, c), (c, a), (a, b)];
    let step = edges.map(|(p, q)| 64 * (p[1] - q[1]));
    let inv = 1. / area as f64;
    let shadow = img.opaque && [a, b, c].iter().all(|p| p[4] == 0 && p[5] == a[5]);
    let (tx, ty) = (a[2] - a[0], a[3] - a[1]);
    let translated = img.opaque
        && tx % 64 == 0
        && ty % 64 == 0
        && [a, b, c]
            .iter()
            .all(|p| p[4] == 255 && p[5] == 255 && p[2] - p[0] == tx && p[3] - p[1] == ty);
    for y in top..end {
        let mut start = l.max(0);
        let mut stop = r.min(*width as i64);
        let base = edges.map(|(p, q)| edge(p, q, 32, y * 64 + 32));
        // Solve each edge inequality once per row, even for long thin triangles.
        for (i, (p, q)) in edges.iter().enumerate() {
            let exclusive = q[1] > p[1] || (p[1] == q[1] && q[0] < p[0]);
            let n = base[i] - i64::from(exclusive);
            let s = step[i];
            if s > 0 {
                start = start.max(-n.div_euclid(s))
            } else if s < 0 {
                stop = stop.min(n.div_euclid(-s) + 1)
            } else if n < 0 {
                stop = start;
                break;
            }
        }
        if stop <= start {
            continue;
        }
        *budget = budget.checked_sub((stop - start) as usize).ok_or(Invalid)?;
        // Preserve the same half-open coverage and charge the full mesh budget.
        let offset = 4 * (y as usize * *width + start as usize);
        let len = 4 * (stop - start) as usize;
        if shadow {
            super::darken(&mut rgba[offset..offset + len], a[5] as u32);
            continue;
        }
        if translated {
            let (u, v) = (start + tx / 64, y + ty / 64);
            if u >= 0 && u + stop - start <= img.w as i64 && v >= 0 && v < img.h as i64 {
                let from = 4 * (v as usize * img.w + u as usize);
                rgba[offset..offset + len].copy_from_slice(&img.pixels[from..from + len]);
                continue;
            }
        }
        for x in start..stop {
            let [i, j, k] = std::array::from_fn(|n| base[n] + x * step[n]);
            let value = |n: usize| ((a[n] * i + b[n] * j + c[n] * k) as f64 * inv + 0.5) as u32;
            let u = value(2).saturating_sub(32).min((img.w as u32 - 1) * 64);
            let v = value(3).saturating_sub(32).min((img.h as u32 - 1) * 64);
            let (fx, fy) = (u % 64, v % 64);
            let (col, row) = ((u / 64) as usize, (v / 64) as usize);
            let off = 4 * (row * img.w + col);
            let dx = if col + 1 < img.w { 4 } else { 0 };
            let dy = if row + 1 < img.h { img.w * 4 } else { 0 };
            let sample = |n: usize| {
                let at = |d: usize| img.pixels[off + n + d] as u32;
                if fx == 0 && fy == 0 {
                    return at(0);
                }
                let mix = |d| at(d) * (64 - fx) + at(d + dx) * fx;
                (mix(0) * (64 - fy) + mix(dy) * fy + 2048) >> 12
            };
            let alpha = value(5);
            let light = value(4);
            let remain = if img.opaque {
                255 - alpha
            } else {
                255 - (sample(3) * alpha + 127) / 255
            };
            let dest = 4 * (y as usize * *width + x as usize);
            for (n, ch) in rgba[dest..dest + 4].iter_mut().enumerate() {
                let src = if n == 3 {
                    255 - remain
                } else {
                    (sample(n) * alpha * light + 32512) / 65025
                };
                *ch = (src + (*ch as u32 * remain + 127) / 255).min(255) as u8;
            }
        }
    }
    Ok(())
}
