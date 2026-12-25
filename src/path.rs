//! Vector paths (M4): a portable [Path] value, its [FillRule], [Stroke]
//! styles, [Paint] (solid colour and linear or radial gradients) and the
//! general [Affine] map behind rotation.
//!
//! Everything here is plain data. A path is a list of [Verb]s whose points
//! are in the painter's current logical coordinates; arcs, circles,
//! ellipses and rounded rectangles are appended as cubic Béziers when they
//! are built, so a backend draws only move, line, quad, cubic and close, and
//! the recorder can compare geometry exactly. [Path::map_points] and
//! [Path::flatten] give later passes (a deformation, M7) every point without
//! a mesh API.
//!
//! A path is passed to the painter whole ([Painter::fill_path],
//! [Painter::stroke_path], [Painter::clip_path]): one call per shape, never
//! one per segment.
//!
//! [Painter::fill_path]: crate::Painter::fill_path
//! [Painter::stroke_path]: crate::Painter::stroke_path
//! [Painter::clip_path]: crate::Painter::clip_path

use crate::{Point, Rect, Rgba, Transform};

/// A 2D affine map: `x' = a x + c y + e`, `y' = b x + d y + f`.
///
/// Composition follows the painter: [Painter::concat] with `m` makes a
/// child point `p` map to `current(m(p))`.
///
/// [Painter::concat]: crate::Painter::concat
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    /// Coefficient of x in `x'`.
    pub a: f64,
    /// Coefficient of x in `y'`.
    pub b: f64,
    /// Coefficient of y in `x'`.
    pub c: f64,
    /// Coefficient of y in `y'`.
    pub d: f64,
    /// Translation added to `x'`.
    pub e: f64,
    /// Translation added to `y'`.
    pub f: f64,
}

impl Affine {
    /// The map that leaves every point where it is.
    pub const IDENTITY: Affine = Affine {
        a: 1.,
        b: 0.,
        c: 0.,
        d: 1.,
        e: 0.,
        f: 0.,
    };

    /// Translation by `(dx, dy)`.
    pub fn translate(dx: f64, dy: f64) -> Affine {
        Affine {
            e: dx,
            f: dy,
            ..Affine::IDENTITY
        }
    }

    /// Scaling about the origin by `sx` horizontally and `sy` vertically.
    pub fn scale(sx: f64, sy: f64) -> Affine {
        Affine {
            a: sx,
            d: sy,
            ..Affine::IDENTITY
        }
    }

    /// Rotation by `radians` about the origin. With y pointing down, a
    /// positive angle turns clockwise on screen (x towards y).
    pub fn rotate(radians: f64) -> Affine {
        let (s, c) = radians.sin_cos();
        Affine {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: 0.,
            f: 0.,
        }
    }

    /// Rotation by `radians` about `center`.
    pub fn rotate_about(radians: f64, center: Point) -> Affine {
        Affine::translate(-center.0, -center.1)
            .then(Affine::rotate(radians))
            .then(Affine::translate(center.0, center.1))
    }

    /// `self` first, then `outer`: `outer(self(p))`.
    pub fn then(self, outer: Affine) -> Affine {
        let m = outer;
        Affine {
            a: m.a * self.a + m.c * self.b,
            b: m.b * self.a + m.d * self.b,
            c: m.a * self.c + m.c * self.d,
            d: m.b * self.c + m.d * self.d,
            e: m.a * self.e + m.c * self.f + m.e,
            f: m.b * self.e + m.d * self.f + m.f,
        }
    }

