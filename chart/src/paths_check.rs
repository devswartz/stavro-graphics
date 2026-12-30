//! The M4 acceptance suite for vector paths, run headless on every target
//! (the demo binary on Linux, Windows and macOS, the native macOS app through
//! the FFI, and inside the wasm build in the browser).
//!
//! - **Joins meet**: a 20-unit stroke bent at 90° and 60° is inked inside the
//!   bevel triangle for every join, inside the round for round and miter, and
//!   at the miter tip only for miter, at 100%, 125%, 161%, 200% and 300%.
//!   The same two segments as separate subpaths leave that wedge open (the
//!   probe sees a missing join).
//! - **Holes stay open**: even-odd stars and rings and a nonzero frame with a
//!   reversed inner contour show paper in their holes and ink in their
//!   bodies, matching `Path::contains`, at four scales; a same-direction ring
//!   under nonzero fills its centre (the rule is what opens the hole).
//! - **Nested transforms and clips restore exactly**: every save in a whole
//!   chart-and-gallery render restores the recorder's matrix and clip stack
//!   bit for bit, and a Skia render of a four-deep save, transform, rotate,
//!   scale, clip and path-clip block followed by a full fill equals the fill
//!   alone, pixel for pixel, at device scale 1 and 2.
//! - **Paths scale cleanly** under the M3 viewport at 100%, 125% and 161%
//!   (reached through the view's own keys): the recorded path ops are
//!   identical at every scale (only the view transform changes), and edges
//!   rasterize where the geometry says, within 0.35 px, with an antialiased
//!   transition of at most two pixels.
//! - **M0 glyphs unchanged**: the chart's ops with the gallery hidden are an
//!   exact suffix of the ops with it shown (the gallery is drawn first), and
//!   the gallery's music panel draws the chart's own glyph IDs.
//! - **Reference capture**: the gallery at 100% against the committed
//!   `assets/reference/m4-gallery.png`, with the tolerance in [REFERENCE_TOL].

use crate::chart::{ChartConfig, FixtureChart, IPAD_PORTRAIT};
use crate::gallery::{self, Gallery, GALLERY};
use serde_json::{json, Value};
use stavro_application::View;
use stavro_graphics::recording::{states, top_level_blocks, Op, Surface};
use stavro_graphics::{
    Affine, FillRule, Join, Painter, Path, Point, Rect, Rgba, Stroke, Transform,
};
use stavro_graphics_skia::{decode_image, FontBook, Pixels, RasterSurface};
use std::time::{Duration, Instant};

macro_rules! ensure {
    ($cond:expr, $($fmt:tt)+) => {
        let ok: bool = $cond;
        if !ok {
            return Err(format!($($fmt)+));
        }
    };
}

/// The committed reference capture of the gallery at 100%, device scale 1.
pub const REFERENCE_PNG: &[u8] = include_bytes!("../../assets/reference/m4-gallery.png");

/// Reference tolerance: mean absolute channel difference, and the share of
/// pixels whose largest channel difference exceeds `strong`.
pub struct Tolerance {
    pub mean: f64,
    pub strong: u8,
    pub strong_share: f64,
}

/// The reference is rendered on Linux x86_64. Other targets' CPU raster
/// (SIMD paths, the platform's font scaler for the small labels) may differ
/// by a few levels on antialiased edges and text; a moved or missing shape
/// changes thousands of pixels strongly (the card moved 1 px right differs
/// strongly in 2.7% of pixels, mean 2.4; 1 px down, 4.3%, mean 3.7).
pub const REFERENCE_TOL: Tolerance = Tolerance {
    mean: 1.0,
    strong: 48,
    strong_share: 0.004,
};

const WHITE: Rgba = [255, 255, 255, 255];
const BLACK: Rgba = [0, 0, 0, 255];
/// Viewport scales the joins and holes are checked at.
const SCALES: [f64; 5] = [1., 1.25, 1.610_51, 2., 3.];

