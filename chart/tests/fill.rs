//! How many pixels the M10 suite's frames fill, counted from the painter
//! calls: the cost a software GPU (SwiftShader on the web CI runners) pays,
//! without a clock.
#![forbid(unsafe_code)]

use stavro_application::View;
use stavro_graphics::recording::{states, Clip, Op, Surface};
use stavro_graphics::{Affine, Path, Point, Rect, Verb};
use stavro_graphics_chart::chart::FixtureChart;
use stavro_graphics_chart::perf_check::{self, CpuHost, Loss, Memory, PerfHost, Target};
use stavro_graphics_skia::{fonts::bundled, OffscreenStats, Pixels};
use std::collections::BTreeMap;

/// Keep the part of `poly` where `f` is not negative.
fn cut(poly: &[Point], f: impl Fn(Point) -> f64) -> Vec<Point> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        let (fa, fb) = (f(a), f(b));
        if fa >= 0. {
            out.push(a);
        }
        if (fa >= 0.) != (fb >= 0.) {
            let t = fa / (fa - fb);
            out.push(Point(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    }
    out
}

/// The area of `poly` inside `r`.
fn area(poly: &[Point], r: Rect) -> f64 {
    let p = cut(poly, |q| q.0 - r.0);
    let p = cut(&p, |q| r.0 + r.2 - q.0);
    let p = cut(&p, |q| q.1 - r.1);
    let p = cut(&p, |q| r.1 + r.3 - q.1);
    let cross = |(i, a): (usize, &Point)| {
        let b = p[(i + 1) % p.len()];
        a.0 * b.1 - b.0 * a.1
    };
    p.iter().enumerate().map(cross).sum::<f64>().abs() / 2.
}

fn corners(Rect(x, y, w, h): Rect, m: Affine) -> [Point; 4] {
    [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|(x, y)| m.apply(Point(x, y)))
}

/// A path's contours as polygons (curves by their control points).
fn contours(path: &Path, m: Affine) -> Vec<Vec<Point>> {
    let mut out: Vec<Vec<Point>> = vec![];
    for v in &path.verbs {
        match *v {
            Verb::Move(p) => out.push(vec![p]),
            Verb::Line(p) => out.last_mut().unwrap().push(p),
            Verb::Quad(a, p) => out.last_mut().unwrap().extend([a, p]),
            Verb::Cubic(a, b, p) => out.last_mut().unwrap().extend([a, b, p]),
            Verb::Close => {}
        }
    }
    for c in &mut out {
        c.iter_mut().for_each(|p| *p = m.apply(*p));
    }
    out
}

/// Pixels each kind of op fills in one frame of `view`.
fn fill(ops: &[Op], view: Rect) -> BTreeMap<&'static str, f64> {
    let mut out = BTreeMap::new();
    for (op, s) in ops.iter().zip(states(ops)) {
        let m = s.matrix;
        let clip = s.clips.iter().fold(view, |c, k| match k {
            Clip::Rect(m, r) => {
                let q = corners(*r, *m);
                let (x0, y0) = (c.0.max(q[0].0.min(q[2].0)), c.1.max(q[0].1.min(q[2].1)));
                let x1 = (c.0 + c.2).min(q[0].0.max(q[2].0));
                let y1 = (c.1 + c.3).min(q[0].1.max(q[2].1));
                Rect(x0, y0, (x1 - x0).max(0.), (y1 - y0).max(0.))
            }
            Clip::Path(..) => c,
        });
        let k = m.determinant().abs().sqrt();
        let paths = |p: &Path| contours(p, m).iter().map(|c| area(c, clip)).sum::<f64>();
        let (name, px) = match op {
            Op::Fill(r, c) if c[3] == 255 => ("fill", area(&corners(*r, m), clip)),
            Op::Fill(r, _) => ("fill, blended", area(&corners(*r, m), clip)),
            Op::Image(_, _, d, a) if *a == 1. => ("image", area(&corners(*d, m), clip)),
            Op::Image(_, _, d, _) => ("image, blended", area(&corners(*d, m), clip)),
            Op::Mesh(_, mesh, a) => {
                let tri = |t: &[u16]| {
                    area(
                        &[0, 1, 2].map(|i| m.apply(mesh.positions[t[i] as usize])),
                        clip,
                    )
                };
                let px = mesh.indices.chunks(3).map(tri).sum();
                (if *a == 1. { "mesh" } else { "mesh, blended" }, px)
            }
            Op::FillPath(p, _) => ("path", paths(p)),
            Op::StrokePath(p, st, _) => {
                let length = |c: &Vec<Point>| {
                    let d = |(i, a): (usize, &Point)| {
                        let b = c[(i + 1) % c.len()];
                        (a.0 - b.0).hypot(a.1 - b.1)
                    };
                    c.iter().enumerate().map(d).sum::<f64>()
                };
                let l: f64 = contours(p, m).iter().map(length).sum();
                ("stroke", l * st.width * k)
            }
            _ => continue,
        };
        *out.entry(name).or_default() += px;
    }
    out
}