    /// The image of a point.
    pub fn apply(self, Point(x, y): Point) -> Point {
        Point(
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// Apply the linear part only (no translation).
    pub fn apply_vector(self, Point(x, y): Point) -> Point {
        Point(self.a * x + self.c * y, self.b * x + self.d * y)
    }

    /// `a d - b c`: zero when the map is singular, negative when it mirrors.
    pub fn determinant(self) -> f64 {
        self.a * self.d - self.b * self.c
    }

    /// Whether all six coefficients are finite.
    pub fn is_finite(self) -> bool {
        [self.a, self.b, self.c, self.d, self.e, self.f]
            .iter()
            .all(|v| v.is_finite())
    }

    /// The inverse map, or `None` when the map is singular or not finite.
    pub fn invert(self) -> Option<Affine> {
        let det = self.determinant();
        if !(det.is_finite() && det != 0.) || !self.is_finite() {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Affine {
            a,
            b,
            c,
            d,
            e: -(a * self.e + c * self.f),
            f: -(b * self.e + d * self.f),
        })
    }
}

impl Default for Affine {
    fn default() -> Self {
        Affine::IDENTITY
    }
}

impl From<Transform> for Affine {
    fn from(t: Transform) -> Self {
        Affine {
            a: t.scale,
            b: 0.,
            c: 0.,
            d: t.scale,
            e: t.offset.0,
            f: t.offset.1,
        }
    }
}

/// One path command. Every point is absolute, in the painter's current
/// logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verb {
    /// Start a new subpath.
    Move(Point),
    /// A straight segment to the end point.
    Line(Point),
    /// A quadratic Bézier: control point, end point.
    Quad(Point, Point),
    /// A cubic Bézier: two control points, end point.
    Cubic(Point, Point, Point),
    /// Close the subpath with a line back to its start (joined, not capped,
    /// when stroked).
    Close,
}

/// Which points a fill (or a path clip) covers, from the winding number
/// of the path's edges around them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FillRule {
    /// Inside where the winding number is not zero. A hole needs a contour
    /// wound the other way ([Path::reversed]).
    #[default]
    NonZero,
    /// Inside where the winding number is odd: every nested contour
    /// alternates, whatever its direction.
    EvenOdd,
}

/// `4/3 (√2 − 1)`: cubic control distance for a quarter circle of radius 1.
pub const KAPPA: f64 = 0.552_284_749_830_793_6;

/// A portable vector path: plain verbs plus a fill rule. Several subpaths
/// make a compound path (a shape with holes, a plan's walls).
///
/// Builders append and return `&mut Self` so they chain; the shape
/// helpers ([Path::circle], [Path::rounded_rect] …) wind clockwise on
/// screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Path {
    /// The commands in order.
    pub verbs: Vec<Verb>,
    /// Which points are inside when filled or clipped.
    pub fill_rule: FillRule,
}

/// One flattened subpath: a polyline, closed or open.
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    /// The polyline's vertices in order.
    pub points: Vec<Point>,
    /// Whether the last vertex joins back to the first (the first is not
    /// repeated to say so).
    pub closed: bool,
}

/// One subpath as segments, for reversing.
struct Subpath {
    start: Point,
    segments: Vec<Verb>,
    closed: bool,
}

impl Path {
    /// An empty path with [FillRule::NonZero].
    pub fn new() -> Path {
        Path::default()
    }

    /// The same path with this fill rule.
    pub fn with_fill_rule(mut self, rule: FillRule) -> Path {
        self.fill_rule = rule;
        self
    }

    /// Whether there are no verbs.
    pub fn is_empty(&self) -> bool {
        self.verbs.is_empty()
    }

    /// Append [Verb::Move]: start a subpath at `p`.
    pub fn move_to(&mut self, p: Point) -> &mut Self {
        self.verbs.push(Verb::Move(p));
        self
    }

    /// Append [Verb::Line]: a straight segment to `p`.
    pub fn line_to(&mut self, p: Point) -> &mut Self {
        self.verbs.push(Verb::Line(p));
        self
    }

    /// Append [Verb::Quad]: a quadratic Bézier to `to`.
    pub fn quad_to(&mut self, control: Point, to: Point) -> &mut Self {
        self.verbs.push(Verb::Quad(control, to));
        self
    }

