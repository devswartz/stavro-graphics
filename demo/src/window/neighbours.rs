//! On the GPU a shape's pixels depend on that shape alone, not on what else
//! the frame draws. Without this a frame drawn in part differs from a whole
//! one: Skia batches rectangles, and one skewed quad (or a line drawn as a
//! line) changes how its whole batch computes the edges.

use super::BACKDROP;
use stavro_graphics::path::{Cap, Path, Verb};
use stavro_graphics::{
    Affine, Damage, Image, Offscreen, Paint, Painter, Point, Rect, Rgba, Stroke,
};
use stavro_graphics_skia::{FontBook, GlSurface};

const INK: Rgba = [33, 39, 46, 255];
/// The compared shape lies left of this, everything drawn beside it right.
const SPLIT: f64 = 100.;
const SKEW: Affine = Affine {
    a: 1.,
    b: 0.1,
    c: 0.4,
    d: 1.,
    e: 160.,
    f: 20.,
};

type Draw<'a> = Box<dyn Fn(&mut dyn Painter) + 'a>;

fn path(points: &[(f64, f64)]) -> Path {
    let mut p = Path::default();
    for (i, &(x, y)) in points.iter().enumerate() {
        p.verbs.push(match i {
            0 => Verb::Move(Point(x, y)),
            _ => Verb::Line(Point(x, y)),
        });
    }
    p
}

fn skewed(p: &mut dyn Painter, draw: impl FnOnce(&mut dyn Painter)) {
    p.save();
    p.concat(SKEW);
    draw(p);
    p.restore();
}

/// Draws over the whole surface: its next frame must be a whole one.
pub(super) fn check(surface: &mut GlSurface, book: &FontBook, scale: f64) -> Result<(), String> {
    let mut offscreen = surface.offscreen(book);
    let image: Image = offscreen
        .paint(20., 20., scale, None, &mut |p| {
            p.fill(Rect(0., 0., 20., 20.), [200, 30, 30, 255]);
        })
        .map_err(|e| e.to_string())?;
    let whole = Rect(0., 0., 20., 20.);
    let shapes: [(&str, Draw); 4] = [
        // Under a pixel wide, over two pixel columns.
        (
            "stem",
            Box::new(|p| p.fill(Rect(20.9 / scale, 21., 0.8 / scale, 25.), INK)),
        ),
        (
            "rectangle",
            Box::new(|p| p.fill(Rect(20.3, 21.3, 30.4, 24.4), INK)),
        ),
        (
            "line",
            Box::new(|p| p.line(Point(20.3, 30.4), Point(60.6, 30.4), 0.7, INK)),
        ),
        (
            "image",
            Box::new(|p| p.draw_image(&image, whole, Rect(20.3, 21.3, 30.4, 30.3), 1.)),
        ),
    ];
    let slanted = || path(&[(150., 20.), (220., 50.)]);
    let beside: [(&str, Draw); 7] = [
        (
            "slanted line",
            Box::new(|p| p.line(Point(150., 20.), Point(220., 50.), 2., INK)),
        ),
        (
            "upright line",
            Box::new(|p| p.line(Point(150., 20.4), Point(220., 20.4), 0.8, INK)),
        ),
        (
            "stroked path",
            Box::new(|p| p.stroke_path(&slanted(), &Stroke::new(2.), &Paint::Solid(INK))),
        ),
        (
            "skewed rectangle",
            Box::new(|p| skewed(p, |p| p.fill(whole, INK))),
        ),
        (
            "skewed path",
            Box::new(|p| {
                let mut square = path(&[(0., 0.), (20., 0.), (20., 20.), (0., 20.)]);
                square.verbs.push(Verb::Close);
                skewed(p, |p| p.fill_path(&square, &Paint::Solid(INK)));
            }),
        ),
        (
            "skewed image",
            Box::new(|p| skewed(p, |p| p.draw_image(&image, whole, whole, 1.))),
        ),
        (
            "skewed point",
            Box::new(|p| {
                let mut square = Stroke::new(9.);
                square.cap = Cap::Square;
                let point = path(&[(5., 5.), (5., 5.)]);
                skewed(p, |p| p.stroke_path(&point, &square, &Paint::Solid(INK)));
            }),
        ),
    ];
    // Left of the split and right of it.
    let mut frame = |draws: &[&Draw]| -> Result<[Vec<u8>; 2], String> {
        surface
            .paint(BACKDROP, book, Damage::All, |p| {
                draws.iter().for_each(|draw| draw(p));
            })
            .map_err(|e| format!("{e:?}"))?;
        let pixels = surface.pixels().ok_or("GPU readback failed")?;
        let split = (SPLIT * scale) as usize * 4;
        let mut sides = [Vec::new(), Vec::new()];
        for row in pixels.data.chunks(pixels.width as usize * 4) {
            sides[0].extend_from_slice(&row[..split]);
            sides[1].extend_from_slice(&row[split..]);
        }
        Ok(sides)
    };
    let empty = frame(&[])?;
    for (name, shape) in &shapes {
        let alone = frame(&[shape])?;
        // Controls: both sides show a difference when there is one.
        if alone[0] == empty[0] || alone[1] != empty[1] {
            return Err(format!("the {name} is not where it is compared"));
        }
        for (other, draw) in &beside {
            let both = frame(&[shape, draw])?;
            if both[1] == empty[1] {
                return Err(format!("the {other} was not drawn"));
            }
            if both[0] != alone[0] {
                return Err(format!("a {other} elsewhere changes the {name}'s pixels"));
            }
        }
    }
    Ok(())
}
