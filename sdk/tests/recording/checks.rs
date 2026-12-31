//! A recorded drawing replays as the drawing code draws, on any [Stage] of
//! the caret fixture. It uses the SDK alone.

use crate::fixture::{shape, Stage, FRACTIONAL, VIEW};
use stavro_graphics_sdk::fonts::bundled;
use stavro_graphics_sdk::{
    image_from_rgba, Affine, Cap, Damage, GradientStop, Image, Join, Layer, Mask, Mesh, Paint,
    Painter, Paragraph, Path, PixelRect, Point, Recording, Rect, Rgba, Shadow, Stroke, Transform,
};

const INK: Rgba = [32, 39, 47, 255];
const BLUE: Rgba = [40, 90, 200, 180];

/// Something of everything a painter can do.
pub struct Sample {
    text: Paragraph,
    picture: Image,
}

impl Sample {
    pub fn new(text: &str) -> Sample {
        let fonts = bundled::book().expect("the bundled fonts load");
        let rgba: Vec<u8> = (0..24 * 24u32)
            .flat_map(|i| [(i % 24 * 10) as u8, (i / 24 * 10) as u8, 120, 255])
            .collect();
        Sample {
            text: shape(&fonts, text),
            picture: image_from_rgba(24, 24, &rgba, 1.).expect("the sizes match"),
        }
    }

    /// `spelled` draws the text with what it says, for a PDF.
    pub fn draw(&self, p: &mut dyn Painter, spelled: bool) {
        p.fill(Rect(0., 0., 320., 200.), [255, 253, 247, 255]);
        for (run, color) in self.text.placed(Point(16., 12.)) {
            match spelled {
                true => p.glyph_run(&run, color),
                false => p.glyphs(run.font, run.size, &run.glyphs, color),
            }
        }
        p.line(Point(10., 110.5), Point(300., 113.), 0.75, INK);
        let zigzag: Vec<Point> = (0..20)
            .map(|i| Point(20. + 7. * f64::from(i), 120. + f64::from(i % 2) * 9.))
            .collect();
        p.polyline(&zigzag, 1.5, BLUE);
        let stops = |c: Rgba| {
            [(0., [255, 220, 90, 255]), (1., c)]
                .map(|(offset, color)| GradientStop { offset, color })
        };
        let round = Path::circle(Point(60., 160.), 22.);
        p.fill_path(
            &round,
            &Paint::Linear {
                start: Point(40., 140.),
                end: Point(80., 180.),
                stops: stops(BLUE).to_vec(),
            },
        );
        let dashes = Stroke::new(3.)
            .join(Join::Round)
            .cap(Cap::Round)
            .dash(&[6., 5.], 2.);
        p.stroke_path(&round, &dashes, &INK.into());
        // Rotated, in a clip, in a layer with a shadow and a mask.
        p.save_layer(&Layer::opacity(0.8).shadow(Shadow {
            offset: Point(2., 3.),
            blur: 2.,
            color: [0, 0, 0, 140],
        }));
        p.concat(Affine::rotate(0.2));
        p.clip_path(&Path::circle(Point(180., 120.), 26.));
        p.draw_image(
            &self.picture,
            self.picture.bounds(),
            Rect(150., 90., 60., 60.),
            0.9,
        );
        p.restore();
        p.save_layer(&Layer::default().mask(Mask::Paint(Paint::Radial {
            center: Point(250., 160.),
            radius: 30.,
            stops: stops([0, 0, 0, 0]).to_vec(),
        })));
        p.fill(Rect(220., 130., 60., 60.), BLUE);
        p.restore();
        p.save();
        p.clip(Rect(285., 120., 25.5, 60.));
        p.transform(Transform {
            offset: Point(280., 120.),
            scale: 1.5,
        });
        let mesh = Mesh::grid(self.picture.bounds(), Rect(0., 0., 24., 40.), 3, 3);
        p.draw_mesh(&self.picture, &mesh, 1.);
        p.restore();
    }
}

/// Show `draw` in one whole frame, moved, zoomed and cut.
fn screen<S: Stage>(mut stage: S, draw: impl Fn(&mut dyn Painter)) -> Vec<u8> {
    stage.frame(Damage::All, &mut |p| {
        p.clip(FRACTIONAL.window);
        p.transform(FRACTIONAL.at);
        p.clip(FRACTIONAL.pane);
        draw(p);
        // A replay leaves the painter as it was, or this lands elsewhere.
        p.fill(Rect(100., 100., 30., 3.), INK);
    });
    stage.screen().to_vec()
}

/// Direct drawing, a replay, a second one and one within another recording
/// give the same pixels; another drawing does not.
pub fn replays<S: Stage>(stage: impl Fn() -> S) {
    let sample = Sample::new("Office files flow: AV To.");
    let direct = screen(stage(), |p| {
        p.save();
        sample.draw(p, false);
        p.restore();
    });
    let recording = Recording::new(|p| sample.draw(p, false));
    assert!(recording.is_balanced());
    assert_eq!(recording.images().len(), 1);
    let nested = Recording::new(|p| recording.replay(p));
    for (r, what) in [
        (&recording, "replayed"),
        (&recording, "again"),
        (&nested, "nested"),
    ] {
        assert!(screen(stage(), |p| r.replay(p)) == direct, "{what}");
    }
    assert_eq!(recording.replays(), 3);
    let other = Sample::new("Office files flow: AV To!");
    let other = Recording::new(|p| other.draw(p, false));
    assert!(
        screen(stage(), |p| other.replay(p)) != direct,
        "the control"
    );
}

/// An image drawn from the recording is lost and made again: the drawing code
/// does not run for it, and the pixels are the same. Then a caret moves over
/// the image, and the recording is left alone.
pub fn rebuilds<S: Stage>(mut stage: S) {
    let sample = Sample::new("Rebuilt from its commands.");
    let recording = Recording::new(|p| sample.draw(p, false));
    drop(sample);
    let scale = stage.scale();
    let mut show = |image: &mut Option<Image>, caret: Option<f64>, damage: Damage| {
        if image.is_none() {
            stage.offscreen(&mut |o| {
                let made = o.paint(320., 200., scale, None, &mut |p| recording.replay(p));
                *image = Some(made.expect("the recording draws"));
            });
        }
        let image = image.clone().expect("an image");
        stage.frame(damage, &mut |p| {
            p.draw_image(&image, image.bounds(), image.bounds(), 1.);
            if let Some(x) = caret {
                p.fill(Rect(x, 12., 1., 18.), INK);
            }
        });
        stage.screen().to_vec()
    };
    let mut image = None;
    let first = show(&mut image, None, Damage::All);
    assert_eq!(recording.replays(), 1);
    image = None; // evicted
    assert!(show(&mut image, None, Damage::All) == first, "rebuilt");
    assert_eq!(recording.replays(), 2);
    for i in 0..20 {
        let caret = (i % 2 == 0).then_some(40.);
        let caret_only = Damage::rect(Rect(40., 12., 1., 18.), 0.);
        let same = show(&mut image, caret, caret_only) == first;
        assert_eq!(same, caret.is_none(), "toggle {i}");
    }
    assert_eq!(recording.replays(), 2, "a caret replayed the page");
    let whole = PixelRect {
        x: 0,
        y: 0,
        w: (VIEW.0 * scale) as u32,
        h: (VIEW.1 * scale) as u32,
    };
    assert_eq!(first.len() as u64, whole.area() * 4);
}