    /// Append [Verb::Cubic]: a cubic Bézier to `to`.
    pub fn cubic_to(&mut self, c1: Point, c2: Point, to: Point) -> &mut Self {
        self.verbs.push(Verb::Cubic(c1, c2, to));
        self
    }

    /// Append [Verb::Close]: close the current subpath.
    pub fn close(&mut self) -> &mut Self {
        self.verbs.push(Verb::Close);
        self
    }

    /// The current point: the end of the last verb (a close returns to its
    /// subpath's start), or `None` for an empty path.
    pub fn current(&self) -> Option<Point> {
        let mut start = None;
        let mut cur = None;
        for v in &self.verbs {
            match *v {
                Verb::Move(p) => {
                    start = Some(p);
                    cur = Some(p);
                }
                Verb::Line(p) | Verb::Quad(_, p) | Verb::Cubic(_, _, p) => {
                    if start.is_none() {
                        start = Some(Point(0., 0.));
                    }
                    cur = Some(p);
                }
                Verb::Close => cur = start,
            }
        }
        cur
    }

    /// An elliptical arc about `center` with radii `rx`, `ry`, from angle
    /// `start` through `sweep` (radians; positive turns clockwise on
    /// screen). It continues the current subpath with a line to the arc's
    /// start, or begins one there. Stored as cubics of at most 90° each
    /// (radial error below 0.03% of the radius).
    pub fn arc(&mut self, center: Point, rx: f64, ry: f64, start: f64, sweep: f64) -> &mut Self {
        let at = |t: f64| Point(center.0 + rx * t.cos(), center.1 + ry * t.sin());
        let p0 = at(start);
        if self.current().is_some() && !matches!(self.verbs.last(), Some(Verb::Close)) {
            self.line_to(p0);
        } else {
            self.move_to(p0);
        }
        let n = (sweep.abs() / std::f64::consts::FRAC_PI_2 - 1e-9)
            .ceil()
            .max(1.) as usize;
        let step = sweep / n as f64;
        let k = 4. / 3. * (step / 4.).tan();
        for i in 0..n {
            let a0 = start + step * i as f64;
            let a1 = a0 + step;
            let (p0, p3) = (at(a0), at(a1));
            let c1 = Point(p0.0 - k * rx * a0.sin(), p0.1 + k * ry * a0.cos());
            let c2 = Point(p3.0 + k * rx * a1.sin(), p3.1 - k * ry * a1.cos());
            self.cubic_to(c1, c2, p3);
        }
        self
    }

    /// A closed ellipse subpath, clockwise from its rightmost point.
    pub fn add_ellipse(&mut self, c: Point, rx: f64, ry: f64) -> &mut Self {
        let (kx, ky) = (rx * KAPPA, ry * KAPPA);
        let (x0, x1, y0, y1) = (c.0 - rx, c.0 + rx, c.1 - ry, c.1 + ry);
        self.move_to(Point(x1, c.1))
            .cubic_to(Point(x1, c.1 + ky), Point(c.0 + kx, y1), Point(c.0, y1))
            .cubic_to(Point(c.0 - kx, y1), Point(x0, c.1 + ky), Point(x0, c.1))
            .cubic_to(Point(x0, c.1 - ky), Point(c.0 - kx, y0), Point(c.0, y0))
            .cubic_to(Point(c.0 + kx, y0), Point(x1, c.1 - ky), Point(x1, c.1))
            .close()
    }

    /// Append a closed circle of radius `r`, as [Path::add_ellipse].
    pub fn add_circle(&mut self, c: Point, r: f64) -> &mut Self {
        self.add_ellipse(c, r, r)
    }

    /// A closed rectangle subpath, clockwise from its top-left corner.
    pub fn add_rect(&mut self, Rect(x, y, w, h): Rect) -> &mut Self {
        self.move_to(Point(x, y))
            .line_to(Point(x + w, y))
            .line_to(Point(x + w, y + h))
            .line_to(Point(x, y + h))
            .close()
    }

