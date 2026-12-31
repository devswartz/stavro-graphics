//! The work counters: a known scene gives known numbers, an extra replay is
//! caught, and so is damage that is too small.
#![forbid(unsafe_code)]

use stavro_graphics_sdk::fonts::bundled;
use stavro_graphics_sdk::{
    Affine, Damage, FontBook, Glyph, Layer, Offscreen, OffscreenPool, Painter, Path, Point,
    RasterSurface, Rect, RetainedFrame, Shadow, Stroke, TextMeasure, TextStyle, Work, WorkMeter,
};

const INK: [u8; 4] = [32, 39, 47, 255];
const PAPER: [u8; 4] = [255; 4];

fn word() -> Vec<Glyph> {
    let style = TextStyle {
        fonts: &[bundled::TEXT],
        size: 12.,
    };
    let fonts = bundled::book().unwrap();
    let line = fonts.layout("word", style, f64::INFINITY).unwrap();
    line.place(Point(10., 60.))[0].glyphs.clone()
}

/// Two fills, a line, a path, four glyphs, a layer and what is in it.
fn scene(p: &mut dyn Painter, word: &[Glyph]) {
    p.fill(Rect(10., 10., 20., 10.), INK);
    p.fill(Rect(70., 70., 20., 20.), INK);
    p.line(Point(10., 30.), Point(40., 30.), 2., INK);
    p.fill_path(&Path::ellipse(Point(60., 20.), 8., 8.), &INK.into());
    p.glyphs(bundled::TEXT, 12., word, INK);
    p.save_layer(&Layer::opacity(0.5).bounds(Rect(40., 40., 10., 5.)));
    p.fill(Rect(40., 40., 10., 5.), INK);
    p.restore();
}

#[test]
fn a_known_scene_gives_known_numbers() {
    let (fonts, word) = (bundled::book().unwrap(), word());
    let mut whole = Work::default();
    (whole.replays, whole.shapes) = (1, 5);
    (whole.glyph_runs, whole.glyphs) = (1, 4);
    (whole.layers, whole.composited_pixels) = (1, 200);
    (whole.damage_pixels, whole.repainted_pixels) = (40_000, 40_000);

    // The same for every way to draw it whole, at two pixels per unit.
    let meter = WorkMeter::new();
    let mut raster = RasterSurface::new(200, 200, 2.).unwrap();
    raster.set_meter(Some(meter.clone()));
    scene(&mut raster.painter(&fonts), &word);
    assert_eq!(meter.take(), whole);
    let mut pool = OffscreenPool::new();
    pool.set_meter(Some(meter.clone()));
    pool.raster(&fonts)
        .paint(100., 100., 2., None, &mut |p| scene(p, &word))
        .unwrap();
    assert_eq!(meter.take(), whole);
    let mut frame = RetainedFrame::default();
    frame.set_meter(Some(meter.clone()));
    let mut paint = |damage| {
        frame
            .paint((200, 200), 2., PAPER, &fonts, damage, |p| scene(p, &word))
            .unwrap();
        meter.take()
    };
    // The first frame is whole, though the caller named no damage.
    let mut first = whole;
    first.damage_pixels = 0;
    assert_eq!(paint(Damage::NONE), first);

    // The first fill alone: the other five operations miss it. The layer is
    // composited all the same, empty.
    let mut part = Work::default();
    (part.replays, part.shapes, part.skipped) = (1, 1, 5);
    (part.layers, part.composited_pixels) = (1, 200);
    (part.damage_pixels, part.repainted_pixels) = (40 * 20, 42 * 22);
    assert_eq!(paint(Damage::rect(Rect(10., 10., 20., 10.), 0.)), part);
    // The caller's margin of one unit is two pixels on each side.
    let grown = paint(Damage::rect(Rect(10., 10., 20., 10.), 1.));
    assert_eq!(
        (grown.damage_pixels, grown.repainted_pixels),
        (44 * 24, 46 * 26)
    );
    assert_eq!(paint(Damage::NONE), Work::default(), "nothing to do");

    raster.set_meter(None);
    scene(&mut raster.painter(&fonts), &word);
    assert_eq!(meter.work(), Work::default(), "off");
}