fn raster(
    book: &FontBook,
    size: (f64, f64),
    device: f64,
    draw: impl FnOnce(&mut dyn Painter),
) -> Result<Pixels, String> {
    let (w, h) = (
        (size.0 * device).ceil() as u32,
        (size.1 * device).ceil() as u32,
    );
    let mut s = RasterSurface::new(w, h, device).ok_or("raster surface")?;
    s.clear(WHITE);
    {
        let mut p = s.painter(book);
        draw(&mut p);
    }
    let errors = s.take_errors();
    ensure!(errors.is_empty(), "paint errors: {errors:?}");
    Ok(s.pixels())
}

/// Ink darkness of the pixel containing device point `at`, 0 (white) to 1.
fn dark(px: &Pixels, at: Point) -> f64 {
    let [r, g, b, _] = px.get(at.0.floor() as u32, at.1.floor() as u32);
    1. - (f64::from(r) + f64::from(g) + f64::from(b)) / 765.
}

fn scaled(s: f64) -> Transform {
    Transform {
        offset: Point(0., 0.),
        scale: s,
    }
}

/// Joins meet at several scales and angles; a missing join is detected.
fn joins(book: &FontBook) -> Result<Value, String> {
    let (w, len, v) = (20., 40., Point(60., 64.));
    let mut probes = 0;
    for s in SCALES {
        for deg in [90f64, 60.] {
            let half = deg.to_radians() / 2.;
            let u = |sign: f64| Point(v.0 + sign * len * half.sin(), v.1 + len * half.cos());
            let bent = Path::polyline(&[u(-1.), v, u(1.)]);
            let d_bevel = w / 2. * half.sin();
            let d_round = w / 2.;
            let d_miter = w / 2. / half.sin();
            // Outward bisector points up from the vertex.
            let at = |d: f64| Point(v.0 * s, (v.1 - d) * s);
            let all = at(0.5 * d_bevel);
            let mid = at((d_bevel + d_round) / 2.);
            let tip = at((d_round + d_miter) / 2.);
            for join in [Join::Miter, Join::Round, Join::Bevel] {
                let px = raster(book, (120. * s, 120. * s), 1., |p| {
                    p.transform(scaled(s));
                    p.stroke_path(&bent, &Stroke::new(w).join(join), &BLACK.into());
                })?;
                let want = [
                    (all, true),
                    (mid, join != Join::Bevel),
                    (tip, join == Join::Miter),
                ];
                for (i, (pt, inked)) in want.into_iter().enumerate() {
                    let d = dark(&px, pt);
                    let ok = if inked { d > 0.75 } else { d < 0.25 };
                    ensure!(
                        ok,
                        "{join:?} join at {deg}° and {s}x: probe {i} at {pt:?} has darkness {d:.2}, want {}",
                        if inked { "ink" } else { "paper" }
                    );
                    probes += 1;
                }
            }
            // Control: the same two segments as separate subpaths, no join.
            let mut apart = Path::new();
            apart.move_to(u(-1.)).line_to(v).move_to(v).line_to(u(1.));
            let px = raster(book, (120. * s, 120. * s), 1., |p| {
                p.transform(scaled(s));
                p.stroke_path(&apart, &Stroke::new(w), &BLACK.into());
            })?;
            let d = dark(&px, all);
            ensure!(
                d < 0.25,
                "control at {deg}° and {s}x: unjoined segments inked the wedge ({d:.2}): the probe cannot see a missing join"
            );
            probes += 1;
        }
    }
    Ok(json!({ "scales": SCALES, "angles": [90, 60], "width": w, "probes": probes }))
}