    /// A rectangle with quarter-ellipse corners of radius `r` (clamped to
    /// half the shorter side), clockwise. `r <= 0` gives a plain rectangle.
    pub fn add_rounded_rect(&mut self, rect: Rect, r: f64) -> &mut Self {
        let Rect(x, y, w, h) = rect;
        let r = r.min(w.abs() / 2.).min(h.abs() / 2.);
        if r.is_nan() || r <= 0. {
            return self.add_rect(rect);
        }
        let k = r * (1. - KAPPA);
        let (x1, y1) = (x + w, y + h);
        self.move_to(Point(x + r, y))
            .line_to(Point(x1 - r, y))
            .cubic_to(Point(x1 - k, y), Point(x1, y + k), Point(x1, y + r))
            .line_to(Point(x1, y1 - r))
            .cubic_to(Point(x1, y1 - k), Point(x1 - k, y1), Point(x1 - r, y1))
            .line_to(Point(x + r, y1))
            .cubic_to(Point(x + k, y1), Point(x, y1 - k), Point(x, y1 - r))
            .line_to(Point(x, y + r))
            .cubic_to(Point(x, y + k), Point(x + k, y), Point(x + r, y))
            .close()
    }

    /// A closed polygon through `points` in order. Fewer than two points
    /// add nothing.
    pub fn add_polygon(&mut self, points: &[Point]) -> &mut Self {
        if points.len() >= 2 {
            self.move_to(points[0]);
            for p in &points[1..] {
                self.line_to(*p);
            }
            self.close();
        }
        self
    }

    /// An open polyline through `points` in order.
    pub fn add_polyline(&mut self, points: &[Point]) -> &mut Self {
        if let Some(first) = points.first() {
            self.move_to(*first);
            for p in &points[1..] {
                self.line_to(*p);
            }
        }
        self
    }

    /// Append every subpath of `other` (its fill rule is ignored).
    pub fn add_path(&mut self, other: &Path) -> &mut Self {
        self.verbs.extend_from_slice(&other.verbs);
        self
    }

    /// A new path holding one circle ([Path::add_circle]).
    pub fn circle(c: Point, r: f64) -> Path {
        let mut p = Path::new();
        p.add_circle(c, r);
        p
    }

    /// A new path holding one ellipse ([Path::add_ellipse]).
    pub fn ellipse(c: Point, rx: f64, ry: f64) -> Path {
        let mut p = Path::new();
        p.add_ellipse(c, rx, ry);
        p
    }

    /// A new path holding one rectangle ([Path::add_rect]).
    pub fn rect(r: Rect) -> Path {
        let mut p = Path::new();
        p.add_rect(r);
        p
    }

    /// A new path holding one rounded rectangle ([Path::add_rounded_rect]).
    pub fn rounded_rect(r: Rect, radius: f64) -> Path {
        let mut p = Path::new();
        p.add_rounded_rect(r, radius);
        p
    }

    /// A new path holding one closed polygon ([Path::add_polygon]).
    pub fn polygon(points: &[Point]) -> Path {
        let mut p = Path::new();
        p.add_polygon(points);
        p
    }

    /// A new path holding one open polyline ([Path::add_polyline]).
    pub fn polyline(points: &[Point]) -> Path {
        let mut p = Path::new();
        p.add_polyline(points);
        p
    }

    /// The regular polygon with `sides` corners on a circle, the first at
    /// angle `start` (radians, clockwise on screen).
    pub fn regular_polygon(c: Point, r: f64, sides: usize, start: f64) -> Path {
        let pts: Vec<Point> = (0..sides)
            .map(|i| {
                let t = start + std::f64::consts::TAU * i as f64 / sides as f64;
                Point(c.0 + r * t.cos(), c.1 + r * t.sin())
            })
            .collect();
        Path::polygon(&pts)
    }

