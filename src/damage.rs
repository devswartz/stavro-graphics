//! What a repaint has to cover.

use crate::{Affine, Point, Rect};

const EMPTY: Rect = Rect(0., 0., 0., 0.);

/// The part of a view a [crate::Reply] with `redraw` asks to repaint, in the
/// view's own coordinates. It is a promise: outside the rectangles the view
/// draws exactly what it drew before. A host may repaint more, up to
/// everything, and must when it did not keep the last frame.
///
/// At most two rectangles, so that an edit and its echo elsewhere (typing and
/// a status line) do not repaint what lies between them, and a reply stays a
/// small value. Further changes are joined to the nearest.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub enum Damage {
    /// The whole view.
    #[default]
    All,
    /// Only these. An empty rectangle repaints nothing.
    Rects([Rect; 2]),
}

impl Damage {
    /// Nothing at all; the neutral element of [Damage::union].
    pub const NONE: Damage = Damage::Rects([EMPTY; 2]);

    /// The bounding box of `points` grown by `margin` on every side;
    /// [Damage::NONE] without points, [Damage::All] if anything is not finite.
    pub fn around(points: impl IntoIterator<Item = Point>, margin: f64) -> Damage {
        let mut b: Option<(f64, f64, f64, f64)> = None;
        for Point(x, y) in points {
            if !(x.is_finite() && y.is_finite()) {
                return Damage::All;
            }
            let (x0, y0, x1, y1) = b.unwrap_or((x, y, x, y));
            b = Some((x0.min(x), y0.min(y), x1.max(x), y1.max(y)));
        }
        match b {
            _ if !margin.is_finite() => Damage::All,
            Some((x0, y0, x1, y1)) => {
                let (w, h) = (x1 - x0 + 2. * margin, y1 - y0 + 2. * margin);
                Damage::Rects([Rect(x0 - margin, y0 - margin, w, h), EMPTY])
            }
            None => Damage::NONE,
        }
    }

    /// `rect` grown by `margin` on every side.
    pub fn rect(rect: Rect, margin: f64) -> Damage {
        Damage::around(corners(rect), margin)
    }

    /// True if there is nothing to repaint.
    pub fn is_none(self) -> bool {
        matches!(self, Damage::Rects(r) if r.into_iter().all(is_empty))
    }

    /// Damage covering both.
    pub fn union(self, other: Damage) -> Damage {
        let (Damage::Rects(a), Damage::Rects(b)) = (self, other) else {
            return match (self.is_none(), other.is_none()) {
                (true, _) => other,
                (_, true) => self,
                _ => Damage::All,
            };
        };
        let mut out = [EMPTY; 2];
        for r in a.into_iter().chain(b) {
            out = add(out, r);
        }
        Damage::Rects(out)
    }

    /// The damage in the coordinates `to` maps into (the bounding boxes of
    /// the mapped rectangles). [Damage::All] stays all.
    pub fn mapped(self, to: Affine) -> Damage {
        let Damage::Rects(rects) = self else {
            return self;
        };
        rects
            .into_iter()
            .filter(|r| !is_empty(*r))
            .map(|r| Damage::around(corners(r).map(|p| to.apply(p)), 0.))
            .fold(Damage::NONE, Damage::union)
    }

    /// The rectangles clipped to `bounds`. [Damage::All] stays all.
    pub fn within(self, Rect(bx, by, bw, bh): Rect) -> Damage {
        let Damage::Rects(rects) = self else {
            return self;
        };
        let clip = |Rect(x, y, w, h): Rect| {
            let (x0, y0) = (x.max(bx), y.max(by));
            let (x1, y1) = ((x + w).min(bx + bw), (y + h).min(by + bh));
            Rect(x0, y0, x1 - x0, y1 - y0)
        };
        Damage::NONE.union(Damage::Rects(rects.map(clip)))
    }
}

/// `held` and `r` in two rectangles: the pair that wastes least is joined,
/// also while two would do if they overlap enough that joining costs nothing.
fn add([a, b]: [Rect; 2], r: Rect) -> [Rect; 2] {
    let waste = |a: Rect, b: Rect| area(join(a, b)) - area(a) - area(b);
    let (ab, ar, br) = (waste(a, b), waste(a, r), waste(b, r));
    if ar <= ab && ar <= br {
        [join(a, r), b]
    } else if br <= ab {
        [a, join(b, r)]
    } else {
        [join(a, b), r]
    }
}