/// Holes stay open under even-odd and under nonzero with reversed contours.
fn holes(book: &FontBook) -> Result<Value, String> {
    let star_nz = gallery::star(Point(50., 50.), 40.);
    let star_eo = gallery::star(Point(140., 50.), 40.).with_fill_rule(FillRule::EvenOdd);
    let mut ring_eo = Path::new().with_fill_rule(FillRule::EvenOdd);
    ring_eo
        .add_circle(Point(230., 50.), 30.)
        .add_circle(Point(230., 50.), 15.);
    let mut ring_nz = Path::new();
    ring_nz
        .add_circle(Point(310., 50.), 30.)
        .add_circle(Point(310., 50.), 15.);
    let mut frame = Path::rect(Rect(360., 20., 60., 60.));
    frame.add_path(&Path::rect(Rect(375., 35., 30., 30.)).reversed());
    // (path, probe, inked)
    let probes: Vec<(&Path, Point, bool)> = vec![
        (&star_nz, Point(50., 50.), true),
        (&star_nz, Point(50., 20.), true),
        (&star_eo, Point(140., 50.), false),
        (&star_eo, Point(140., 20.), true),
        (&ring_eo, Point(230., 50.), false),
        (&ring_eo, Point(230., 28.), true),
        (&ring_nz, Point(310., 50.), true),
        (&frame, Point(390., 50.), false),
        (&frame, Point(366., 50.), true),
    ];
    for (path, at, inked) in &probes {
        ensure!(
            path.contains(*at) == *inked,
            "Path::contains({at:?}) is {} under {:?}",
            !inked,
            path.fill_rule
        );
    }
    let mut n = 0;
    for s in SCALES {
        let px = raster(book, (440. * s, 100. * s), 1., |p| {
            p.transform(scaled(s));
            for path in [&star_nz, &star_eo, &ring_eo, &ring_nz, &frame] {
                p.fill_path(path, &BLACK.into());
            }
        })?;
        for (path, at, inked) in &probes {
            let d = dark(&px, Point(at.0 * s, at.1 * s));
            let ok = if *inked { d > 0.75 } else { d < 0.25 };
            ensure!(
                ok,
                "{:?} fill at {s}x: {at:?} has darkness {d:.2}, want {}",
                path.fill_rule,
                if *inked { "ink" } else { "a hole" }
            );
            n += 1;
        }
    }
    Ok(json!({ "scales": SCALES, "probes": n }))
}

/// Every restore returns the recorder's state to the one before its save.
fn balanced(ops: &[Op]) -> Result<usize, String> {
    let after = states(ops);
    let mut stack = Vec::new();
    let mut pairs = 0;
    for (i, op) in ops.iter().enumerate() {
        let before = if i == 0 {
            Default::default()
        } else {
            after[i - 1].clone()
        };
        match op {
            Op::Save | Op::SaveLayer(_) => stack.push(before),
            Op::Restore => {
                let saved = stack.pop().ok_or(format!("op {i}: restore without save"))?;
                ensure!(
                    after[i] == saved,
                    "op {i}: restore gave {:?}, the save had {saved:?}",
                    after[i]
                );
                pairs += 1;
            }
            _ => {}
        }
    }
    ensure!(stack.is_empty(), "{} saves never restored", stack.len());
    ensure!(
        after.last().is_none_or(|s| *s == Default::default()),
        "the pass ends away from the identity state"
    );
    Ok(pairs)
}

fn nested(book: &FontBook) -> Result<Value, String> {
    let chart = FixtureChart::new(&ChartConfig::bundled(IPAD_PORTRAIT.1, 16.), book)
        .map_err(|e| e.to_string())?;
    let mut rec = Surface::default();
    chart.render(&mut rec.painter());
    let pairs = balanced(&rec.ops)?;
    let deep = |p: &mut dyn Painter| {
        p.save();
        p.transform(Transform {
            offset: Point(10., 12.),
            scale: 1.5,
        });
        p.save();
        p.concat(Affine::rotate_about(0.3, Point(40., 40.)));
        p.clip(Rect(5., 5., 70., 50.));
        p.save();
        p.concat(Affine::scale(0.5, 2.).then(Affine::translate(3., -4.)));
        p.clip_path(&Path::circle(Point(60., 20.), 25.));
        p.fill(Rect(-100., -100., 400., 400.), [220, 30, 30, 255]);
        p.save();
        p.clip(Rect(40., 0., 10., 100.));
        p.concat(Affine::translate(7., 7.));
        p.fill_path(&Path::rect(Rect(0., 0., 100., 100.)), &BLACK.into());
        p.restore();
        p.restore();
        p.restore();
        p.restore();
    };
    let after = |p: &mut dyn Painter| {
        p.fill(Rect(0., 0., 160., 120.), [40, 150, 90, 255]);
        p.fill_path(
            &Path::circle(Point(30., 30.), 10.),
            &[24, 84, 160, 255].into(),
        );
    };
    let mut rec = Surface::default();
    deep(&mut rec.painter());
    after(&mut rec.painter());
    balanced(&rec.ops)?;
    for device in [1., 2.] {
        let both = raster(book, (160., 120.), device, |p| {
            deep(p);
            after(p);
        })?;
        let alone = raster(book, (160., 120.), device, after)?;
        let differ = both
            .data
            .chunks(4)
            .zip(alone.data.chunks(4))
            .filter(|(a, b)| a != b)
            .count();
        ensure!(
            differ == 0,
            "device scale {device}: {differ} pixels differ after the nested block restored"
        );
        // Control: without the final restore the fill is clipped.
        let leaky = raster(book, (160., 120.), device, |p| {
            p.save();
            p.clip_path(&Path::circle(Point(60., 20.), 25.));
            after(p);
            p.restore();
        })?;
        ensure!(
            leaky.data != alone.data,
            "control: a clip left in place did not change the pixels"
        );
    }
    Ok(
        json!({ "chart_save_restore_pairs": pairs, "depth": 4, "device_scales": [1, 2], "pixels_differing": 0 }),
    )
}