    /// Every point of every verb, in order (control points included).
    pub fn points(&self) -> impl Iterator<Item = Point> + '_ {
        self.verbs.iter().flat_map(|v| {
            let (n, pts) = match *v {
                Verb::Move(p) | Verb::Line(p) => (1, [p, p, p]),
                Verb::Quad(c, p) => (2, [c, p, p]),
                Verb::Cubic(a, b, p) => (3, [a, b, p]),
                Verb::Close => (0, [Point(0., 0.); 3]),
            };
            pts.into_iter().take(n)
        })
    }

    /// Replace every point by `f(point)`, keeping verbs and the fill rule.
    /// Under an affine map this is exact; a non-linear deformation should
    /// apply it to a flattened copy (see [Path::flatten]).
    pub fn map_points(&self, mut f: impl FnMut(Point) -> Point) -> Path {
        let verbs = self
            .verbs
            .iter()
            .map(|v| match *v {
                Verb::Move(p) => Verb::Move(f(p)),
                Verb::Line(p) => Verb::Line(f(p)),
                Verb::Quad(c, p) => Verb::Quad(f(c), f(p)),
                Verb::Cubic(a, b, p) => Verb::Cubic(f(a), f(b), f(p)),
                Verb::Close => Verb::Close,
            })
            .collect();
        Path {
            verbs,
            fill_rule: self.fill_rule,
        }
    }

    /// The same path under `m` (exact: Béziers are affine invariant).
    pub fn transformed(&self, m: Affine) -> Path {
        self.map_points(|p| m.apply(p))
    }

    fn subpaths(&self) -> Vec<Subpath> {
        let mut out = Vec::new();
        let mut cur: Option<Subpath> = None;
        let mut last_start = Point(0., 0.);
        for v in &self.verbs {
            match *v {
                Verb::Move(p) => {
                    if let Some(s) = cur.take() {
                        out.push(s);
                    }
                    last_start = p;
                    cur = Some(Subpath {
                        start: p,
                        segments: Vec::new(),
                        closed: false,
                    });
                }
                Verb::Close => {
                    if let Some(mut s) = cur.take() {
                        s.closed = true;
                        last_start = s.start;
                        out.push(s);
                    }
                }
                seg => cur
                    .get_or_insert_with(|| Subpath {
                        start: last_start,
                        segments: Vec::new(),
                        closed: false,
                    })
                    .segments
                    .push(seg),
            }
        }
        out.extend(cur);
        out
    }

    /// The same outline with every subpath traversed backwards, which
    /// flips its winding (a hole under [FillRule::NonZero]).
    pub fn reversed(&self) -> Path {
        let mut out = Path {
            verbs: Vec::with_capacity(self.verbs.len()),
            fill_rule: self.fill_rule,
        };
        for s in self.subpaths() {
            let mut ends = vec![s.start];
            for seg in &s.segments {
                ends.push(match *seg {
                    Verb::Line(p) | Verb::Quad(_, p) | Verb::Cubic(_, _, p) => p,
                    _ => unreachable!("subpaths hold segments only"),
                });
            }
            out.move_to(*ends.last().expect("start is present"));
            for (i, seg) in s.segments.iter().enumerate().rev() {
                let to = ends[i];
                match *seg {
                    Verb::Line(_) => out.line_to(to),
                    Verb::Quad(c, _) => out.quad_to(c, to),
                    Verb::Cubic(a, b, _) => out.cubic_to(b, a, to),
                    _ => unreachable!("subpaths hold segments only"),
                };
            }
            if s.closed {
                out.close();
            }
        }
        out
    }

    /// The bounds of every point including control points (the curves lie
    /// inside), or `None` for an empty path.
    pub fn control_bounds(&self) -> Option<Rect> {
        let mut it = self.points();
        let first = it.next()?;
        let (mut x0, mut y0, mut x1, mut y1) = (first.0, first.1, first.0, first.1);
        for Point(x, y) in it {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        Some(Rect(x0, y0, x1 - x0, y1 - y0))
    }

    /// Polylines within `tolerance` logical units of the curves.
    pub fn flatten(&self, tolerance: f64) -> Vec<Contour> {
        let tol = tolerance.max(1e-6);
        let mut out = Vec::new();
        for s in self.subpaths() {
            let mut pts = vec![s.start];
            let mut at = s.start;
            for seg in &s.segments {
                match *seg {
                    Verb::Line(p) => pts.push(p),
                    Verb::Quad(c, p) => {
                        let dd = len(Point(at.0 - 2. * c.0 + p.0, at.1 - 2. * c.1 + p.1));
                        let n = segments(dd * 0.25, tol);
                        for i in 1..=n {
                            let t = i as f64 / n as f64;
                            let u = 1. - t;
                            pts.push(Point(
                                u * u * at.0 + 2. * u * t * c.0 + t * t * p.0,
                                u * u * at.1 + 2. * u * t * c.1 + t * t * p.1,
                            ));
                        }
                    }
                    Verb::Cubic(a, b, p) => {
                        let d1 = len(Point(at.0 - 2. * a.0 + b.0, at.1 - 2. * a.1 + b.1));
                        let d2 = len(Point(a.0 - 2. * b.0 + p.0, a.1 - 2. * b.1 + p.1));
                        let n = segments(d1.max(d2) * 0.75, tol);
                        for i in 1..=n {
                            let t = i as f64 / n as f64;
                            let u = 1. - t;
                            let (w0, w1, w2, w3) =
                                (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
                            pts.push(Point(
                                w0 * at.0 + w1 * a.0 + w2 * b.0 + w3 * p.0,
                                w0 * at.1 + w1 * a.1 + w2 * b.1 + w3 * p.1,
                            ));
                        }
                        // The end point is exact, not re-evaluated.
                        if let Some(last) = pts.last_mut() {
                            *last = p;
                        }
                    }
                    _ => unreachable!("subpaths hold segments only"),
                }
                at = *pts.last().expect("non-empty");
            }
            out.push(Contour {
                points: pts,
                closed: s.closed,
            });
        }
        out
    }

    /// The winding number of the (implicitly closed) path around `p`,
    /// flattened to 0.01 units.
    pub fn winding(&self, p: Point) -> i32 {
        let mut wn = 0;
        for c in self.flatten(0.01) {
            let n = c.points.len();
            for i in 0..n {
                let (a, b) = (c.points[i], c.points[(i + 1) % n]);
                let left = (b.0 - a.0) * (p.1 - a.1) - (p.0 - a.0) * (b.1 - a.1);
                if a.1 <= p.1 {
                    if b.1 > p.1 && left > 0. {
                        wn += 1;
                    }
                } else if b.1 <= p.1 && left < 0. {
                    wn -= 1;
                }
            }
        }
        wn
    }

    /// Whether a fill of this path covers `p`, under its fill rule.
    pub fn contains(&self, p: Point) -> bool {
        let w = self.winding(p);
        match self.fill_rule {
            FillRule::NonZero => w != 0,
            FillRule::EvenOdd => w % 2 != 0,
        }
    }
}

fn len(Point(x, y): Point) -> f64 {
    (x * x + y * y).sqrt()
}

fn segments(dev: f64, tol: f64) -> usize {
    ((dev / tol).sqrt().ceil() as usize).clamp(1, 1024)
}

/// How two stroked segments meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Join {
    /// Extend the outer edges to a point, bevelled beyond the miter limit.
    #[default]
    Miter,
    /// A circular arc around the corner.
    Round,
    /// A straight edge across the corner.
    Bevel,
}