/// [stavro_graphics_sdk::PlacedRun::draw] goes through other methods of the
/// painter, and still is one run. A run the painter refuses is none.
#[test]
fn a_placed_run_counts_once() {
    let fonts = bundled::book().unwrap();
    let style = TextStyle {
        fonts: &[bundled::TEXT],
        size: 12.,
    };
    let line = fonts.layout("word", style, f64::INFINITY).unwrap();
    let run = line.place(Point(10., 60.)).remove(0);
    let meter = WorkMeter::new();
    let mut raster = RasterSurface::new(200, 200, 2.).unwrap();
    raster.set_meter(Some(meter.clone()));
    run.draw(&mut raster.painter(&fonts), INK);
    let w = meter.take();
    assert_eq!((w.glyph_runs, w.glyphs, w.skipped), (1, 4, 0));
    assert!(raster.take_errors().is_empty());

    // Other fonts than it was measured with.
    let others = FontBook::from_bytes([("text", bundled::NOTO_SERIF)]).unwrap();
    run.draw(&mut raster.painter(&others), INK);
    assert_eq!(raster.take_errors().len(), 1);
    assert_eq!(meter.take().glyph_runs, 0);
}

#[test]
fn an_extra_replay_is_caught() {
    let (fonts, word) = (bundled::book().unwrap(), word());
    let meter = WorkMeter::new();
    let mut pool = OffscreenPool::new();
    pool.set_meter(Some(meter.clone()));
    let mut image = None;
    for expected in 1..=2 {
        let drawn = pool
            .raster(&fonts)
            .paint(100., 100., 1., image.take(), &mut |p| scene(p, &word));
        image = drawn.ok();
        let w = meter.work();
        assert_eq!((w.replays, w.glyph_runs), (expected, expected));
    }
}

/// A stroke and a shadow in a turned and scaled child, clipped by its parent:
/// the caller's margin makes a partial frame right, and one that leaves out
/// the stroke or the shadow shows.
#[test]
fn a_margin_that_is_too_small_is_caught() {
    let fonts = bundled::book().unwrap();
    let place = Affine {
        a: 1.13,
        b: 0.21,
        c: -0.17,
        d: 0.94,
        e: 21.3,
        f: 7.6,
    };
    let window = Rect(4.3, 3.1, 101.4, 88.9);
    let shape = |moved: f64| Rect(20. + moved, 24., 30., 18.);
    let draw = |p: &mut dyn Painter, moved: f64| {
        p.save();
        p.clip(window);
        p.concat(place);
        p.fill(Rect(0., 0., 90., 40.), [225, 232, 240, 255]);
        p.save_layer(&Layer::default().shadow(Shadow {
            offset: Point(3., 2.),
            blur: 1.5,
            color: [40, 0, 0, 255],
        }));
        let r = shape(moved);
        let corners = [
            Point(r.0, r.1),
            Point(r.0 + r.2, r.1),
            Point(r.0 + r.2, r.1 + r.3),
            Point(r.0, r.1 + r.3),
        ];
        let stroke = Stroke::new(5.);
        p.stroke_path(&Path::polyline(&corners), &stroke, &INK.into());
        p.restore();
        p.restore();
    };
    // Half the stroke (its mitres stay within that of a right angle's box),
    // the larger offset and three times the blur.
    let enough = 2.5 + 3. + 3. * 1.5;
    for scale in [1., 1.25, 1.5] {
        let wrong = |margin: f64| {
            let paint = |frame: &mut RetainedFrame, damage, moved| {
                frame
                    .paint((150, 140), scale, PAPER, &fonts, damage, |p| draw(p, moved))
                    .unwrap();
            };
            let (mut part, mut whole) = (RetainedFrame::default(), RetainedFrame::default());
            paint(&mut part, Damage::All, 0.);
            let damage = Damage::rect(shape(0.), margin)
                .union(Damage::rect(shape(6.5), margin))
                .mapped(place)
                .within(window);
            paint(&mut part, damage, 6.5);
            paint(&mut whole, Damage::All, 6.5);
            let pairs = part.data().chunks(4).zip(whole.data().chunks(4));
            pairs.filter(|(a, b)| a != b).count()
        };
        assert_eq!(wrong(enough), 0, "scale {scale}");
        assert!(wrong(2.5) > 0, "without the shadow, scale {scale}");
        assert!(wrong(0.) > wrong(2.5), "without both, scale {scale}");
    }
}