/// The gallery's ops: the first top-level block (the M5 board's, the M6
/// desk's, the M7 book's, the M8 text card's when the chart has fonts for
/// it, the M9 page's when it is in view, and the chart's own blocks follow
/// it).
fn gallery_ops(ops: &[Op]) -> Result<&[Op], String> {
    match top_level_blocks(ops).as_slice() {
        [gallery, _board, _desk, _book, _chart]
        | [gallery, _board, _desk, _book, _, _chart]
        | [gallery, _board, _desk, _book, _, _, _chart] => Ok(&ops[gallery.clone()]),
        other => Err(format!(
            "expected gallery, board, desk, book, (text), (page) and chart blocks, got {}",
            other.len()
        )),
    }
}

fn key(chart: &mut FixtureChart, k: &str, now: Duration) {
    chart.on_key(k, now);
    chart.on_frame(now);
}

/// Linear interpolation of the 50% coverage crossing along `samples`
/// (coverage at consecutive pixel centres starting at `start`).
fn crossing(samples: &[f64], start: f64) -> Option<(f64, usize)> {
    let partial = samples.iter().filter(|c| **c > 0.1 && **c < 0.9).count();
    let i = samples.windows(2).position(|w| w[0] < 0.5 && w[1] >= 0.5)?;
    let (a, b) = (samples[i], samples[i + 1]);
    Some((start + i as f64 + 0.5 + (0.5 - a) / (b - a), partial))
}