/// How an open subpath's ends (and each dash) finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cap {
    /// Flush with the end point.
    #[default]
    Butt,
    /// A half disc of the stroke's width.
    Round,
    /// A half square of the stroke's width.
    Square,
}

/// Alternating on and off lengths, starting `offset` units into the
/// pattern. Lengths are in the path's coordinates (they scale with it).
#[derive(Debug, Clone, PartialEq)]
pub struct Dash {
    /// On and off lengths, alternating, starting with on.
    pub intervals: Vec<f64>,
    /// How far into the pattern the stroke starts.
    pub offset: f64,
}

/// How [Painter::stroke_path] outlines a path. The width, dash lengths and
/// miter are in the path's coordinates, so they scale with the transform.
///
/// [Painter::stroke_path]: crate::Painter::stroke_path
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    /// Stroke width, centred on the path.
    pub width: f64,
    /// How segments meet.
    pub join: Join,
    /// The longest miter, as a multiple of the width, before a miter join
    /// falls back to a bevel (SVG's default is 4).
    pub miter_limit: f64,
    /// How open ends and dashes finish.
    pub cap: Cap,
    /// `None` strokes solid. An empty or all-zero pattern is invalid.
    pub dash: Option<Dash>,
}

impl Stroke {
    /// A solid stroke of `width` with miter joins (limit 4) and butt caps.
    pub fn new(width: f64) -> Stroke {
        Stroke {
            width,
            join: Join::Miter,
            miter_limit: 4.,
            cap: Cap::Butt,
            dash: None,
        }
    }