/// The bounding box of both; an empty one adds nothing.
fn join(a: Rect, b: Rect) -> Rect {
    if is_empty(a) || is_empty(b) {
        return if is_empty(b) { a } else { b };
    }
    let (x, y) = (a.0.min(b.0), a.1.min(b.1));
    let (x1, y1) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
    Rect(x, y, x1 - x, y1 - y)
}

fn area(r: Rect) -> f64 {
    if is_empty(r) {
        0.
    } else {
        r.2 * r.3
    }
}

/// Also true for a size that is not a number.
fn is_empty(r: Rect) -> bool {
    !(r.2 > 0. && r.3 > 0.)
}

fn corners(Rect(x, y, w, h): Rect) -> [Point; 4] {
    [
        Point(x, y),
        Point(x + w, y),
        Point(x, y + h),
        Point(x + w, y + h),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Reply;

    const A: Damage = one(10., 10., 5., 5.);
    const B: Damage = one(20., 0., 10., 4.);

    const fn one(x: f64, y: f64, w: f64, h: f64) -> Damage {
        Damage::Rects([Rect(x, y, w, h), EMPTY])
    }

    #[test]
    fn union_covers_both_and_ignores_nothing() {
        let two = Damage::Rects([Rect(20., 0., 10., 4.), Rect(10., 10., 5., 5.)]);
        assert_eq!(B.union(A), two);
        assert_eq!(A.union(Damage::All), Damage::All);
        assert_eq!(Damage::All.union(Damage::NONE), Damage::All);
        assert_eq!(A.union(Damage::NONE), A);
        assert_eq!(Damage::NONE.union(B), B);
    }

    #[test]
    fn a_third_rectangle_joins_the_nearest_and_overlaps_join() {
        // Near A: B stays by itself.
        let Damage::Rects(three) = A.union(B).union(one(10., 16., 5., 5.)) else {
            panic!("not all");
        };
        assert!(three.contains(&Rect(10., 10., 5., 11.)), "{three:?}");
        assert!(three.contains(&Rect(20., 0., 10., 4.)), "{three:?}");
        // Inside, or side by side: one rectangle is enough.
        assert_eq!(A.union(one(11., 11., 2., 2.)), A);
        assert_eq!(A.union(one(15., 10., 5., 5.)), one(10., 10., 10., 5.));
    }

    #[test]
    fn bad_coordinates_repaint_everything() {
        assert_eq!(Damage::around([Point(f64::NAN, 0.)], 1.), Damage::All);
        assert_eq!(
            Damage::rect(Rect(0., 0., f64::INFINITY, 1.), 0.),
            Damage::All
        );
        assert_eq!(Damage::around([Point(0., 0.)], f64::NAN), Damage::All);
        assert!(Damage::around([], 3.).is_none());
    }

    #[test]
    fn mapping_takes_the_bounding_box_and_clipping_keeps_all() {
        let turn = Affine {
            a: 0.,
            b: 2.,
            c: -2.,
            d: 0.,
            e: 100.,
            f: 0.,
        };
        assert_eq!(A.mapped(turn), one(70., 20., 10., 10.));
        assert_eq!(Damage::All.mapped(turn), Damage::All);
        assert!(Damage::NONE.mapped(turn).is_none());
        let bounds = Rect(0., 0., 12., 12.);
        assert_eq!(A.within(bounds), one(10., 10., 2., 2.));
        assert!(B.within(bounds).is_none());
        assert_eq!(Damage::All.within(bounds), Damage::All);
    }

    #[test]
    fn replies_merge_the_damage_of_those_that_redraw() {
        let quiet = Reply {
            handled: true,
            ..Reply::default()
        };
        assert_eq!(quiet.merge(Reply::repaint(A)).damage, A);
        assert_eq!(Reply::repaint(A).merge(quiet).damage, A);
        let both = Reply::repaint(A).merge(Reply::repaint(B));
        assert_eq!(both.damage, A.union(B));
        let old_style = Reply {
            redraw: true,
            ..Reply::default()
        };
        assert_eq!(both.merge(old_style).damage, Damage::All);
    }
}
