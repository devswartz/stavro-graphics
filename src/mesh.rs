//! Textured triangle meshes (M7): a generic deformation primitive.
//!
//! A [Mesh] is a list of triangles whose corners carry a position (in the
//! painter's current coordinates), a texture coordinate (in the image's
//! logical units, the same units as a `src` rectangle in
//! [crate::Painter::draw_image]) and an optional colour that multiplies the
//! texture. [crate::Painter::draw_mesh] draws an [crate::Image] through it,
//! interpolating texture coordinates and colours linearly across each
//! triangle. It is how a view bends, folds or warps rendered content (a page
//! curl, a lens, a perspective card) without re-rendering that content: the
//! image is usually an [crate::Offscreen] result.
//!
//! The library knows nothing about curls: the effect computes positions and
//! shading and hands the painter an ordinary mesh.

use crate::{Point, Rect, Rgba};

/// Triangles over an image. See the module documentation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mesh {
    /// Vertex positions in the painter's current coordinates.
    pub positions: Vec<Point>,
    /// Texture coordinates in the image's logical units, one per position.
    /// Coordinates outside the image repeat its edge pixels.
    pub texcoords: Vec<Point>,
    /// Optional per-vertex colours, one per position, multiplied with the
    /// texture per channel (white leaves it unchanged; grey shades it; alpha
    /// fades it). Colours are unpremultiplied sRGB, interpolated linearly.
    pub colors: Option<Vec<Rgba>>,
    /// Three indices per triangle into the vertex lists. Triangles may
    /// overlap; later ones draw over earlier ones.
    pub indices: Vec<u16>,
}

/// Why a mesh cannot be drawn. A backend reports it and draws nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshError {
    /// `texcoords` or `colors` do not have one entry per position.
    LengthMismatch,
    /// `indices` is not a multiple of three.
    NotTriangles,
    /// An index names a vertex that does not exist.
    IndexOutOfRange,
    /// More vertices than a `u16` index can name.
    TooManyVertices,
    /// A position or texture coordinate is not finite.
    NonFinite,
}

impl std::fmt::Display for MeshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for MeshError {}

impl Mesh {
    /// The most vertices one mesh can hold.
    pub const MAX_VERTICES: usize = u16::MAX as usize + 1;

    /// A regular grid of `cols` x `rows` cells (each split into two
    /// triangles) mapping the image region `src` onto `dst`, without colours.
    /// Vertices run row by row, `cols + 1` per row, so vertex `(i, j)` is
    /// at index `j * (cols + 1) + i`. Moving the positions afterwards
    /// deforms the image. Zero cells, or too many vertices, give an empty
    /// mesh.
    pub fn grid(src: Rect, dst: Rect, cols: u16, rows: u16) -> Mesh {
        let (c, r) = (usize::from(cols), usize::from(rows));
        if c == 0 || r == 0 || (c + 1) * (r + 1) > Self::MAX_VERTICES {
            return Mesh::default();
        }
        let n = (c + 1) * (r + 1);
        let mut positions = Vec::with_capacity(n);
        let mut texcoords = Vec::with_capacity(n);
        for j in 0..=r {
            let v = j as f64 / r as f64;
            for i in 0..=c {
                let u = i as f64 / c as f64;
                positions.push(Point(dst.0 + u * dst.2, dst.1 + v * dst.3));
                texcoords.push(Point(src.0 + u * src.2, src.1 + v * src.3));
            }
        }
        let mut indices = Vec::with_capacity(c * r * 6);
        let at = |i: usize, j: usize| (j * (c + 1) + i) as u16;
        for j in 0..r {
            for i in 0..c {
                let (a, b, d, e) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
                indices.extend_from_slice(&[a, b, e, a, e, d]);
            }
        }
        Mesh {
            positions,
            texcoords,
            colors: None,
            indices,
        }
    }

    /// Number of vertices.
    pub fn len(&self) -> usize {
        self.positions.len()
    }

