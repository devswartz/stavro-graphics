//! A child placed in a parent with geometry alone: transform, clip, bounds,
//! hit and damage. No view, event, router or loop.
#![forbid(unsafe_code)]
use stavro_graphics::nest::Placement;
use stavro_graphics::recording::{states, Clip, Op, State, Surface};
use stavro_graphics::{Affine, Damage, Painter, Point, Rect, Rgba};

const INK: Rgba = [1, 2, 3, 255];
/// Fills far more than any clip here lets through.
const BIG: Rect = Rect(-1000., -1000., 3000., 3000.);

/// Twice the size at (80, 80), clipped to 20 x 20 of its own units.
fn child() -> Placement {
    Placement::new(
        Affine::scale(2., 2.).then(Affine::translate(80., 80.)),
        Rect(0., 0., 20., 20.),
    )
}

/// The states at every fill, in order.
fn fills(draw: impl FnOnce(&mut dyn Painter)) -> Vec<State> {
    let mut s = Surface::default();
    draw(&mut s.painter());
    let all = states(&s.ops);
    let is_fill = |i: &usize| matches!(s.ops[*i], Op::Fill(..));
    (0..all.len())
        .filter(is_fill)
        .map(|i| all[i].clone())
        .collect()
}

/// Whether a point of the outermost space shows ink of a fill in `state`:
/// it is inside every clip, each in the space it was set in.
fn shows(state: &State, at: Point) -> bool {
    state.clips.iter().all(|c| match c {
        Clip::Rect(m, r) => m.invert().is_some_and(|m| r.contains(m.apply(at))),
        other => panic!("only rectangles here: {other:?}"),
    })
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Damage {
    Damage::rect(Rect(x, y, w, h), 0.)
}

#[test]
fn a_child_draws_inside_its_own_clip_and_the_parents() {
    // The parent sits at (5, 0) and shows (0, 0) to (100, 100).
    let parent = Rect(0., 0., 100., 100.);
    let drawn = fills(|p| {
        p.save();
        p.concat(Affine::translate(5., 0.));
        p.clip(parent);
        p.save();
        child().enter(p);
        p.fill(BIG, INK);
        p.restore();
        p.fill(BIG, INK); // the parent again
        p.restore();
        p.fill(BIG, INK); // and outside it
    });
    let [inner, after, outside] = &drawn[..] else {
        panic!("three fills: {}", drawn.len());
    };
    assert_eq!(inner.matrix.apply(Point(1., 1.)), Point(87., 82.));
    assert_eq!(inner.clips.len(), 2);
    // The child is (85, 80) to (125, 120), the parent ends at (105, 100).
    assert!(shows(inner, Point(86., 81.)));
    assert!(shows(inner, Point(104., 99.)));
    assert!(!shows(inner, Point(84., 81.)), "left of the child");
    assert!(!shows(inner, Point(106., 90.)), "right of the parent");
    assert!(!shows(inner, Point(90., 101.)), "below the parent");
    // The child's transform and clip end with it.
    assert_eq!(after.matrix, Affine::translate(5., 0.));
    assert!(shows(after, Point(20., 20.)));
    assert!(!shows(after, Point(106., 90.)));
    assert_eq!(*outside, State::default());
}

#[test]
fn placing_without_the_parents_clip_would_show_more() {
    let drawn = fills(|p| {
        p.concat(Affine::translate(5., 0.));
        child().enter(p);
        p.fill(BIG, INK);
    });
    assert!(shows(&drawn[0], Point(106., 90.)));
    assert!(!shows(&drawn[0], Point(126., 90.)));
}

#[test]
fn bounds_cover_the_clip_in_the_parent() {
    assert_eq!(child().bounds(), Rect(80., 80., 40., 40.));
    assert_eq!(child().moved(-3., 4.).bounds(), Rect(77., 84., 40., 40.));
    // The clip's own origin counts.
    let inset = Placement::new(child().to_parent, Rect(5., 0., 10., 20.));
    assert_eq!(inset.bounds(), Rect(90., 80., 20., 40.));
    // A quarter turn swaps the sides; mirrored stays a positive size.
    let quarter = Affine {
        a: 0.,
        b: 1.,
        c: -1.,
        d: 0.,
        e: 50.,
        f: 0.,
    };
    let turned = Placement::new(quarter, Rect(0., 0., 30., 10.));
    assert_eq!(turned.bounds(), Rect(40., 0., 10., 30.));
    let mirrored = Placement::new(Affine::scale(-1., 1.), Rect(0., 0., 30., 10.));
    assert_eq!(mirrored.bounds(), Rect(-30., 0., 30., 10.));
}

#[test]
fn a_hit_is_inside_the_clip_in_child_coordinates() {
    assert_eq!(child().hit(Point(90., 100.)), Some(Point(5., 10.)));
    assert_eq!(child().hit(Point(79., 100.)), None);
    // Outside the clip the point still maps.
    assert_eq!(child().to_child(Point(70., 100.)), Some(Point(-5., 10.)));
    let flat = Placement::new(Affine::scale(0., 1.), Rect(0., 0., 20., 20.));
    assert_eq!(flat.hit(Point(0., 5.)), None);
}

#[test]
fn a_childs_damage_is_mapped_and_clipped() {
    let to = |d: Damage| child().damage_to_parent(d);
    assert_eq!(to(rect(5., 5., 5., 5.)), rect(90., 90., 10., 10.));
    // What sticks out of the child is not drawn, so not damaged.
    let out = rect(15., -5., 90., 10.);
    assert_eq!(to(out), rect(110., 80., 10., 10.));
    assert_ne!(to(out), out.mapped(child().to_parent), "mapped alone");
    assert!(to(rect(30., 30., 5., 5.)).is_none());
    assert!(to(Damage::NONE).is_none());
    assert_eq!(to(Damage::All), Damage::All);
    // Two places stay two.
    let two = rect(0., 0., 2., 2.).union(rect(18., 18., 2., 2.));
    let both = rect(80., 80., 4., 4.).union(rect(116., 116., 4., 4.));
    assert_eq!(to(two), both);
    assert_ne!(both, rect(80., 80., 40., 40.));
}

#[test]
fn damage_passes_through_two_parents() {
    let middle = Placement::at(Point(10., 0.), (100., 100.));
    let up = |d: Damage| middle.damage_to_parent(child().damage_to_parent(d));
    assert_eq!(up(rect(5., 5., 5., 5.)), rect(100., 90., 10., 10.));
    // The child reaches 120, the middle one ends at 100.
    assert_eq!(up(rect(0., 0., 20., 20.)), rect(90., 80., 20., 20.));
    assert!(up(rect(12., 0., 5., 5.)).is_none());
}