    /// Set the join.
    pub fn join(mut self, join: Join) -> Stroke {
        self.join = join;
        self
    }

    /// Set the miter limit.
    pub fn miter_limit(mut self, limit: f64) -> Stroke {
        self.miter_limit = limit;
        self
    }

    /// Set the cap.
    pub fn cap(mut self, cap: Cap) -> Stroke {
        self.cap = cap;
        self
    }

    /// Set a dash pattern (copied from `intervals`) and its starting offset.
    pub fn dash(mut self, intervals: &[f64], offset: f64) -> Stroke {
        self.dash = Some(Dash {
            intervals: intervals.to_vec(),
            offset,
        });
        self
    }
}

/// A colour at a position along a gradient, 0 at its start and 1 at its
/// end. Offsets must not decrease.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    /// Position along the gradient, 0 through 1.
    pub offset: f64,
    /// Colour at that position, unpremultiplied sRGB.
    pub color: Rgba,
}

impl GradientStop {
    /// A stop with this position and colour.
    pub fn new(offset: f64, color: Rgba) -> GradientStop {
        GradientStop { offset, color }
    }
}

/// What fills or strokes a path. Gradient geometry is in the path's
/// coordinates (it moves, turns and scales with the transform). Beyond the
/// ends the end colours continue (pad). Colours interpolate in sRGB,
/// unpremultiplied.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    /// One colour everywhere.
    Solid(Rgba),
    /// A gradient along the line from `start` to `end`.
    Linear {
        /// Where stop offset 0 lies.
        start: Point,
        /// Where stop offset 1 lies.
        end: Point,
        /// Colours along the gradient, offsets not decreasing.
        stops: Vec<GradientStop>,
    },
    /// A gradient outwards from a centre.
    Radial {
        /// Where stop offset 0 lies.
        center: Point,
        /// Distance from the centre at which stop offset 1 lies.
        radius: f64,
        /// Colours along the radius, offsets not decreasing.
        stops: Vec<GradientStop>,
    },
}