    /// Whether there is nothing to draw: no vertices or no indices.
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty() || self.indices.is_empty()
    }

    /// Check that the mesh is drawable. Backends call this first.
    pub fn validate(&self) -> Result<(), MeshError> {
        let n = self.positions.len();
        if n > Self::MAX_VERTICES {
            return Err(MeshError::TooManyVertices);
        }
        if self.texcoords.len() != n || self.colors.as_ref().is_some_and(|c| c.len() != n) {
            return Err(MeshError::LengthMismatch);
        }
        if !self.indices.len().is_multiple_of(3) {
            return Err(MeshError::NotTriangles);
        }
        if self.indices.iter().any(|&i| usize::from(i) >= n) {
            return Err(MeshError::IndexOutOfRange);
        }
        let finite = |p: &Point| p.0.is_finite() && p.1.is_finite();
        if !self.positions.iter().all(finite) || !self.texcoords.iter().all(finite) {
            return Err(MeshError::NonFinite);
        }
        Ok(())
    }

    /// The smallest rectangle holding every position, or `None` when empty.
    pub fn bounds(&self) -> Option<Rect> {
        let first = self.positions.first()?;
        let (mut x0, mut y0, mut x1, mut y1) = (first.0, first.1, first.0, first.1);
        for p in &self.positions {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        Some(Rect(x0, y0, x1 - x0, y1 - y0))
    }

    /// Where texture point `t` lands, if a triangle covers it: the last
    /// covering triangle in draw order (the one on top), interpolated
    /// barycentrically. This is the exact inverse a test uses to show that a
    /// point of the content follows a pointer through the deformation.
    pub fn locate(&self, t: Point) -> Option<Point> {
        let mut found = None;
        for tri in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(usize::from);
            let (ta, tb, tc) = (self.texcoords[a], self.texcoords[b], self.texcoords[c]);
            let Some((wa, wb, wc)) = barycentric(t, ta, tb, tc) else {
                continue;
            };
            let (pa, pb, pc) = (self.positions[a], self.positions[b], self.positions[c]);
            found = Some(Point(
                wa * pa.0 + wb * pb.0 + wc * pc.0,
                wa * pa.1 + wb * pb.1 + wc * pc.1,
            ));
        }
        found
    }
}

/// Barycentric weights of `p` in triangle `a b c`, when inside (with a
/// small tolerance for points on an edge) and the triangle is not degenerate.
fn barycentric(p: Point, a: Point, b: Point, c: Point) -> Option<(f64, f64, f64)> {
    let d = (b.1 - c.1) * (a.0 - c.0) + (c.0 - b.0) * (a.1 - c.1);
    if d.abs() < 1e-12 {
        return None;
    }
    let wa = ((b.1 - c.1) * (p.0 - c.0) + (c.0 - b.0) * (p.1 - c.1)) / d;
    let wb = ((c.1 - a.1) * (p.0 - c.0) + (a.0 - c.0) * (p.1 - c.1)) / d;
    let wc = 1. - wa - wb;
    let eps = -1e-9;
    (wa >= eps && wb >= eps && wc >= eps).then_some((wa, wb, wc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_maps_src_onto_dst_and_validates() {
        let m = Mesh::grid(Rect(0., 0., 10., 20.), Rect(5., 5., 100., 200.), 4, 2);
        assert_eq!(m.len(), 15);
        assert_eq!(m.indices.len(), 4 * 2 * 6);
        assert_eq!(m.validate(), Ok(()));
        assert_eq!(m.positions[14], Point(105., 205.));
        assert_eq!(m.texcoords[14], Point(10., 20.));
        assert_eq!(m.bounds(), Some(Rect(5., 5., 100., 200.)));
        assert_eq!(m.locate(Point(5., 10.)), Some(Point(55., 105.)));
        assert_eq!(m.locate(Point(11., 0.)), None);
        assert!(Mesh::grid(Rect(0., 0., 1., 1.), Rect(0., 0., 1., 1.), 0, 3).is_empty());
        assert!(Mesh::grid(Rect(0., 0., 1., 1.), Rect(0., 0., 1., 1.), 300, 300).is_empty());
    }

    #[test]
    fn validation_names_each_fault() {
        let ok = Mesh::grid(Rect(0., 0., 1., 1.), Rect(0., 0., 1., 1.), 1, 1);
        let mut m = ok.clone();
        m.texcoords.pop();
        assert_eq!(m.validate(), Err(MeshError::LengthMismatch));
        let mut m = ok.clone();
        m.colors = Some(vec![[255; 4]; 3]);
        assert_eq!(m.validate(), Err(MeshError::LengthMismatch));
        let mut m = ok.clone();
        m.indices.push(0);
        assert_eq!(m.validate(), Err(MeshError::NotTriangles));
        let mut m = ok.clone();
        m.indices[0] = 9;
        assert_eq!(m.validate(), Err(MeshError::IndexOutOfRange));
        let mut m = ok;
        m.positions[1].0 = f64::NAN;
        assert_eq!(m.validate(), Err(MeshError::NonFinite));
    }

    #[test]
    fn locate_prefers_the_triangle_on_top() {
        // Two quads sharing texture space; the second (drawn later) wins.
        let mut m = Mesh::grid(Rect(0., 0., 1., 1.), Rect(0., 0., 1., 1.), 1, 1);
        let top = Mesh::grid(Rect(0., 0., 1., 1.), Rect(10., 0., 1., 1.), 1, 1);
        let base = m.positions.len() as u16;
        m.positions.extend(top.positions);
        m.texcoords.extend(top.texcoords);
        m.indices.extend(top.indices.iter().map(|i| i + base));
        assert_eq!(m.locate(Point(0.5, 0.5)), Some(Point(10.5, 0.5)));
    }
}
