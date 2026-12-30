//! [RetainedFrame]: a partial paint gives exactly the pixels of a full one
//! inside the damage and leaves all others alone.
#![forbid(unsafe_code)]
mod common;

use common::book;
use stavro_graphics::nest::Placement;
use stavro_graphics::{
    Affine, Blend, Cap, Damage, Glyph, GradientStop, Image, Join, Layer, Mask, Offscreen, Paint,
    Painter, Path, Point, Rect, Rgba, Shadow, Stroke,
};
use stavro_graphics_skia::{fonts::bundled, PixelRect, RasterSurface, RetainedError};
use stavro_graphics_skia::{FontBook, OffscreenPool, RetainedFrame};

const SIZE: (u32, u32) = (240, 180);
const PAPER: Rgba = [250, 248, 240, 255];

struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
    fn within(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.below(10_000) as f64 / 10_000.
    }
    fn at(&mut self) -> Point {
        Point(self.within(-20., 180.), self.within(-20., 140.))
    }
    fn color(&mut self) -> Rgba {
        let mut c = || self.below(256) as u8;
        [c(), c(), c(), 60 + c() / 2]
    }
}

/// Some of everything the painter has, nested in layers and transforms.
fn scene(p: &mut dyn Painter, r: &mut Random, image: &Image, depth: u32) {
    for _ in 0..7 {
        let (a, b, c) = (r.at(), r.at(), r.color());
        let size = (r.within(2., 50.), r.within(2., 40.));
        let boxed = Rect(a.0, a.1, size.0, size.1);
        let width = r.within(0.3, 9.);
        match r.below(if depth < 2 { 12 } else { 8 }) {
            0 => p.fill(boxed, c),
            1 => p.line(a, b, width, c),
            2 => p.polyline(&[a, b, r.at()], width, c),
            3 => p.fill_path(&Path::ellipse(a, size.0, size.1), &c.into()),
            4 => {
                let mut s = Stroke::new(width);
                s.join = [Join::Miter, Join::Round, Join::Bevel][r.below(3) as usize];
                s.cap = [Cap::Butt, Cap::Round, Cap::Square][r.below(3) as usize];
                s.miter_limit = 12.;
                // A sharp corner: a long miter.
                let tip = Point(a.0 + 30., a.1 + r.within(1., 9.));
                p.stroke_path(
                    &Path::polyline(&[a, tip, Point(a.0, a.1 + 9.)]),
                    &s,
                    &c.into(),
                );
            }
            5 => p.draw_image(image, image.bounds(), boxed, 0.8),
            6 | 7 => {
                let glyph = |i: u32| Glyph {
                    id: 40 + i as u16,
                    baseline: Point(a.0 + 9. * f64::from(i), a.1),
                };
                let glyphs: Vec<_> = (0..6).map(glyph).collect();
                p.glyphs(bundled::TEXT, r.within(8., 26.), &glyphs, c);
            }
            8 => {
                p.save();
                p.concat(Affine::rotate_about(r.within(-1., 1.), a));
                p.concat(Affine::scale(r.within(0.5, 1.6), r.within(0.5, 1.6)));
                p.clip(Rect(a.0 - 40., a.1 - 40., 120., 90.));
                scene(p, r, image, depth + 1);
                p.restore();
            }
            kind => {
                let stop = |offset, alpha| GradientStop {
                    offset,
                    color: [0, 0, 0, alpha],
                };
                let mut layer = Layer::opacity(0.7);
                match kind {
                    9 => {
                        layer = layer.shadow(Shadow {
                            offset: Point(r.within(-20., 20.), r.within(-20., 20.)),
                            blur: r.within(0., 6.),
                            color: [20, 0, 40, 200],
                        })
                    }
                    10 => {
                        layer = layer.mask(Mask::Paint(Paint::Radial {
                            center: a,
                            radius: 70.,
                            stops: vec![stop(0., 255), stop(1., 0)],
                        }))
                    }
                    _ => layer = layer.blend(Blend::Multiply),
                }
                p.save_layer(&layer);
                scene(p, r, image, depth + 1);
                p.restore();
            }
        }
    }
}

/// A source for the scenes' images.
fn picture(fonts: &FontBook) -> Image {
    let mut pool = OffscreenPool::new();
    pool.raster(fonts)
        .paint(40., 30., 2., None, &mut |p| {
            p.fill(Rect(0., 0., 40., 30.), [90, 160, 40, 255]);
            p.fill_path(&Path::circle(Point(20., 15.), 11.), &PAPER.into());
        })
        .unwrap()
}

#[test]
fn random_scenes_match_inside_the_damage_and_stay_outside() {
    let fonts = book();
    let image = picture(&fonts);
    let draw = |seed: u64| {
        let (image, mut r) = (&image, Random(seed));
        move |p: &mut dyn Painter| scene(p, &mut r, image, 0)
    };
    let mut r = Random(7);
    for seed in 0..150 {
        let scale = [1., 1.5, 2., 1.37][r.below(4) as usize];
        let part = |damage, seed, frame: &mut RetainedFrame| {
            frame
                .paint(SIZE, scale, PAPER, &fonts, damage, draw(seed))
                .unwrap()
        };
        let mut frame = RetainedFrame::default();
        // Two different scenes, so a pixel painted too much or too little
        // shows.
        part(Damage::All, seed + 1000, &mut frame);
        let old = frame.data().to_vec();
        let mut one = || Damage::rect(Rect(r.at().0, r.at().1, 30., 21.5), 0.);
        let damage = one().union(if seed % 3 == 0 { Damage::NONE } else { one() });
        let areas = part(damage, seed, &mut frame);
        let new = frame.data().to_vec();
        part(Damage::All, seed, &mut frame);
        let full = frame.data();
        for i in 0..(SIZE.0 * SIZE.1) {
            let (x, y) = (i % SIZE.0, i / SIZE.0);
            let inside = areas
                .iter()
                .any(|a| (a.x..a.x + a.w).contains(&x) && (a.y..a.y + a.h).contains(&y));
            let px = i as usize * 4..i as usize * 4 + 4;
            let want = if inside { full } else { &old[..] };
            assert_eq!(
                new[px.clone()],
                want[px],
                "scene {seed}, scale {scale}, pixel ({x}, {y}), inside {inside}, {areas:?}"
            );
        }
    }
}

