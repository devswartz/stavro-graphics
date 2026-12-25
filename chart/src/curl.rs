//! Page-curl mathematics (M7), kept in the demo: a cylinder model that
//! turns a flat page into two ordinary [Mesh]es (front and back) and an
//! outline path, which any [stavro_graphics::Painter] draws with
//! `draw_mesh` and `fill_path`. The library knows nothing about curls.
//!
//! # Model
//!
//! The page lies flat in its own units, `x` from the spine (0) to the free
//! edge (`width`), `y` down. A fold line with unit normal `n` (pointing
//! toward the free edge) passes through `origin`. A page point `q` at signed
//! distance `s = (q - origin) · n` from the line:
//!
//! - `s <= 0` stays flat (front up);
//! - `0 < s < πR` wraps around a cylinder of radius `R` lying on the page
//!   along the fold line: it is seen at `u = R sin(s/R)` from the line, at
//!   height `R (1 - cos(s/R))`; the front faces the viewer while
//!   `s <= πR/2`, the back beyond;
//! - `s >= πR` lies flat on top, back up, at `u = πR - s`.
//!
//! Positions keep their component along the fold line. Seen from above,
//! the back is the front mirrored across the fold, so a back face needs no
//! texture flip: its texture coordinates are the page's own.
//!
//! A grab at page point `G` dragged to `P` sets `n = (G - P) / |G - P|` and
//! the line so that `G` lands exactly on `P`: `s_G - u(s_G) = |G - P|`,
//! which is monotonic in `s_G` and solved by bisection. The grabbed point
//! therefore follows the pointer exactly in the model; the mesh is exact
//! on the flat parts and within [CHORD_TOLERANCE] on the cylinder.

pub use crate::board::snap;
use stavro_graphics::{Mesh, Path, Point, Rgba};
use std::f64::consts::PI;

/// Cylinder strips per face: each strip is flat between two lines of
/// constant `s`.
pub const STRIPS: usize = 12;
/// Worst distance between the cylinder and its strips for radius `r`:
/// the sagitta of one strip, `r (1 - cos(π / (4 STRIPS)))`.
pub fn chord_tolerance(r: f64) -> f64 {
    r * (1. - (PI / (4. * STRIPS as f64)).cos())
}
/// An upper bound of [chord_tolerance] for the demo's radius (36 page
/// units gives 0.077).
pub const CHORD_TOLERANCE: f64 = 0.08;

fn dot(a: Point, b: Point) -> f64 {
    a.0 * b.0 + a.1 * b.1
}
fn add(a: Point, b: Point, k: f64) -> Point {
    Point(a.0 + b.0 * k, a.1 + b.1 * k)
}

/// One fold of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curl {
    /// A point on the fold line, page units.
    pub origin: Point,
    /// Unit normal of the fold line toward the curled part.
    pub normal: Point,
    pub radius: f64,
}

/// Which side of the paper is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Front,
    Back,
}

/// Where a page point is seen and how high it lies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mapped {
    pub at: Point,
    pub height: f64,
    pub face: Face,
    /// Distance from the fold line before bending.
    pub s: f64,
}

/// Seen distance from the fold line and height for a page distance `s`.
fn bend(s: f64, r: f64) -> (f64, f64) {
    if s <= 0. {
        (s, 0.)
    } else if s < PI * r {
        (r * (s / r).sin(), r * (1. - (s / r).cos()))
    } else {
        (PI * r - s, 2. * r)
    }
}