/// The headless CPU host, with every frame's fill counted beside it.
struct Counting<'a> {
    inner: CpuHost<'a>,
    size: (f64, f64),
    /// Per frame: turning a page or not, view pixels, pixels by op.
    frames: Vec<(bool, f64, BTreeMap<&'static str, f64>)>,
}

impl PerfHost for Counting<'_> {
    fn target(&self) -> Option<Target> {
        None
    }
    fn description(&self) -> String {
        self.inner.description()
    }
    fn device_scale(&self) -> f64 {
        1.
    }
    fn resize(&mut self, w: f64, h: f64) -> Result<(), String> {
        self.size = (w, h);
        self.inner.resize(w, h)
    }
    fn present(&mut self, chart: &mut FixtureChart) -> Result<(), String> {
        self.inner.present(chart)?;
        let mut s = Surface::default();
        chart.render(&mut s.painter());
        let turning = s.ops.iter().any(|o| matches!(o, Op::Mesh(..)));
        let view = Rect(0., 0., self.size.0, self.size.1);
        let px = fill(&s.ops, view);
        self.frames.push((turning, view.2 * view.3, px));
        Ok(())
    }
    fn capture(&mut self, chart: &mut FixtureChart) -> Result<Pixels, String> {
        self.inner.capture(chart)
    }
    fn lose(&mut self) -> Result<Loss, String> {
        self.inner.lose()
    }
    fn memory(&mut self) -> Memory {
        self.inner.memory()
    }
    fn offscreen_stats(&self) -> OffscreenStats {
        self.inner.offscreen_stats()
    }
}

#[test]
fn a_frame_fills_little_more_than_its_view() {
    let book = bundled::book().unwrap();
    let mut host = Counting {
        inner: CpuHost::new(&book, 1., None, "fill", Box::new(|| None)),
        size: perf_check::VIEW,
        frames: vec![],
    };
    let report = perf_check::run(&mut host, &book, 1).unwrap();
    assert_eq!(report["failures"].as_array().map(Vec::len), Some(0));
    let views = |turning: bool| {
        let of: Vec<_> = host.frames.iter().filter(|f| f.0 == turning).collect();
        let sum: f64 = of
            .iter()
            .map(|(_, v, px)| px.values().sum::<f64>() / v)
            .sum();
        println!(
            "turning {turning}: {} frames, {}",
            of.len(),
            sum / of.len() as f64
        );
        for name in [
            "fill",
            "image",
            "image, blended",
            "mesh",
            "mesh, blended",
            "path",
            "stroke",
        ] {
            let px: f64 = of
                .iter()
                .filter_map(|(_, v, px)| Some(px.get(name)? / v))
                .sum();
            println!("  {name}: {:.3}", px / of.len() as f64);
        }
        sum / of.len() as f64
    };
    // The background and the pages on it.
    let still = views(false);
    assert!(still < 2.05, "{still} views filled a frame");
    // A turning sheet adds its own area, not that of the pages it hides:
    // drawing those too made it 3.2.
    let turning = views(true);
    assert!(turning < 2.6, "{turning} views filled a turning frame");
    // Skia's GPU backend draws a stroked outline, or a path of many contours,
    // through a mask as large as the path, rasterized and uploaded every
    // frame. No fold needs one, upright (every key turn) or slanted (a drag).
    let turns = || host.frames.iter().filter(|f| f.0);
    let stroked = turns().filter(|f| f.2.contains_key("stroke")).count();
    println!("{stroked} of {} turning frames stroke", turns().count());
    assert!(turns().any(|f| f.2.contains_key("path")), "no slanted fold");
    assert_eq!(stroked, 0, "turning frames stroke an outline");
}
