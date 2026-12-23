//! A painter written outside the crate against the first published trait: it
//! implements the seven required methods and nothing else. If this file stops
//! compiling, a new `Painter` method is missing its default.
#![forbid(unsafe_code)]
use stavro_graphics::{
    Affine, Blend, Capability, CountingPainter, FontId, Glyph, GlyphText, Image, Layer, Mesh,
    PaintCounts, Painter, Path, Point, Rect, Rgba, Stroke, Transform, View,
};

const INK: Rgba = [0, 0, 0, 255];
const R: Rect = Rect(1., 2., 30., 40.);

/// Only the required methods.
#[derive(Default)]
struct M0(Vec<String>);

impl Painter for M0 {
    fn save(&mut self) {
        self.0.push("save".into());
    }
    fn restore(&mut self) {
        self.0.push("restore".into());
    }
    fn transform(&mut self, t: Transform) {
        self.0.push(format!(
            "transform {} {} {}",
            t.offset.0, t.offset.1, t.scale
        ));
    }
    fn clip(&mut self, r: Rect) {
        self.0.push(format!("clip {} {} {} {}", r.0, r.1, r.2, r.3));
    }
    fn fill(&mut self, _: Rect, _: Rgba) {
        self.0.push("fill".into());
    }
    fn line(&mut self, _: Point, _: Point, _: f64, _: Rgba) {
        self.0.push("line".into());
    }
    fn glyphs(&mut self, _: FontId, _: f64, g: &[Glyph], _: Rgba) {
        self.0.push(format!("glyphs {}", g.len()));
    }
}

/// The same painter with somewhere to put what it cannot draw.
#[derive(Default)]
struct Reporting(M0, Vec<Capability>);

impl Painter for Reporting {
    fn save(&mut self) {
        self.0.save()
    }
    fn restore(&mut self) {
        self.0.restore()
    }
    fn transform(&mut self, t: Transform) {
        self.0.transform(t)
    }
    fn clip(&mut self, r: Rect) {
        self.0.clip(r)
    }
    fn fill(&mut self, r: Rect, c: Rgba) {
        self.0.fill(r, c)
    }
    fn line(&mut self, a: Point, b: Point, w: f64, c: Rgba) {
        self.0.line(a, b, w, c)
    }
    fn glyphs(&mut self, f: FontId, s: f64, g: &[Glyph], c: Rgba) {
        self.0.glyphs(f, s, g, c)
    }
    fn unsupported(&mut self, c: Capability) {
        self.1.push(c)
    }
}

/// Uses every operation of the trait once, in [Capability::ALL] order.
struct Everything;

impl View for Everything {
    fn render(&self, p: &mut dyn Painter) {
        let image = Image::new(8, 8, 1., ());
        p.save();
        p.fill(R, INK);
        let g = Glyph {
            id: 7,
            baseline: Point(0., 0.),
        };
        p.glyphs_with_text(FontId(1), 12., &[g], &GlyphText::default(), INK);
        p.polyline(&[Point(0., 0.), Point(5., 5.)], 2., INK);
        p.concat(Affine::rotate(0.5));
        p.clip_path(&Path::circle(Point(10., 10.), 5.));
        p.fill_path(&Path::rect(R), &INK.into());
        p.stroke_path(&Path::rect(R), &Stroke::new(1.), &INK.into());
        p.draw_image(&image, image.bounds(), R, 1.);
        p.save_layer(&Layer::opacity(0.5).blend(Blend::Multiply));
        p.draw_mesh(&image, &Mesh::grid(image.bounds(), R, 1, 1), 1.);
        p.restore();
        p.restore();
    }
}

const DRAWN: [&str; 7] = [
    "save",
    "fill",
    "glyphs 1",
    "clip 5 5 10 10",
    "save",
    "restore",
    "restore",
];

#[test]
fn a_painter_with_only_the_required_methods_draws_a_newer_view() {
    let mut p = M0::default();
    Everything.render(&mut p);
    assert_eq!(p.0, DRAWN);
    assert!(Capability::ALL.iter().all(|&c| !p.supports(c)));
}

#[test]
fn every_default_reports_what_it_did_not_draw() {
    let mut p = Reporting::default();
    Everything.render(&mut p);
    assert_eq!(p.0 .0, DRAWN);
    assert_eq!(p.1, Capability::ALL);

    // Through a forwarding painter the inner one still answers.
    let mut inner = Reporting::default();
    let counts = std::cell::Cell::new(PaintCounts::default());
    let mut counting = CountingPainter::new(&mut inner, &counts);
    assert!(!counting.supports(Capability::DrawMesh));
    counting.unsupported(Capability::DrawMesh);
    assert_eq!(inner.1, [Capability::DrawMesh]);
}

#[test]
fn defaults_stay_silent_when_they_are_exact() {
    let mut p = Reporting::default();
    p.concat(Affine::scale(2., 2.).then(Affine::translate(3., 4.)));
    p.save_layer(&Layer::default().bounds(R));
    p.restore();
    p.polyline(&[], 1., INK);
    p.fill_path(&Path::new(), &INK.into());
    p.stroke_path(&Path::new(), &Stroke::new(1.), &INK.into());
    let image = Image::new(8, 8, 1., ());
    p.draw_mesh(&image, &Mesh::default(), 1.);
    assert_eq!(p.0 .0, ["transform 3 4 2", "save", "restore"]);
    assert_eq!(p.1, []);
    // An empty clip path has no interior.
    p.clip_path(&Path::new());
    assert_eq!(p.0 .0.last().unwrap(), "clip 0 0 0 0");
}

#[test]
fn the_recorder_supports_everything() {
    let mut s = stavro_graphics::recording::Surface::default();
    let mut p = s.painter();
    assert!(Capability::ALL.iter().all(|&c| p.supports(c)));
    // It panics on an operation it would lose.
    Everything.render(&mut p);
}