fn scaling(book: &FontBook) -> Result<Value, String> {
    let mut chart = FixtureChart::new(&ChartConfig::bundled(IPAD_PORTRAIT.1, 16.), book)
        .map_err(|e| e.to_string())?;
    let mut t = Duration::from_secs(1);
    key(&mut chart, "i", t); // immediate zoom
    let mut levels = Vec::new();
    let mut reference: Option<Vec<Op>> = None;
    for step in ["", "z", "z+5"] {
        match step {
            "z" => key(&mut chart, "z", t),
            "z+5" => {
                key(&mut chart, "z", t);
                for _ in 0..5 {
                    t += Duration::from_millis(16);
                    key(&mut chart, "+", t);
                }
            }
            _ => {}
        }
        t += Duration::from_millis(16);
        chart.on_frame(t);
        let s = chart.transform().scale;
        let mut rec = Surface::default();
        chart.render(&mut rec.painter());
        let g = gallery_ops(&rec.ops)?.to_vec();
        ensure!(
            matches!(g.get(1), Some(Op::Map(m)) if m.scale == s),
            "{s}: the gallery is not drawn under the view transform"
        );
        // Everything but the view transform is the same at every scale.
        let rest: Vec<Op> = g
            .iter()
            .filter(|o| !matches!(o, Op::Map(_)))
            .cloned()
            .collect();
        match &reference {
            None => reference = Some(rest),
            Some(r) => {
                ensure!(
                    r == &rest,
                    "{s}: the gallery's path ops changed with the zoom"
                );
            }
        }
        levels.push(s);
    }
    ensure!(
        levels[0] == 1. && levels[1] == 1.25 && (levels[2] - 1.610_51).abs() < 1e-9,
        "viewport levels {levels:?}"
    );
    let gallery = chart.gallery().ok_or("no gallery")?;
    let panels = gallery::panels();
    let pad = 8.;
    let mut edges = Vec::new();
    for &s in &levels {
        let px = raster(
            book,
            ((GALLERY.0 + 2. * pad) * s, (GALLERY.1 + 2. * pad) * s),
            1.,
            |p| {
                p.transform(Transform {
                    offset: Point(pad * s, pad * s),
                    scale: s,
                });
                gallery.render(p);
            },
        )?;
        let dev = |x: f64| pad * s + x * s;
        let cover_r = |x: u32, y: u32, ink: u8| {
            let [r, ..] = px.get(x, y);
            (255. - f64::from(r)) / (255. - f64::from(ink))
        };
        // (what, crossing found, expected, partial pixels)
        let mut found = Vec::new();
        // Circle (shapes panel) left edge on a row near its centre.
        let o = Point(panels[0].1 .0, panels[0].1 .1);
        let (c, r) = (Point(o.0 + 34., o.1 + 56.), 20.);
        let row = dev(c.1).floor();
        let dy = row + 0.5 - dev(c.1);
        let x0 = (dev(c.0 - r) - 4.).floor();
        let samples: Vec<f64> = (0..10)
            .map(|i| cover_r(x0 as u32 + i, row as u32, 24))
            .collect();
        let want = dev(c.0) - ((r * s).powi(2) - dy * dy).sqrt();
        found.push(("circle edge", crossing(&samples, x0), want));
        // Rounded rect (shapes panel) left edge, straight part.
        let y = dev(o.1 + 118.).floor();
        let x0 = (dev(o.0 + 12.) - 4.).floor();
        let samples: Vec<f64> = (0..10)
            .map(|i| cover_r(x0 as u32 + i, y as u32, 150))
            .collect();
        found.push(("rounded rect edge", crossing(&samples, x0), dev(o.0 + 12.)));
        // A 9-unit butt-capped stroke (joins panel): its top edge.
        let o = Point(panels[3].1 .0, panels[3].1 .1);
        let x = dev(o.0 + 88.).floor();
        let y0 = (dev(o.1 + 96. - 4.5) - 4.).floor();
        let samples: Vec<f64> = (0..10)
            .map(|i| {
                let [r, ..] = px.get(x as u32, y0 as u32 + i);
                (255. - f64::from(r)) / (255. - 32.)
            })
            .collect();
        found.push(("stroke edge", crossing(&samples, y0), dev(o.1 + 96. - 4.5)));
        for (what, got, want) in found {
            let (at, partial) = got.ok_or(format!("{s}x: no {what} found"))?;
            ensure!(
                (at - want).abs() <= 0.35,
                "{s}x: {what} at {at:.3} px, geometry says {want:.3}"
            );
            ensure!(partial <= 2, "{s}x: {what} blurs over {partial} pixels");
            edges.push(json!({"scale": s, "edge": what, "px": at, "expected": want, "partial_px": partial}));
        }
    }
    Ok(json!({ "viewport_levels": levels, "edges": edges }))
}

fn m0_glyphs(book: &FontBook) -> Result<Value, String> {
    let mut chart = FixtureChart::new(&ChartConfig::bundled(IPAD_PORTRAIT.1, 16.), book)
        .map_err(|e| e.to_string())?;
    let mut shown = Surface::default();
    chart.render(&mut shown.painter());
    chart.set_gallery_shown(false);
    let mut hidden = Surface::default();
    chart.render(&mut hidden.painter());
    ensure!(
        shown.ops.len() > hidden.ops.len() && shown.ops.ends_with(&hidden.ops),
        "the chart's ops change when the gallery is drawn"
    );
    let music_font = ChartConfig::bundled(1., 16.).music_font;
    let ids = |ops: &[Op]| -> Vec<u16> {
        ops.iter()
            .filter_map(|o| match o {
                Op::Text(f, _, g, _) if *f == music_font => Some(g.iter().map(|g| g.id)),
                _ => None,
            })
            .flatten()
            .collect()
    };
    let chart_ids = ids(&hidden.ops);
    let gallery_ids = ids(gallery_ops(&shown.ops)?);
    ensure!(
        chart_ids.len() == 2 && chart_ids == gallery_ids,
        "music glyphs: chart {chart_ids:?}, gallery {gallery_ids:?}"
    );
    Ok(
        json!({ "chart_ops": hidden.ops.len(), "suffix_identical": true, "music_glyphs": chart_ids }),
    )
}

