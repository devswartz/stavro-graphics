//! M5 backend tests: images, layers (opacity, blend, masks, shadows) and
//! CPU offscreen surfaces. No window or GPU.
#![forbid(unsafe_code)]
mod common;

use common::*;
use stavro_graphics::{
    Blend, GradientStop, Image, Layer, Mask, Offscreen, Paint, Painter, Point, Rect, Rgba, Shadow,
    View,
};
use stavro_graphics_skia::{
    image_pixels, load_image, OffscreenPool, PaintError, Pixels, RasterSurface,
};

const WHITE: Rgba = [255, 255, 255, 255];

fn draw(w: u32, h: u32, scale: f64, f: impl FnOnce(&mut dyn Painter)) -> (Pixels, Vec<PaintError>) {
    let fonts = book();
    let mut s = RasterSurface::new(w, h, scale).unwrap();
    s.clear(WHITE);
    f(&mut s.painter(&fonts));
    let errors = s.take_errors();
    (s.pixels(), errors)
}

fn near(a: Rgba, b: Rgba, tol: u8) -> bool {
    (0..4).all(|i| a[i].abs_diff(b[i]) <= tol)
}

/// A small view with text, a gradient and lines: something worth caching.
struct Card(LanguageAndMusic);

impl View for Card {
    fn render(&self, p: &mut dyn Painter) {
        p.fill_path(
            &stavro_graphics::Path::rounded_rect(Rect(4., 4., 412., 40.), 8.),
            &Paint::Linear {
                start: Point(4., 0.),
                end: Point(416., 0.),
                stops: vec![
                    GradientStop::new(0., [200, 220, 255, 255]),
                    GradientStop::new(1., [255, 210, 180, 255]),
                ],
            },
        );
        self.0.render(p);
    }
}

/// A checkerboard image made by rendering a view offscreen.
struct Checker;

impl View for Checker {
    fn render(&self, p: &mut dyn Painter) {
        for y in 0..8 {
            for x in 0..8 {
                let c = if (x + y) % 2 == 0 {
                    [200, 30, 30, 255]
                } else {
                    [30, 30, 200, 255]
                };
                p.fill(Rect(f64::from(x) * 8., f64::from(y) * 8., 8., 8.), c);
            }
        }
    }
}

