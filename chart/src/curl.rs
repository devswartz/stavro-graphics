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
}