impl From<Rgba> for Paint {
    fn from(c: Rgba) -> Self {
        Paint::Solid(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn close(a: Point, b: Point, tol: f64) -> bool {
        (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol
    }

    #[test]
    fn affine_composes_in_painter_order_and_inverts() {
        let m = Affine::translate(10., 0.).then(Affine::rotate(FRAC_PI_2));
        // Translate first, then rotate: (1, 0) -> (11, 0) -> (0, 11).
        assert!(close(m.apply(Point(1., 0.)), Point(0., 11.), 1e-12));
        let inv = m.invert().unwrap();
        assert!(close(
            inv.apply(m.apply(Point(3., -4.))),
            Point(3., -4.),
            1e-12
        ));
        assert!(Affine::scale(0., 1.).invert().is_none());
        let t = Transform {
            offset: Point(5., 6.),
            scale: 2.,
        };
        assert_eq!(
            Affine::from(t).apply(Point(1., 1.)),
            t.to_view(Point(1., 1.))
        );
        let r = Affine::rotate_about(PI, Point(10., 10.));
        assert!(close(r.apply(Point(12., 10.)), Point(8., 10.), 1e-12));
    }

    #[test]
    fn circle_stays_on_its_radius() {
        let p = Path::circle(Point(50., 50.), 40.);
        for c in p.flatten(0.001) {
            assert!(c.closed);
            for q in c.points {
                let r = ((q.0 - 50.).powi(2) + (q.1 - 50.).powi(2)).sqrt();
                // Cubic quarter circles are within 0.027% of the radius.
                assert!((r - 40.).abs() < 40. * 3e-4, "{r}");
            }
        }
    }

    #[test]
    fn arcs_are_split_into_quarters_and_end_exactly() {
        let mut p = Path::new();
        p.arc(Point(0., 0.), 10., 5., 0., 1.5 * PI);
        assert_eq!(p.verbs.len(), 4);
        assert!(close(p.current().unwrap(), Point(0., -5.), 1e-12));
        let mut q = Path::new();
        q.move_to(Point(-20., 0.))
            .arc(Point(0., 0.), 10., 10., PI, -FRAC_PI_2);
        assert!(matches!(q.verbs[1], Verb::Line(_)));
        assert!(close(q.current().unwrap(), Point(0., 10.), 1e-12));
    }

    #[test]
    fn holes_stay_open_under_both_rules() {
        let outer = Rect(0., 0., 100., 100.);
        let inner = Rect(25., 25., 50., 50.);
        let mut same = Path::rect(outer);
        same.add_rect(inner);
        let hole = Point(50., 50.);
        let wall = Point(10., 10.);
        // Even-odd: the nested contour is a hole whatever its direction.
        let eo = same.clone().with_fill_rule(FillRule::EvenOdd);
        assert!(!eo.contains(hole) && eo.contains(wall));
        // Non-zero: same direction fills, opposite direction is a hole.
        assert!(same.contains(hole));
        let mut opposite = Path::rect(outer);
        opposite.add_path(&Path::rect(inner).reversed());
        assert!(!opposite.contains(hole) && opposite.contains(wall));
        assert_eq!(opposite.winding(hole), 0);
        assert_eq!(same.winding(hole), 2);
    }

    #[test]
    fn reversing_twice_is_identity_and_flips_winding() {
        let mut p = Path::rounded_rect(Rect(0., 0., 40., 20.), 6.);
        p.move_to(Point(0., 50.))
            .quad_to(Point(10., 40.), Point(20., 50.));
        assert_eq!(p.reversed().reversed(), p);
        let c = Point(20., 10.);
        assert_eq!(p.winding(c), -p.reversed().winding(c));
    }

    #[test]
    fn rounded_rect_clamps_and_transforms_exactly() {
        let p = Path::rounded_rect(Rect(0., 0., 10., 4.), 9.);
        let b = p.control_bounds().unwrap();
        assert_eq!(b, Rect(0., 0., 10., 4.));
        let m = Affine::rotate(0.3).then(Affine::translate(5., 7.));
        let t = p.transformed(m);
        for (a, b) in p.points().zip(t.points()) {
            assert_eq!(m.apply(a), b);
        }
        assert_eq!(
            Path::rounded_rect(Rect(0., 0., 4., 4.), 0.),
            Path::rect(Rect(0., 0., 4., 4.))
        );
    }

    #[test]
    fn star_differs_between_fill_rules() {
        let pts: Vec<Point> = (0..5)
            .map(|i| {
                let t = -FRAC_PI_2 + i as f64 * 4. * PI / 5.;
                Point(50. + 40. * t.cos(), 50. + 40. * t.sin())
            })
            .collect();
        let star = Path::polygon(&pts);
        assert!(star.contains(Point(50., 50.)));
        assert!(!star
            .with_fill_rule(FillRule::EvenOdd)
            .contains(Point(50., 50.)));
    }
}
