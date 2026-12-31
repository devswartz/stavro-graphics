//! Where one drawing sits in another: a [Placement] is the map from the
//! child's coordinates to the parent's, and the child's clip in its own
//! coordinates. A child drawn under it inherits the parent's transform and
//! clip and adds its own, so it can never draw outside its parent.
//! [Placement::hit] inverts the map for hit testing, and
//! [Placement::damage_to_parent] maps what the child repaints.

use crate::{Affine, Damage, Painter, Point, Rect};

/// Where a child sits in its parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Child coordinates to parent coordinates.
    pub to_parent: Affine,
    /// The child's clip, in the child's own coordinates.
    pub clip: Rect,
}

impl Placement {
    /// A placement from its map and clip.
    pub fn new(to_parent: Affine, clip: Rect) -> Placement {
        Placement { to_parent, clip }
    }

    /// A child of `size` whose origin sits at `origin` in the parent, clipped
    /// to its own bounds.
    pub fn at(origin: Point, size: (f64, f64)) -> Placement {
        Placement {
            to_parent: Affine::translate(origin.0, origin.1),
            clip: Rect(0., 0., size.0, size.1),
        }
    }

    /// The same placement moved by `(dx, dy)` parent units.
    pub fn moved(self, dx: f64, dy: f64) -> Placement {
        Placement {
            to_parent: self.to_parent.then(Affine::translate(dx, dy)),
            ..self
        }
    }

    /// A parent point in child coordinates (inside the clip or not), or
    /// `None` for a singular map.
    pub fn to_child(&self, p: Point) -> Option<Point> {
        self.to_parent.invert().map(|m| m.apply(p))
    }

    /// A parent vector (a pan delta, a velocity) in child coordinates.
    pub fn vector_to_child(&self, v: Point) -> Option<Point> {
        self.to_parent.invert().map(|m| m.apply_vector(v))
    }

    /// A child point in parent coordinates.
    pub fn to_parent(&self, p: Point) -> Point {
        self.to_parent.apply(p)
    }

    /// The parent point in child coordinates if it falls inside the child's
    /// clip.
    pub fn hit(&self, p: Point) -> Option<Point> {
        self.to_child(p).filter(|c| self.clip.contains(*c))
    }

    /// The clip's bounding box in parent coordinates.
    pub fn bounds(&self) -> Rect {
        let Rect(x, y, w, h) = self.clip;
        let pts = [
            Point(x, y),
            Point(x + w, y),
            Point(x, y + h),
            Point(x + w, y + h),
        ]
        .map(|p| self.to_parent.apply(p));
        let (mut x0, mut y0, mut x1, mut y1) = (pts[0].0, pts[0].1, pts[0].0, pts[0].1);
        for p in &pts[1..] {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        Rect(x0, y0, x1 - x0, y1 - y0)
    }

    /// A child's damage in parent coordinates: a rectangle is mapped and
    /// clipped to the child. [Damage::All] stays all of the parent, which may
    /// draw something around the child that changed with it (a focus ring).
    pub fn damage_to_parent(&self, damage: Damage) -> Damage {
        damage.mapped(self.to_parent).within(self.bounds())
    }

    /// Enter the child's coordinates and clip on `p`: `concat` then `clip`.
    /// The caller brackets it with `save` / `restore`.
    pub fn enter(&self, p: &mut dyn Painter) {
        p.concat(self.to_parent);
        p.clip(self.clip);
    }
}