impl Curl {
    /// The fold that carries page point `grab` to `pointer`, or `None`
    /// when they coincide (the page lies flat). A radius of 0 is a sharp
    /// fold: the curled part lies flat, mirrored across the fold line.
    pub fn solve(grab: Point, pointer: Point, radius: f64) -> Option<Curl> {
        let d = Point(grab.0 - pointer.0, grab.1 - pointer.1);
        let len = d.0.hypot(d.1);
        // NaN fails both tests.
        if !(len > 1e-9 && radius >= 0.) || !len.is_finite() || !radius.is_finite() {
            return None;
        }
        let n = Point(d.0 / len, d.1 / len);
        // s - u(s) = len, increasing in s; the root lies in [0, (len + πR) / 2].
        let (mut lo, mut hi) = (0., (len + PI * radius) / 2.);
        for _ in 0..100 {
            let mid = 0.5 * (lo + hi);
            if mid - bend(mid, radius).0 < len {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let s = 0.5 * (lo + hi);
        Some(Curl {
            origin: add(grab, n, -s),
            normal: n,
            radius,
        })
    }

    fn along(&self) -> Point {
        Point(-self.normal.1, self.normal.0)
    }

    pub fn s(&self, q: Point) -> f64 {
        dot(Point(q.0 - self.origin.0, q.1 - self.origin.1), self.normal)
    }

    /// Where page point `q` is seen.
    pub fn map(&self, q: Point) -> Mapped {
        let s = self.s(q);
        let (u, height) = bend(s, self.radius);
        Mapped {
            at: add(q, self.normal, u - s),
            height,
            face: if s <= PI * self.radius / 2. {
                Face::Front
            } else {
                Face::Back
            },
            s,
        }
    }

    /// The topmost page point seen at `at` on a page of `size`, if any.
    pub fn hit(&self, at: Point, size: (f64, f64)) -> Option<Mapped> {
        let r = self.radius;
        let v = Point(at.0 - self.origin.0, at.1 - self.origin.1);
        let (u, t) = (dot(v, self.normal), dot(v, self.along()));
        let mut candidates = Vec::with_capacity(2);
        if u <= 0. {
            candidates.push(PI * r - u);
        }
        if r > 0. && (0. ..=r).contains(&u) {
            let a = (u / r).asin();
            candidates.push(r * (PI - a));
            candidates.push(r * a);
        }
        if u <= 0. {
            candidates.push(u);
        }
        candidates.into_iter().find_map(|s| {
            let q = add(add(self.origin, self.normal, s), self.along(), t);
            let inside = q.0 >= 0. && q.1 >= 0. && q.0 <= size.0 && q.1 <= size.1;
            inside.then(|| Mapped { s, ..self.map(q) })
        })
    }

    /// Where the seen page ends toward the free side: the cylinder's
    /// silhouette, `R` from the fold line, on the 1/1024 grid the mesh
    /// vertices use. Shadows start here.
    pub fn silhouette(&self) -> Point {
        let p = add(self.origin, self.normal, self.radius);
        Point(snap(p.0), snap(p.1))
    }
}

/// The two faces of a curled page, ready to draw: positions in page units,
/// texture coordinates in the page image's units.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sheet {
    /// The flat part and the rising half of the cylinder, front up,
    /// shaded darker toward the silhouette.
    pub front: Mesh,
    /// The falling half of the cylinder and the flap lying back up, drawn
    /// after the front (its triangles run from low to high).
    pub back: Mesh,
    /// The back's outline as one path (each back polygon a contour with
    /// the same winding), for its paper fill, shading and shadow.
    pub back_outline: Path,
}

/// Brightness of the front at distance `s` (1 flat, darker where the
/// cylinder turns away), and of the back (lit, a little darker at the turn).
fn shade(face: Face, s: f64, r: f64) -> Rgba {
    let k = match face {
        Face::Front if s > 0. => 1. - 0.32 * (s / r).sin(),
        Face::Front => 1.,
        Face::Back if s < PI * r => 0.86 + 0.14 * (1. - (s / r).sin()),
        Face::Back => 1.,
    };
    let v = (255. * k).round() as u8;
    [v, v, v, 255]
}

/// Clip a convex polygon to the half-plane `s(q) >= lo` (or `<= hi`).
fn clip(poly: &[Point], f: impl Fn(Point) -> f64) -> Vec<Point> {
    let mut out = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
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

/// Build the front and back meshes of a page of `size` (page units) under
/// `curl`. `tex` converts page units to image units. The page is cut along
/// lines of constant `s` into the flat part, [STRIPS] strips per half of
/// the cylinder and the flat flap; each piece is a convex polygon fanned
/// into triangles, so faces and the silhouette are exact.
pub fn sheet(curl: &Curl, size: (f64, f64), tex: f64) -> Sheet {
    let r = curl.radius;
    let page = [
        Point(0., 0.),
        Point(size.0, 0.),
        Point(size.0, size.1),
        Point(0., size.1),
    ];
    // Cut positions along s: flat | rising strips | falling strips | flap.
    let half = PI * r / 2.;
    let mut cuts = vec![f64::NEG_INFINITY, 0.];
    if r > 1e-9 {
        for i in 1..=2 * STRIPS {
            cuts.push(half * i as f64 / STRIPS as f64);
        }
    }
    cuts.push(f64::INFINITY);
    let mut sheet = Sheet::default();
    for w in cuts.windows(2) {
        let (lo, hi) = (w[0], w[1]);
        let mut poly = page.to_vec();
        if lo.is_finite() {
            poly = clip(&poly, |q| curl.s(q) - lo);
        }
        if hi.is_finite() {
            poly = clip(&poly, |q| hi - curl.s(q));
        }
        if poly.len() < 3 || signed_area(&poly).abs() < 1e-9 {
            continue;
        }
        let face = if lo >= half - 1e-9 && lo.is_finite() {
            Face::Back
        } else {
            Face::Front
        };
        let mesh = match face {
            Face::Front => &mut sheet.front,
            Face::Back => &mut sheet.back,
        };
        let base = mesh.positions.len();
        if base + poly.len() > Mesh::MAX_VERTICES {
            continue;
        }
        let colors = mesh.colors.get_or_insert_with(Vec::new);
        let mut seen = Vec::with_capacity(poly.len());
        for q in &poly {
            let m = curl.map(*q);
            let at = Point(snap(m.at.0), snap(m.at.1));
            mesh.positions.push(at);
            mesh.texcoords.push(Point(snap(q.0 * tex), snap(q.1 * tex)));
            colors.push(shade(face, m.s, r));
            seen.push(at);
        }
        for i in 1..poly.len() - 1 {
            mesh.indices
                .extend([base, base + i, base + i + 1].map(|v| v as u16));
        }
        if face == Face::Back {
            // One winding for every contour: the union fills once.
            if signed_area(&seen) < 0. {
                seen.reverse();
            }
            sheet.back_outline.add_polygon(&seen);
        }
    }
    sheet
}

/// The back of a curled page as one closed contour: what
/// [Sheet::back_outline] covers with a contour per strip. The page's edges
/// over the falling half of the cylinder are single cubics (they follow a
/// quarter sine; the fit is within 0.001 radii), so it has 8 verbs at most.
/// Skia's GPU backend triangulates a simple path of up to 10 verbs, and
/// draws a longer concave one through a mask as large as the path.
pub(crate) fn back_contour(curl: &Curl, size: (f64, f64)) -> Path {
    let r = curl.radius;
    let (half, turn) = (PI * r / 2., PI * r);
    let page = [
        Point(0., 0.),
        Point(size.0, 0.),
        Point(size.0, size.1),
        Point(0., size.1),
    ];
    let poly = clip(&page, |q| curl.s(q) - half);
    let snapped = |p: Point| Point(snap(p.0), snap(p.1));
    let at = |q: Point| snapped(curl.map(q).at);
    let mut path = Path::new();
    if poly.len() < 3 || signed_area(&poly).abs() < 1e-9 {
        return path;
    }
    let first = at(poly[0]);
    path.move_to(first);
    let mut last = first;
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        let (sa, sb) = (curl.s(a), curl.s(b));
        // Where the edge leaves the cylinder for the flat flap.
        let cut = ((sa < turn) != (sb < turn)).then(|| {
            let t = (turn - sa) / (sb - sa);
            Point(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        });
        for (from, to) in match cut {
            Some(m) => [Some((a, m)), Some((m, b))],
            None => [Some((a, b)), None],
        }
        .into_iter()
        .flatten()
        {
            let end = at(to);
            if end == last {
                continue;
            }
            let (s0, s1) = (curl.s(from), curl.s(to));
            let bent = s0.min(s1) < turn - 1e-6 && (s1 - s0).abs() > 1e-6;
            if bent {
                // The tangents at both ends, and handles that carry the
                // cubic's middle through the curve's.
                let (t0, t1) = (s0 / r, s1 / r);
                let h = 8. / 3. * (((t0 + t1) / 2.).sin() - (t0.sin() + t1.sin()) / 2.)
                    / (t0.cos() - t1.cos());
                let along = curl.along();
                let per = dot(Point(to.0 - from.0, to.1 - from.1), along) / (t1 - t0);
                let handle = |t: f64, h: f64| {
                    let p = add(Point(0., 0.), along, per * h);
                    add(p, curl.normal, r * t.cos() * h)
                };
                let (p0, p1) = (curl.map(from).at, curl.map(to).at);
                let c0 = snapped(add(p0, handle(t0, h), 1.));
                let c1 = snapped(add(p1, handle(t1, h), -1.));
                path.cubic_to(c0, c1, end);
            } else if end != first {
                path.line_to(end);
            }
            last = end;
        }
    }
    path.close();
    path
}

/// The convex hull of `points`, grown by `by` with round corners.
pub(crate) fn grown_hull(points: &[Point], by: f64) -> Path {
    let mut p = points.to_vec();
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    p.dedup();
    let mut path = Path::new();
    if p.len() < 3 {
        return path;
    }
    // Andrew's monotone chain, dropping points that hardly bend it: the
    // hull stays strictly convex in single precision.
    let mut hull: Vec<Point> = Vec::with_capacity(p.len());
    let mut chain = |points: &mut dyn Iterator<Item = &Point>| {
        let start = hull.len();
        for &c in points {
            while hull.len() >= start + 2 {
                let (a, b) = (hull[hull.len() - 2], hull[hull.len() - 1]);
                let (u, v) = (Point(b.0 - a.0, b.1 - a.1), Point(c.0 - b.0, c.1 - b.1));
                let across = u.0 * v.1 - u.1 * v.0;
                if across > 0.02 * (u.0 + v.0).hypot(u.1 + v.1) {
                    break;
                }
                hull.pop();
            }
            hull.push(c);
        }
        hull.pop();
    };
    chain(&mut p.iter());
    chain(&mut p.iter().rev());
    if hull.len() < 3 {
        return path;
    }
    let n = hull.len();
    let dirs: Vec<Point> = (0..n)
        .map(|i| {
            let (a, b) = (hull[i], hull[(i + 1) % n]);
            let l = (b.0 - a.0).hypot(b.1 - a.1);
            Point((b.0 - a.0) / l, (b.1 - a.1) / l)
        })
        .collect();
    let snapped = |p: Point| Point(snap(p.0), snap(p.1));
    for i in 0..n {
        // The corner between the edges that arrive in `u` and leave in `v`.
        let (at, u, v) = (hull[i], dirs[(i + n - 1) % n], dirs[i]);
        let (nu, nv) = (Point(u.1, -u.0), Point(v.1, -v.0));
        let angle = (u.0 * v.1 - u.1 * v.0).atan2(dot(u, v));
        let mut to = |p: Point| {
            if path.is_empty() {
                path.move_to(p);
            } else {
                path.line_to(p);
            }
        };
        if angle < 0.4 {
            // A round corner this blunt is a point.
            let mid = Point(nu.0 + nv.0, nu.1 + nv.1);
            to(snapped(add(at, mid, by / (1. + dot(u, v)))));
            continue;
        }
        let (a, b) = (add(at, nu, by), add(at, nv, by));
        let h = by * 4. / 3. * (angle / 4.).tan();
        to(snapped(a));
        path.cubic_to(snapped(add(a, u, h)), snapped(add(b, v, -h)), snapped(b));
    }
    path.close();
    path
}

fn signed_area(p: &[Point]) -> f64 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        / 2.
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f64, f64) = (384., 412.8);
    const R: f64 = 36.;