#[test]
fn a_full_frame_is_what_a_raster_surface_draws() {
    let fonts = book();
    let image = picture(&fonts);
    let mut frame = RetainedFrame::default();
    let draw = |p: &mut dyn Painter| scene(p, &mut Random(3), &image, 0);
    frame
        .paint(SIZE, 1.5, PAPER, &fonts, Damage::NONE, draw)
        .unwrap();
    let mut surface = RasterSurface::new(SIZE.0, SIZE.1, 1.5).unwrap();
    surface.clear(PAPER);
    draw(&mut surface.painter(&fonts));
    assert_eq!(frame.data(), surface.pixels().data);
}

#[test]
fn only_a_valid_frame_is_repainted_in_part() {
    let fonts = book();
    let mut frame = RetainedFrame::default();
    let small = Damage::rect(Rect(10., 10., 5., 5.), 0.);
    let full = [PixelRect::full(SIZE.0, SIZE.1), PixelRect::default()];
    let fill = |p: &mut dyn Painter| p.fill(Rect(0., 0., 50., 50.), [1, 2, 3, 255]);
    let mut paint = |size, scale, paper, damage, bad: bool| {
        frame.paint(size, scale, paper, &fonts, damage, |p| {
            fill(p);
            if bad {
                p.fill(Rect(f64::NAN, 0., 1., 1.), PAPER);
            }
        })
    };
    let part = PixelRect {
        x: 9,
        y: 9,
        w: 7,
        h: 7,
    };
    assert_eq!(paint(SIZE, 1., PAPER, small, false).unwrap(), full);
    assert_eq!(paint(SIZE, 1., PAPER, small, false).unwrap()[0], part);
    let nothing = paint(SIZE, 1., PAPER, Damage::NONE, false).unwrap();
    assert_eq!(nothing.map(PixelRect::area), [0, 0]);
    assert_eq!(paint(SIZE, 2., PAPER, small, false).unwrap(), full, "scale");
    let black = [0, 0, 0, 255];
    assert_eq!(paint(SIZE, 2., black, small, false).unwrap(), full);
    let turned = (SIZE.1, SIZE.0);
    let whole = PixelRect::full(turned.0, turned.1);
    assert_eq!(paint(turned, 2., black, small, false).unwrap()[0], whole);
    let refused = paint(turned, 2., black, small, true);
    assert!(matches!(refused, Err(RetainedError::Paint(_))));
    assert_eq!(paint(turned, 2., black, small, false).unwrap()[0], whole);
    let outside = Damage::rect(Rect(5000., 5000., 5., 5.), 0.);
    let nothing = paint(turned, 2., black, outside, false).unwrap();
    assert_eq!(nothing.map(PixelRect::area), [0, 0]);
    let none = paint((0, 0), 1., PAPER, small, false);
    assert_eq!(none, Err(RetainedError::Surface));
}

/// What a parent does with a child's damage, with geometry alone: place the
/// child, map its damage and repaint that part.
#[test]
fn a_childs_mapped_damage_repaints_what_changed() {
    let fonts = book();
    let places = [
        Placement::at(Point(30., 20.), (60., 50.)),
        Placement::new(
            Affine::scale(1.5, 1.5)
                .then(Affine::rotate(0.4))
                .then(Affine::translate(90., 30.)),
            Rect(0., 0., 60., 50.),
        ),
    ];
    // A dot in the child, across the child's right edge at the second x.
    let dot = |x: f64| Rect(x, 12., 14., 14.);
    let scene = |place: Placement, x: f64| {
        move |p: &mut dyn Painter| {
            p.fill(Rect(0., 0., 240., 90.), [225, 230, 240, 255]);
            p.save();
            place.enter(p);
            p.fill(Rect(-9., -9., 200., 200.), [90, 160, 40, 255]);
            p.fill_path(&Path::ellipse(Point(x + 7., 19.), 7., 7.), &PAPER.into());
            p.restore();
        }
    };
    for (place, scale) in places.into_iter().flat_map(|p| [(p, 1.), (p, 1.5)]) {
        let run = |damage| {
            let mut frame = RetainedFrame::default();
            let mut paint = |damage, x| {
                frame
                    .paint(SIZE, scale, PAPER, &fonts, damage, scene(place, x))
                    .unwrap()
            };
            paint(Damage::All, 5.);
            let areas = paint(damage, 52.);
            (frame.data().to_vec(), areas.map(PixelRect::area))
        };
        let changed = Damage::rect(dot(5.), 1.).union(Damage::rect(dot(52.), 1.));
        let (full, [all, _]) = run(Damage::All);
        let (part, areas) = run(place.damage_to_parent(changed));
        assert!(part == full, "{place:?} at {scale}");
        assert!(areas[0] + areas[1] < all / 4, "{areas:?} of {all}");
        // In the child's own coordinates the damage is in the wrong place.
        assert!(run(changed).0 != full, "{place:?} at {scale}");
    }
}