/// Render the gallery at 100%, device scale 1 (the reference capture).
pub fn gallery_pixels(book: &FontBook) -> Result<(Pixels, Duration), String> {
    let chart = FixtureChart::new(&ChartConfig::bundled(IPAD_PORTRAIT.1, 16.), book)
        .map_err(|e| e.to_string())?;
    let gallery: &Gallery = chart.gallery().ok_or("no gallery")?;
    let t0 = Instant::now();
    let px = raster(book, GALLERY, 1., |p| gallery.render(p))?;
    Ok((px, t0.elapsed()))
}

/// The gallery reference capture as PNG bytes (developer tool).
pub fn gallery_png(book: &FontBook) -> Result<Vec<u8>, String> {
    let chart = FixtureChart::new(&ChartConfig::bundled(IPAD_PORTRAIT.1, 16.), book)
        .map_err(|e| e.to_string())?;
    let gallery = chart.gallery().ok_or("no gallery")?;
    let (w, h) = (GALLERY.0 as u32, GALLERY.1 as u32);
    let mut s = RasterSurface::new(w, h, 1.).ok_or("raster surface")?;
    s.clear(WHITE);
    gallery.render(&mut s.painter(book));
    s.encode_png().ok_or_else(|| "PNG encoding failed".into())
}

fn reference(book: &FontBook) -> Result<Value, String> {
    let want = decode_image(REFERENCE_PNG).ok_or("the reference PNG does not decode")?;
    let (got, took) = gallery_pixels(book)?;
    ensure!(
        (want.width, want.height) == (got.width, got.height),
        "reference is {}x{}, render is {}x{}",
        want.width,
        want.height,
        got.width,
        got.height
    );
    let (mut sum, mut strong, mut max) = (0u64, 0usize, 0u8);
    for (a, b) in got.data.chunks(4).zip(want.data.chunks(4)) {
        let mut m = 0;
        for c in 0..4 {
            let d = a[c].abs_diff(b[c]);
            sum += u64::from(d);
            m = m.max(d);
        }
        max = max.max(m);
        strong += usize::from(m > REFERENCE_TOL.strong);
    }
    let n = (got.width * got.height) as usize;
    let mean = sum as f64 / (4 * n) as f64;
    let share = strong as f64 / n as f64;
    ensure!(
        mean <= REFERENCE_TOL.mean && share <= REFERENCE_TOL.strong_share,
        "gallery vs reference: mean |Δ| {mean:.3} (limit {}), {strong} pixels over {} ({:.4}%, limit {}%), max {max}",
        REFERENCE_TOL.mean,
        REFERENCE_TOL.strong,
        share * 100.,
        REFERENCE_TOL.strong_share * 100.
    );
    Ok(json!({
        "size": [got.width, got.height],
        "mean_abs_diff": mean,
        "strong_pixels": strong,
        "max_channel_diff": max,
        "tolerance": {"mean": REFERENCE_TOL.mean, "strong": REFERENCE_TOL.strong, "strong_share": REFERENCE_TOL.strong_share},
        "render_ms": took.as_secs_f64() * 1e3,
    }))
}

/// Run every check; the report carries `"pass": true` when all held.
pub fn run(book: &FontBook) -> Result<Value, String> {
    Ok(json!({
        "schema": 1,
        "joins": joins(book)?,
        "holes": holes(book)?,
        "nested": nested(book)?,
        "scaling": scaling(book)?,
        "m0_glyphs": m0_glyphs(book)?,
        "reference": reference(book)?,
        "pass": true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_interpolates_the_half_coverage_point() {
        let (at, partial) = crossing(&[0., 0., 0.25, 0.75, 1., 1.], 10.).unwrap();
        assert!((at - 13.).abs() < 1e-12, "{at}");
        assert_eq!(partial, 2);
    }
}