#[test]
fn cached_view_matches_direct_render_at_aligned_positions() {
    let fonts = book();
    let card = Card(LanguageAndMusic::new(&fonts));
    for scale in [1., 1.25, 2.] {
        let mut pool = OffscreenPool::new();
        let image = pool
            .raster(&fonts)
            .render(&card, 420., 200., scale, None)
            .unwrap();
        assert_eq!(image.scale(), scale);
        let at = Point(20., 12.); // multiples of 4: whole pixels at 1.25
        let (direct, e1) = draw(480, 240, scale, |p| {
            p.save();
            p.transform(stavro_graphics::Transform {
                offset: at,
                scale: 1.,
            });
            card.render(p);
            p.restore();
        });
        let (cached, e2) = draw(480, 240, scale, |p| {
            p.draw_image(&image, image.bounds(), Rect(at.0, at.1, 420., 200.), 1.)
        });
        assert!(e1.is_empty() && e2.is_empty(), "{e1:?} {e2:?}");
        let mut worst = 0;
        let mut off = 0;
        for (a, b) in direct.data.chunks(4).zip(cached.data.chunks(4)) {
            let d = (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap();
            worst = worst.max(d);
            off += usize::from(d > 2);
        }
        // Text and anti-aliased edges are composited twice (once into the
        // transparent cache, then over white), so edges may differ by a
        // rounding step; flat areas are exact. (On the CPU raster they match
        // exactly today.)
        assert!(
            worst <= 1 && off == 0,
            "scale {scale}: worst {worst}, {off} px > 2"
        );
    }
}

#[test]
fn recycled_surfaces_do_not_grow() {
    let fonts = book();
    let mut pool = OffscreenPool::new();
    let mut image = pool
        .raster(&fonts)
        .render(&Checker, 64., 64., 1., None)
        .unwrap();
    let first = image.id();
    for _ in 0..10 {
        image = pool
            .raster(&fonts)
            .render(&Checker, 64., 64., 1., Some(image))
            .unwrap();
    }
    assert_ne!(image.id(), first, "every render is new content");
    let s = pool.stats();
    assert_eq!(
        (s.renders, s.surfaces_created, s.surfaces_reused),
        (11, 1, 10)
    );
    assert_eq!(s.live_surfaces, 1);
    // A shared handle cannot be recycled: its content must stay valid.
    let keep = image.clone();
    let other = pool
        .raster(&fonts)
        .render(&Checker, 64., 64., 1., Some(image))
        .unwrap();
    assert_eq!(pool.stats().surfaces_created, 2);
    assert_eq!(pool.stats().live_surfaces, 2);
    assert_eq!(image_pixels(&keep).unwrap().get(4, 4), [200, 30, 30, 255]);
    drop((keep, other));
    assert_eq!(pool.stats().live_surfaces, 0);
}

#[test]
fn crop_scale_and_fade_an_image() {
    let fonts = book();
    let mut pool = OffscreenPool::new();
    let image = pool
        .raster(&fonts)
        .render(&Checker, 64., 64., 1., None)
        .unwrap();
    let (px, e) = draw(100, 100, 1., |p| {
        // The second cell (blue) scaled 10x into a 80x80 square.
        p.draw_image(&image, Rect(8., 0., 8., 8.), Rect(10., 10., 80., 80.), 1.);
    });
    assert!(e.is_empty());
    assert_eq!(px.get(50, 50), [30, 30, 200, 255]);
    assert_eq!(
        px.get(11, 11),
        [30, 30, 200, 255],
        "strict crop: no red bleed"
    );
    assert_eq!(px.get(5, 5), WHITE);
    let (px, _) = draw(100, 100, 1., |p| {
        p.draw_image(&image, Rect(0., 0., 8., 8.), Rect(0., 0., 50., 50.), 0.5);
        // src beyond the image is clamped (and dst shrunk to match).
        p.draw_image(&image, Rect(60., 60., 8., 8.), Rect(50., 50., 40., 40.), 1.);
    });
    assert!(
        near(px.get(20, 20), [228, 143, 143, 255], 2),
        "{:?}",
        px.get(20, 20)
    );
    assert_eq!(px.get(55, 55), [200, 30, 30, 255], "cell (7,7) is red");
    assert_eq!(px.get(75, 75), WHITE, "clamped part draws nothing");
}

#[test]
fn layer_opacity_blend_and_shadow() {
    let (px, e) = draw(120, 60, 1., |p| {
        p.save_layer(&Layer::opacity(0.5));
        p.fill(Rect(0., 0., 40., 40.), [0, 0, 0, 255]);
        p.fill(Rect(20., 20., 40., 40.), [0, 0, 0, 255]);
        p.restore();
        p.fill(Rect(70., 0., 50., 60.), [255, 255, 0, 255]);
        p.save_layer(&Layer::default().blend(Blend::Multiply));
        p.fill(Rect(80., 0., 30., 30.), [0, 255, 255, 255]);
        p.restore();
    });
    assert!(e.is_empty());
    // One group fade: the overlap is not darker than the rest.
    assert!(
        near(px.get(10, 10), [128, 128, 128, 255], 2),
        "{:?}",
        px.get(10, 10)
    );
    assert_eq!(px.get(30, 30), px.get(10, 10));
    assert_eq!(px.get(90, 10), [0, 255, 0, 255], "multiply yellow x cyan");

    let (px, e) = draw(200, 200, 2., |p| {
        p.save_layer(&Layer::default().shadow(Shadow {
            offset: Point(6., 6.),
            blur: 2.,
            color: [0, 0, 0, 128],
        }));
        p.fill(Rect(10., 10., 20., 20.), [255, 0, 0, 255]);
        p.restore();
    });
    assert!(e.is_empty());
    assert_eq!(px.get(40, 40), [255, 0, 0, 255], "content on top");
    let shadow = px.get(66, 66); // logical (33, 33): under the offset copy only
    assert!(shadow[0] < 200 && shadow[0] == shadow[2], "{shadow:?}");
    assert_eq!(px.get(150, 150), WHITE);
}

#[test]
fn paint_and_image_masks() {
    let fade = Mask::Paint(Paint::Linear {
        start: Point(0., 0.),
        end: Point(100., 0.),
        stops: vec![
            GradientStop::new(0., [0, 0, 0, 255]),
            GradientStop::new(1., [0, 0, 0, 0]),
        ],
    });
    let (px, e) = draw(100, 20, 1., |p| {
        p.save_layer(&Layer::default().mask(fade.clone()));
        // The layer's own transform must not move the mask.
        p.transform(stavro_graphics::Transform {
            offset: Point(0., 0.),
            scale: 2.,
        });
        p.fill(Rect(0., 0., 50., 10.), [0, 0, 0, 255]);
        p.restore();
    });
    assert!(e.is_empty(), "{e:?}");
    assert!(px.get(2, 10)[0] < 10, "opaque at the start");
    assert!(
        near(px.get(50, 10), [128, 128, 128, 255], 2),
        "{:?}",
        px.get(50, 10)
    );
    assert!(px.get(98, 10)[0] > 245, "faded out");

    // An image mask: only the opaque cells of a half-transparent image
    // keep the layer; outside dst the layer is hidden.
    struct Half;
    impl View for Half {
        fn render(&self, p: &mut dyn Painter) {
            p.fill(Rect(0., 0., 10., 20.), [0, 0, 0, 255]);
        }
    }
    let fonts = book();
    let mut pool = OffscreenPool::new();
    let mask = pool
        .raster(&fonts)
        .render(&Half, 20., 20., 1., None)
        .unwrap();
    let (px, e) = draw(100, 100, 1., |p| {
        p.save_layer(&Layer::default().mask(Mask::Image {
            image: mask.clone(),
            src: mask.bounds(),
            dst: Rect(20., 20., 40., 40.),
        }));
        p.fill(Rect(0., 0., 100., 100.), [0, 120, 0, 255]);
        p.restore();
    });
    assert!(e.is_empty(), "{e:?}");
    assert_eq!(px.get(30, 40), [0, 120, 0, 255]);
    assert_eq!(px.get(50, 40), WHITE, "transparent half of the mask");
    assert_eq!(px.get(10, 10), WHITE, "outside the mask");
}

#[test]
fn bad_images_and_layers_are_reported() {
    let foreign = Image::new(4, 4, 1., ());
    let (px, e) = draw(20, 20, 1., |p| {
        p.draw_image(&foreign, foreign.bounds(), Rect(0., 0., 20., 20.), 1.);
        p.save_layer(&Layer::opacity(2.));
        p.fill(Rect(0., 0., 5., 5.), [0, 0, 0, 255]);
        p.restore();
        p.save_layer(&Layer::default());
    });
    assert_eq!(
        e,
        vec![
            PaintError::ForeignImage,
            PaintError::InvalidLayer("layer opacity must be within 0..=1"),
            PaintError::UnbalancedSave(1),
        ]
    );
    assert_eq!(
        px.get(2, 2),
        [0, 0, 0, 255],
        "a bad layer still draws plainly"
    );
}

#[test]
fn decoded_images_round_trip() {
    let fonts = book();
    let mut s = RasterSurface::new(16, 8, 1.).unwrap();
    s.clear([10, 200, 30, 255]);
    {
        let mut p = s.painter(&fonts);
        p.fill(Rect(8., 0., 8., 8.), [250, 10, 10, 255]);
    }
    let png = s.encode_png().unwrap();
    let image = load_image(&png, 2.).unwrap();
    assert_eq!(image.pixel_size(), (16, 8));
    assert_eq!(image.size(), (8., 4.));
    let px = image_pixels(&image).unwrap();
    assert_eq!(px.get(12, 4), [250, 10, 10, 255]);
    assert!(load_image(b"not an image", 1.).is_none());
}
