//! A drawing-only consumer: it draws into an offscreen image and uses the
//! image again, with the core and this renderer and nothing else. No type
//! here handles input, focus, text input, accessibility or a window, and
//! none implements an interactive trait. Keep it so; that is what this file
//! shows. (`mod common` is left out for the same reason.)
#![forbid(unsafe_code)]

use stavro_graphics::{
    CountingPainter, Image, Offscreen, OffscreenError, PaintCounts, Painter, PlacedRun, Point,
    Rect, Rgba, TextMeasure, TextStyle, Transform,
};
use stavro_graphics_skia::{fonts::bundled, image_pixels, FontBook, OffscreenPool, RasterSurface};
use std::cell::Cell;

const PAPER: Rgba = [255, 253, 248, 255];
const INK: Rgba = [32, 39, 47, 255];
const CARET: Rgba = [200, 0, 0, 255];
const CLEAR: Rgba = [0; 4];
/// The page, in logical units.
const PAGE: (f64, f64) = (160., 60.);

fn line(fonts: &FontBook, text: &str) -> Vec<PlacedRun> {
    let style = TextStyle {
        fonts: &bundled::TEXT_FALLBACK,
        size: 18.,
    };
    let layout = fonts.layout(text, style, f64::INFINITY).unwrap();
    let mut runs = Vec::new();
    layout.lines[0].place_into(Point(8., 36.), &mut runs);
    runs
}

fn page(p: &mut dyn Painter, text: &[PlacedRun]) {
    p.fill(Rect(0., 0., PAGE.0, PAGE.1), PAPER);
    for run in text {
        run.draw(p, INK);
    }
}

/// A 360 x 80 unit frame at `scale` and what was drawn into it.
fn frame(fonts: &FontBook, scale: f64, f: impl Fn(&mut dyn Painter)) -> (Vec<u8>, PaintCounts) {
    let size = |v: f64| (v * scale) as u32;
    let mut s = RasterSurface::new(size(360.), size(80.), scale).unwrap();
    s.clear([255; 4]);
    let counts = Cell::new(PaintCounts::default());
    f(&mut CountingPainter::new(&mut s.painter(fonts), &counts));
    assert_eq!(s.take_errors(), []);
    (s.pixels().data, counts.get())
}

#[test]
fn a_page_drawn_once_is_used_twice() {
    let fonts = bundled::book().unwrap();
    let (text, other) = (line(&fonts, "office, café"), line(&fonts, "office, cafe"));
    // Whole pixels at every scale.
    let places = [Point(8., 12.), Point(184., 8.)];
    let caret = |p: &mut dyn Painter| p.fill(Rect(100., 24., 1., 20.), CARET);
    for scale in [1., 1.25, 2.] {
        let mut pool = OffscreenPool::new();
        let mut cache = |text: &[PlacedRun]| -> (Image, u32) {
            let mut calls = 0;
            let image = pool
                .raster(&fonts)
                .paint(PAGE.0, PAGE.1, scale, None, &mut |p| {
                    calls += 1;
                    page(p, text);
                })
                .unwrap();
            (image, calls)
        };
        let from_image = |image: &Image| {
            frame(&fonts, scale, |p| {
                for at in places {
                    let dst = Rect(at.0, at.1, PAGE.0, PAGE.1);
                    p.draw_image(image, image.bounds(), dst, 1.);
                }
                caret(p);
            })
        };
        let (direct, drawn) = frame(&fonts, scale, |p| {
            for offset in places {
                p.save();
                p.transform(Transform { offset, scale: 1. });
                page(p, &text);
                p.restore();
            }
            caret(p);
        });
        assert!(drawn.glyph_runs >= 2, "the page has text: {drawn:?}");

        let (image, calls) = cache(&text);
        assert_eq!(calls, 1);
        for _ in 0..2 {
            let (pixels, used) = from_image(&image);
            assert!(pixels == direct, "scale {scale}: the pixels differ");
            assert_eq!((used.images, used.glyph_runs, used.shapes), (2, 0, 1));
        }
        // The comparison sees a single changed letter.
        let (image, _) = cache(&other);
        assert!(from_image(&image).0 != direct, "scale {scale}: blind");
    }
}

#[test]
fn a_recycled_surface_holds_only_the_new_drawing() {
    let fonts = bundled::book().unwrap();
    let mut pool = OffscreenPool::new();
    let mut fill = |r: Rect, recycle| {
        pool.raster(&fonts)
            .paint(20., 10., 1., recycle, &mut |p| p.fill(r, INK))
            .unwrap()
    };
    let first = fill(Rect(0., 0., 20., 10.), None);
    let id = first.id();
    assert_eq!(image_pixels(&first).unwrap().get(15, 5), INK);
    let second = fill(Rect(0., 0., 10., 10.), Some(first));
    assert_ne!(second.id(), id, "new content, new id");
    let px = image_pixels(&second).unwrap();
    assert_eq!((px.get(5, 5), px.get(15, 5)), (INK, CLEAR));
    // A handle still in use keeps its pixels: a new surface is made.
    let third = fill(Rect(10., 0., 10., 10.), Some(second.clone()));
    let px = image_pixels(&third).unwrap();
    assert_eq!((px.get(5, 5), px.get(15, 5)), (CLEAR, INK));
    assert_eq!(image_pixels(&second).unwrap().get(5, 5), INK);
    let s = pool.stats();
    assert_eq!(
        (s.renders, s.surfaces_created, s.surfaces_reused),
        (3, 2, 1)
    );
    assert_eq!(s.live_surfaces, 2);
}

#[test]
fn bad_drawing_and_bad_sizes_are_errors() {
    let fonts = bundled::book().unwrap();
    let mut pool = OffscreenPool::new();
    let mut calls = 0;
    let bad = pool
        .raster(&fonts)
        .paint(0., 10., 1., None, &mut |_| calls += 1);
    assert_eq!(bad, Err(OffscreenError::BadSize(0., 10., 1.)));
    assert_eq!(calls, 0, "nothing to draw into");
    let bad = pool
        .raster(&fonts)
        .paint(10., 10., 1., None, &mut |p| p.save());
    assert!(matches!(bad, Err(OffscreenError::Paint(e)) if e.len() == 1));
    assert_eq!(pool.stats().live_surfaces, 0);
    let good = pool.raster(&fonts).paint(10., 10., 1., None, &mut |p| {
        p.save();
        p.restore();
    });
    assert!(good.is_ok());
}