    fn close(a: Point, b: Point, tol: f64) -> bool {
        (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol
    }

    #[test]
    fn the_grabbed_point_lands_on_the_pointer() {
        let grab = Point(380., 300.);
        for pointer in [
            Point(379., 300.),
            Point(350., 290.),
            Point(200., 250.),
            Point(20., 330.),
            Point(-300., 300.),
            Point(-700., 380.),
        ] {
            let c = Curl::solve(grab, pointer, R).unwrap();
            let m = c.map(grab);
            assert!(close(m.at, pointer, 1e-9), "{pointer:?} -> {m:?}");
            // The hit test finds the grabbed point again (it is on top).
            let h = c.hit(pointer, SIZE).unwrap();
            assert!(close(h.at, pointer, 1e-9));
            assert!((h.s - m.s).abs() < 1e-6, "{h:?} vs {m:?}");
        }
        assert_eq!(Curl::solve(grab, grab, R), None);
    }

    #[test]
    fn the_mesh_carries_the_grab_within_the_chord_tolerance() {
        assert!(
            chord_tolerance(R) <= CHORD_TOLERANCE,
            "{}",
            chord_tolerance(R)
        );
        let grab = Point(380., 120.);
        for pointer in [Point(370., 118.), Point(300., 110.), Point(100., 140.)] {
            let c = Curl::solve(grab, pointer, R).unwrap();
            let s = sheet(&c, SIZE, 1. / 1.6);
            let t = Point(grab.0 / 1.6, grab.1 / 1.6);
            let mut all = s.front.clone();
            let base = all.positions.len() as u16;
            all.positions.extend(&s.back.positions);
            all.texcoords.extend(&s.back.texcoords);
            all.indices.extend(s.back.indices.iter().map(|i| i + base));
            all.colors = None;
            let at = all.locate(t).unwrap();
            let tol = CHORD_TOLERANCE + 2. / 1024.;
            assert!(
                close(at, pointer, tol),
                "{pointer:?}: mesh puts it at {at:?}"
            );
            assert_eq!(s.front.validate(), Ok(()));
            assert_eq!(s.back.validate(), Ok(()));
        }
    }

    #[test]
    fn a_sharp_fold_mirrors_the_page_across_the_line() {
        let c = Curl::solve(Point(240., 50.), Point(-240., 50.), 0.).unwrap();
        assert_eq!(c.origin, Point(0., 50.));
        let s = sheet(&c, (240., 258.), 1.);
        assert!(s.front.is_empty());
        assert_eq!(s.back.len(), 4);
        for (at, t) in s.back.positions.iter().zip(&s.back.texcoords) {
            assert_eq!(*at, Point(-t.0, t.1));
        }
        let h = c.hit(Point(-200., 30.), (240., 258.)).unwrap();
        assert!(close(h.at, Point(-200., 30.), 1e-9) && h.face == Face::Back);
    }

    #[test]
    fn faces_split_at_the_top_of_the_cylinder_and_the_back_is_mirrored() {
        let c = Curl::solve(Point(384., 200.), Point(184., 200.), R).unwrap();
        assert_eq!(c.normal, Point(1., 0.));
        // A point on the flap: seen left of where it was, back up.
        let q = Point(380., 200.);
        let m = c.map(q);
        assert_eq!(m.face, Face::Back);
        assert!(m.at.0 < q.0);
        // Mirror: moving right on the page moves left on the flap.
        let m2 = c.map(Point(370., 200.));
        assert!(m2.at.0 > m.at.0);
        let s = sheet(&c, SIZE, 1.);
        assert!(!s.front.is_empty() && !s.back.is_empty());
        // Every back vertex is at least a half cylinder from the line.
        let half = PI * R / 2.;
        for t in &s.back.texcoords {
            assert!(c.s(*t) >= half - 1e-2, "{t:?}");
        }
        for t in &s.front.texcoords {
            assert!(c.s(*t) <= half + 1e-2, "{t:?}");
        }
        assert!(!s.back_outline.is_empty());
    }

    /// Folds over a page of [SIZE], upright to steep, wide and nearly shut.
    fn folds() -> Vec<Curl> {
        let mut out = vec![];
        for grab in [Point(364., 250.), Point(380., 20.), Point(200., 400.)] {
            for x in [-380., -250., -100., 20., 150., 300.] {
                for dy in [-200., -60., -8., 0., 15., 90., 200.] {
                    for r in [0., 6., 22.] {
                        let to = Point(x, grab.1 + dy);
                        out.extend(Curl::solve(grab, to, r));
                    }
                }
            }
        }
        out
    }

    #[test]
    fn the_back_contour_is_short_and_covers_what_the_strips_cover() {
        let (mut inside, mut outside) = (0, 0);
        for c in folds() {
            let s = sheet(&c, SIZE, 1.);
            let one = back_contour(&c, SIZE);
            assert_eq!(one.is_empty(), s.back_outline.is_empty(), "{c:?}");
            // What Skia triangulates directly.
            assert!(one.verbs.len() <= 10, "{} verbs: {c:?}", one.verbs.len());
            let edges: Vec<_> = one.flatten(0.01);
            let near = |p: Point| {
                edges.iter().any(|k| {
                    (0..k.points.len()).any(|i| {
                        let (a, b) = (k.points[i], k.points[(i + 1) % k.points.len()]);
                        let d = Point(b.0 - a.0, b.1 - a.1);
                        let l = dot(d, d).max(1e-12);
                        let t = (dot(Point(p.0 - a.0, p.1 - a.1), d) / l).clamp(0., 1.);
                        let q = add(a, d, t);
                        (p.0 - q.0).hypot(p.1 - q.1) < 0.15
                    })
                })
            };
            for i in 0..40 {
                for j in 0..40 {
                    let p = Point(-420. + 21.3 * i as f64, -220. + 21.7 * j as f64);
                    // The strips' seams are edges to `contains` as well.
                    let strips = s.back_outline.contains(p);
                    if strips != one.contains(p) {
                        assert!(near(p), "{p:?} strips {strips}: {c:?}");
                    }
                    if strips {
                        inside += 1;
                    } else {
                        outside += 1;
                    }
                }
            }
        }
        assert!(inside > 1000 && outside > 1000, "{inside} {outside}");
    }

    #[test]
    fn the_grown_hull_is_convex_and_clears_the_back_by_its_growth() {
        for c in folds() {
            let s = sheet(&c, SIZE, 1.);
            if s.back.is_empty() {
                continue;
            }
            let hull = grown_hull(&s.back.positions, 5.);
            let k = &hull.flatten(0.01)[0].points;
            let n = k.len();
            for i in 0..n {
                let (a, b) = (k[i], k[(i + 1) % n]);
                let d = Point(b.0 - a.0, b.1 - a.1);
                let l = dot(d, d).sqrt();
                if l < 1e-3 {
                    continue;
                }
                for p in &s.back.positions {
                    let away = (d.0 * (p.1 - a.1) - d.1 * (p.0 - a.0)) / l;
                    assert!(away > 4.9, "{away} from {p:?}: {c:?}");
                }
            }
        }
    }
}
