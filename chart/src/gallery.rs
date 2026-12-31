//! The M4 gallery: vector paths drawn through the portable [Painter] path
//! API. It shows circles, ellipses, rounded rectangles, polygons, arcs,
//! Bézier curves, compound paths with both fill rules, rotation, gradients,
//! stroke joins, caps and dashes, nested transforms and clips, the M0 music
//! glyphs beside a slur and a crescendo drawn as paths, and a small
//! architectural plan.
//!
//! Everything is in gallery units: a card [GALLERY] wide and tall whose
//! top-left is the origin. The chart draws it below its page, scaled to the
//! page width; the print sheet draws it on its own page. Music and
//! architecture decisions live here, not in the library.

use crate::chart::Staff;
use stavro_graphics::{
    Affine, Cap, FontId, GradientStop, Join, Paint, Painter, Path, PlacedRun, Point, Rect, Rgba,
    Stroke, TextError, TextMeasure, TextStyle,
};
use std::f64::consts::{FRAC_PI_2, PI};

/// Card size in gallery units.
pub const GALLERY: (f64, f64) = (576., 820.);
const PAD: f64 = 12.;
const HEADING: f64 = 30.;
const COLUMN: f64 = (GALLERY.0 - 4. * PAD) / 3.;
const ROW: f64 = 168.;
const PLAN_ROW: f64 = 220.;
/// Staff space of the music panel in gallery units.
pub const MUSIC_SPACE: f64 = 9.;

const PAPER: Rgba = [255, 253, 248, 255];
const CARD: Rgba = [255, 255, 255, 255];
const INK: Rgba = [32, 39, 47, 255];
const MUTED: Rgba = [120, 104, 80, 255];
const BLUE: Rgba = [24, 84, 160, 255];
const RULE: Rgba = [147, 124, 92, 255];
const ORANGE: Rgba = [214, 112, 40, 255];
const GREEN: Rgba = [46, 130, 92, 255];
const SKY: Rgba = [150, 196, 236, 255];
const PALE: Rgba = [232, 224, 210, 255];

/// The panels in drawing order, as `(name, rect)` in gallery units.
pub fn panels() -> [(&'static str, Rect); 9] {
    let cell = |col: f64, row: f64, cols: f64| {
        Rect(
            PAD + col * (COLUMN + PAD),
            HEADING + PAD + row * (ROW + PAD),
            cols * COLUMN + (cols - 1.) * PAD,
            ROW,
        )
    };
    let plan_y = HEADING + PAD + 3. * (ROW + PAD);
    [
        ("Shapes and arcs", cell(0., 0., 1.)),
        ("Bézier curves", cell(1., 0., 1.)),
        ("Fill rules", cell(2., 0., 1.)),
        ("Joins, caps, dashes", cell(0., 1., 1.)),
        ("Gradients", cell(1., 1., 1.)),
        ("Rotation", cell(2., 1., 1.)),
        ("Nested transforms and clips", cell(0., 2., 1.)),
        ("M0 glyphs, slur and crescendo", cell(1., 2., 2.)),
        ("Plan", Rect(PAD, plan_y, GALLERY.0 - 2. * PAD, PLAN_ROW)),
    ]
}

/// Panel `i`'s top-left.
fn origin(i: usize) -> Point {
    let r = panels()[i].1;
    Point(r.0, r.1)
}

/// One M0 note: its glyph and stem relative to the note's origin, in chart
/// units (the M0 page's), so the gallery draws the very glyphs the chart does.
#[derive(Debug, Clone)]
struct NoteGlyph {
    run: PlacedRun,
    stem: Rect,
}

#[derive(Debug, Clone)]
pub struct Gallery {
    /// Panel titles and small labels, placed in gallery units.
    labels: Vec<PlacedRun>,
    small: Vec<PlacedRun>,
    notes: Vec<NoteGlyph>,
    /// Chart units to gallery units for the notes.
    note_scale: f64,
}

/// Small labels: text and baseline-left position in gallery units.
fn small_labels() -> Vec<(&'static str, Point)> {
    let o = |i: usize, x: f64, y: f64| {
        let p = origin(i);
        Point(p.0 + x, p.1 + y)
    };
    vec![
        ("nonzero", o(2, 22., 112.)),
        ("even-odd", o(2, 108., 112.)),
        ("miter", o(3, 14., 82.)),
        ("round", o(3, 72., 82.)),
        ("bevel", o(3, 128., 82.)),
        ("glyph", o(7, 56., 132.)),
        ("glyph", o(7, 156., 132.)),
        ("path", o(7, 250., 132.)),
        ("cresc.", o(7, 288., 112.)),
        ("Living", o(8, 80., 130.)),
        ("Dining", o(8, 270., 150.)),
        ("N", o(8, 476., 42.)),
        ("0", o(8, 438., 196.)),
        ("5 m", o(8, 518., 196.)),
        ("12.0 m", o(8, 186., 16.)),
    ]
}

impl Gallery {
    /// Lay out the labels and take the chart's two notes (glyph run and
    /// stem) so the music panel draws the M0 glyphs unchanged.
    pub fn new(
        fonts: &[FontId],
        measure: &dyn TextMeasure,
        staff: &Staff,
        music: &[PlacedRun],
    ) -> Result<Self, TextError> {
        let mut labels = Vec::new();
        let place = |text: &str, size: f64, at: Point, out: &mut Vec<PlacedRun>| {
            let l = measure.layout(text, TextStyle { fonts, size }, f64::INFINITY)?;
            for line in &l.lines {
                line.place_into(at, out);
            }
            Ok::<(), TextError>(())
        };
        place(
            "M4 · Vector paths",
            15.,
            Point(PAD + 2., HEADING - 4.),
            &mut labels,
        )?;
        for (name, r) in panels() {
            place(name, 9., Point(r.0 + 8., r.1 + 14.), &mut labels)?;
        }
        let mut small = Vec::new();
        for (text, at) in small_labels() {
            place(text, 7., at, &mut small)?;
        }
        // Split the music runs into one glyph per note, relative to its origin.
        let glyphs = music
            .iter()
            .flat_map(|r| r.glyphs.iter().map(move |g| (r, g)));
        let notes = [&staff.quarter, &staff.half]
            .into_iter()
            .zip(glyphs)
            .map(|(note, (run, g))| {
                let o = note.origin;
                NoteGlyph {
                    run: PlacedRun {
                        font: run.font,
                        size: run.size,
                        glyphs: vec![stavro_graphics::Glyph {
                            id: g.id,
                            baseline: Point(g.baseline.0 - o.0, g.baseline.1 - o.1),
                        }],
                        source: Default::default(),
                        fonts: run.fonts,
                    },
                    stem: Rect(
                        note.stem.0 - o.0,
                        note.stem.1 - o.1,
                        note.stem.2,
                        note.stem.3,
                    ),
                }
            })
            .collect();
        Ok(Self {
            labels,
            small,
            notes,
            note_scale: MUSIC_SPACE / staff.space,
        })
    }

    pub fn size(&self) -> (f64, f64) {
        GALLERY
    }

    /// Draw the card in gallery units.
    pub fn render(&self, p: &mut dyn Painter) {
        let card = Path::rounded_rect(Rect(0., 0., GALLERY.0, GALLERY.1), 10.);
        p.fill_path(&card, &PAPER.into());
        for (_, r) in panels() {
            let panel = Path::rounded_rect(r, 6.);
            p.fill_path(&panel, &CARD.into());
            p.stroke_path(&panel, &Stroke::new(0.75), &PALE.into());
        }
        for run in &self.labels {
            run.draw(p, MUTED);
        }
        for run in &self.small {
            run.draw(p, MUTED);
        }
        let panel = |p: &mut dyn Painter, i: usize, f: &dyn Fn(&mut dyn Painter)| {
            let o = origin(i);
            p.save();
            p.concat(Affine::translate(o.0, o.1));
            f(p);
            p.restore();
        };
        panel(p, 0, &shapes);
        panel(p, 1, &curves);
        panel(p, 2, &fill_rules);
        panel(p, 3, &strokes);
        panel(p, 4, &gradients);
        panel(p, 5, &rotation);
        panel(p, 6, &nested);
        panel(p, 7, &|p| self.music(p));
        panel(p, 8, &plan);
    }

    fn music(&self, p: &mut dyn Painter) {
        let s = MUSIC_SPACE;
        let top = 40.;
        let staff_line = 0.13 * s;
        for i in 0..5 {
            let y = top + s * f64::from(i);
            p.line(Point(16., y), Point(348., y), staff_line, INK);
        }
        // The M0 glyphs and stems, each note through its own transform.
        let q = Point(60., top + 3.5 * s);
        let h = Point(160., top + 0.5 * s);
        for (note, at) in self.notes.iter().zip([q, h]) {
            p.save();
            p.concat(
                Affine::scale(self.note_scale, self.note_scale).then(Affine::translate(at.0, at.1)),
            );
            note.run.draw(p, INK);
            p.fill(note.stem, INK);
            p.restore();
        }
        // A notehead drawn as a path: a tilted ellipse on the bottom space.
        let head = Point(254., top + 3.5 * s);
        p.save();
        p.concat(Affine::rotate_about(-20f64.to_radians(), head));
        p.fill_path(&Path::ellipse(head, 0.62 * s, 0.42 * s), &INK.into());
        p.restore();
        p.fill(
            Rect(
                head.0 + 0.62 * s - 0.12 * s,
                head.1 - 3.6 * s,
                0.12 * s,
                3.5 * s,
            ),
            INK,
        );
        // Slur under the two glyph notes: a crescent of two cubics, thin at
        // the ends and thicker in the middle.
        let a = Point(q.0 + 4., top + 4.9 * s);
        let b = Point(h.0 + 5., top + 4.9 * s);
        let dx = b.0 - a.0;
        let (bow, thick) = (2.6 * s, 0.32 * s / 0.75);
        let mut slur = Path::new();
        slur.move_to(a)
            .cubic_to(
                Point(a.0 + 0.25 * dx, a.1 + bow),
                Point(a.0 + 0.75 * dx, b.1 + bow),
                b,
            )
            .cubic_to(
                Point(a.0 + 0.75 * dx, b.1 + bow + thick),
                Point(a.0 + 0.25 * dx, a.1 + bow + thick),
                a,
            )
            .close();
        p.fill_path(&slur, &INK.into());
        // Crescendo hairpin: two strokes opening to the right, joined at the
        // point (the acute miter falls back to a bevel under the limit).
        let y = top + 4. * s + 16.;
        let hairpin = Path::polyline(&[
            Point(340., y - 0.9 * s),
            Point(276., y),
            Point(340., y + 0.9 * s),
        ]);
        p.stroke_path(
            &hairpin,
            &Stroke::new(0.16 * s).join(Join::Miter).miter_limit(10.),
            &INK.into(),
        );
    }
}

fn solid(c: Rgba) -> Paint {
    Paint::Solid(c)
}

fn shapes(p: &mut dyn Painter) {
    p.fill_path(&Path::circle(Point(34., 56.), 20.), &solid(BLUE));
    p.fill_path(&Path::ellipse(Point(96., 56.), 32., 16.), &solid(GREEN));
    let mut pie = Path::new();
    pie.move_to(Point(150., 58.))
        .arc(Point(150., 58.), 18., 18., -FRAC_PI_2, 1.5 * PI)
        .close();
    p.fill_path(&pie, &solid(ORANGE));
    p.fill_path(
        &Path::rounded_rect(Rect(12., 96., 56., 44.), 10.),
        &solid(SKY),
    );
    p.fill_path(
        &Path::regular_polygon(Point(100., 118.), 22., 6, -FRAC_PI_2),
        &solid(RULE),
    );
    let mut arc = Path::new();
    arc.arc(Point(150., 126.), 16., 16., PI, PI);
    p.stroke_path(&arc, &Stroke::new(4.).cap(Cap::Round), &solid(INK));
}

fn curves(p: &mut dyn Painter) {
    let control = Stroke::new(0.75).dash(&[3., 2.], 0.);
    let dot = |p: &mut dyn Painter, at: Point| {
        p.fill_path(&Path::circle(at, 2.5), &solid(ORANGE));
    };
    let (a, c, b) = (Point(16., 70.), Point(88., 22.), Point(160., 70.));
    let mut quad = Path::new();
    quad.move_to(a).quad_to(c, b);
    p.stroke_path(&Path::polyline(&[a, c, b]), &control, &solid(MUTED));
    p.stroke_path(&quad, &Stroke::new(2.5).cap(Cap::Round), &solid(GREEN));
    for at in [a, c, b] {
        dot(p, at);
    }
    let pts = [
        Point(16., 150.),
        Point(52., 78.),
        Point(124., 166.),
        Point(160., 92.),
    ];
    let mut cubic = Path::new();
    cubic.move_to(pts[0]).cubic_to(pts[1], pts[2], pts[3]);
    p.stroke_path(&Path::polyline(&pts), &control, &solid(MUTED));
    p.stroke_path(&cubic, &Stroke::new(3.).cap(Cap::Round), &solid(BLUE));
    for at in pts {
        dot(p, at);
    }
}

/// A five-pointed star drawn as one self-intersecting contour, whose centre
/// pentagon winds twice: filled under nonzero, a hole under even-odd.
pub fn star(c: Point, r: f64) -> Path {
    let pts: Vec<Point> = (0..5)
        .map(|i| {
            let a = -FRAC_PI_2 + f64::from(i * 2 % 5) * 2. * PI / 5.;
            Point(c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect();
    Path::polygon(&pts)
}

fn fill_rules(p: &mut dyn Painter) {
    p.fill_path(&star(Point(44., 64.), 34.), &solid(BLUE));
    p.fill_path(
        &star(Point(132., 64.), 34.).with_fill_rule(stavro_graphics::FillRule::EvenOdd),
        &solid(BLUE),
    );
    // A ring: two circles wound the same way, even-odd leaves the hole.
    let mut ring = Path::new().with_fill_rule(stavro_graphics::FillRule::EvenOdd);
    ring.add_circle(Point(44., 140.), 22.)
        .add_circle(Point(44., 140.), 11.);
    p.fill_path(&ring, &solid(GREEN));
    // A frame: the inner square wound the other way, nonzero leaves the hole.
    let mut frame = Path::rect(Rect(110., 118., 44., 44.));
    frame.add_path(&Path::rect(Rect(122., 130., 20., 20.)).reversed());
    p.fill_path(&frame, &solid(ORANGE));
}

/// The three join styles on one zigzag each, with the centre line on top.
fn strokes(p: &mut dyn Painter) {
    for (i, join) in [Join::Miter, Join::Round, Join::Bevel]
        .into_iter()
        .enumerate()
    {
        let x = 14. + 56. * i as f64;
        let zig = Path::polyline(&[Point(x, 68.), Point(x + 20., 30.), Point(x + 40., 68.)]);
        p.stroke_path(&zig, &Stroke::new(9.).join(join), &solid(BLUE));
        p.stroke_path(&zig, &Stroke::new(0.75), &solid(PAPER));
    }
    for x in [36., 140.] {
        p.line(Point(x, 88.), Point(x, 132.), 0.5, ORANGE);
    }
    for (i, cap) in [Cap::Butt, Cap::Round, Cap::Square].into_iter().enumerate() {
        let y = 96. + 14. * i as f64;
        let line = Path::polyline(&[Point(36., y), Point(140., y)]);
        p.stroke_path(&line, &Stroke::new(9.).cap(cap), &solid(INK));
    }
    let dashed = Path::polyline(&[Point(14., 146.), Point(162., 146.)]);
    p.stroke_path(
        &dashed,
        &Stroke::new(3.).dash(&[12., 5.], 0.),
        &solid(GREEN),
    );
    let dotted = Path::polyline(&[Point(14., 158.), Point(162., 158.)]);
    p.stroke_path(
        &dotted,
        &Stroke::new(3.).cap(Cap::Round).dash(&[10., 6., 0., 6.], 5.),
        &solid(ORANGE),
    );
}

fn gradients(p: &mut dyn Painter) {
    let bar = Rect(12., 26., 152., 36.);
    p.fill_path(
        &Path::rounded_rect(bar, 6.),
        &Paint::Linear {
            start: Point(bar.0, 0.),
            end: Point(bar.0 + bar.2, 0.),
            stops: vec![
                GradientStop::new(0., BLUE),
                GradientStop::new(0.5, SKY),
                GradientStop::new(1., ORANGE),
            ],
        },
    );
    let c = Point(50., 118.);
    p.fill_path(
        &Path::circle(c, 34.),
        &Paint::Radial {
            center: Point(c.0 - 10., c.1 - 10.),
            radius: 44.,
            stops: vec![
                GradientStop::new(0., [255, 255, 255, 255]),
                GradientStop::new(1., GREEN),
            ],
        },
    );
    p.stroke_path(
        &Path::rounded_rect(Rect(104., 86., 56., 64.), 10.),
        &Stroke::new(6.),
        &Paint::Linear {
            start: Point(104., 86.),
            end: Point(160., 150.),
            stops: vec![GradientStop::new(0., ORANGE), GradientStop::new(1., BLUE)],
        },
    );
}

/// Centre and tilt of the gallery's tilted ellipse.
pub const TILT_CENTER: Point = Point(88., 84.);
pub const TILT: f64 = -25. * PI / 180.;

fn rotation(p: &mut dyn Painter) {
    let c = TILT_CENTER;
    p.save();
    p.concat(Affine::rotate_about(TILT, c));
    p.fill_path(&Path::ellipse(c, 56., 24.), &solid(SKY));
    let axis = Stroke::new(0.75).dash(&[4., 3.], 0.);
    p.stroke_path(
        &Path::polyline(&[Point(c.0 - 64., c.1), Point(c.0 + 64., c.1)]),
        &axis,
        &solid(INK),
    );
    p.stroke_path(
        &Path::polyline(&[Point(c.0, c.1 - 30.), Point(c.0, c.1 + 30.)]),
        &axis,
        &solid(INK),
    );
    p.restore();
    // The same ellipse transformed as data: identical outline on top.
    let outline = Path::ellipse(c, 56., 24.).transformed(Affine::rotate_about(TILT, c));
    p.stroke_path(&outline, &Stroke::new(1.25), &solid(BLUE));
    // Six squares turned by 15° steps about one point.
    let pivot = Point(36., 152.);
    for i in 0..6 {
        p.save();
        p.concat(Affine::rotate_about(-f64::from(i) * PI / 12., pivot));
        p.stroke_path(
            &Path::rect(Rect(pivot.0, pivot.1 - 18., 18., 18.)),
            &Stroke::new(1.),
            &solid(ORANGE),
        );
        p.restore();
    }
}

/// Corner markers drawn after the nested blocks restore: they must show.
pub const NESTED_MARKERS: [Point; 4] = [
    Point(10., 22.),
    Point(158., 22.),
    Point(10., 152.),
    Point(158., 152.),
];

fn nested(p: &mut dyn Painter) {
    p.save();
    p.concat(Affine::rotate(15f64.to_radians()).then(Affine::translate(88., 92.)));
    p.clip_path(&Path::rounded_rect(Rect(-58., -48., 116., 96.), 16.));
    for i in -8..8 {
        let color = if i % 2 == 0 { SKY } else { CARD };
        p.fill(Rect(f64::from(i) * 10., -80., 10., 160.), color);
    }
    p.save();
    p.concat(Affine::rotate(30f64.to_radians()).then(Affine::scale(0.6, 0.6)));
    p.clip_path(&Path::circle(Point(0., 0.), 60.));
    p.fill_path(
        &Path::rect(Rect(-90., -90., 180., 180.)),
        &Paint::Radial {
            center: Point(0., 0.),
            radius: 60.,
            stops: vec![GradientStop::new(0., ORANGE), GradientStop::new(1., BLUE)],
        },
    );
    p.save();
    p.clip(Rect(-60., -6., 120., 12.));
    p.fill(Rect(-90., -90., 180., 180.), PAPER);
    p.restore();
    p.restore();
    p.stroke_path(
        &Path::rounded_rect(Rect(-58., -48., 116., 96.), 16.),
        &Stroke::new(3.),
        &solid(INK),
    );
    p.restore();
    for m in NESTED_MARKERS {
        p.fill(Rect(m.0 - 4., m.1 - 4., 8., 8.), GREEN);
    }
}

/// A small floor plan: compound walls, door swings, windows, a column,
/// a table with chairs, a bay, a beam, dimensions, a north arrow and a scale.
fn plan(p: &mut dyn Painter) {
    let (x0, y0, w, h, t) = (20., 30., 380., 176., 6.);
    // Outer walls as one even-odd compound path: the inner contour is a hole.
    let mut walls = Path::new().with_fill_rule(stavro_graphics::FillRule::EvenOdd);
    walls
        .add_rect(Rect(x0, y0, w, h))
        .add_rect(Rect(x0 + t, y0 + t, w - 2. * t, h - 2. * t));
    p.fill_path(&walls, &solid(INK));
    // An interior wall with a door gap, as two rectangles in one path.
    let wx = 216.;
    let mut inner = Path::new();
    inner
        .add_rect(Rect(wx, y0 + t, t, 84.))
        .add_rect(Rect(wx, y0 + 126., t, h - 126. - t));
    p.fill_path(&inner, &solid(INK));
    let thin = Stroke::new(0.75);
    // Interior door: hinge at the gap's top, a quarter swing.
    let hinge = Point(wx + t, y0 + t + 84.);
    let r = 126. - 84. - t;
    let mut swing = Path::new();
    swing
        .move_to(Point(hinge.0 + r, hinge.1))
        .arc(hinge, r, r, 0., FRAC_PI_2);
    p.stroke_path(&swing, &thin, &solid(MUTED));
    p.stroke_path(
        &Path::polyline(&[hinge, Point(hinge.0 + r, hinge.1)]),
        &Stroke::new(2.),
        &solid(INK),
    );
    // Entrance in the bottom wall: open the wall, then the swing inside.
    let (dx, dw) = (70., 36.);
    p.fill(Rect(dx, y0 + h - t, dw, t), CARD);
    let hinge = Point(dx, y0 + h - t);
    let mut swing = Path::new();
    swing
        .move_to(Point(dx + dw, hinge.1))
        .arc(hinge, dw, dw, 0., -FRAC_PI_2);
    p.stroke_path(&swing, &thin, &solid(MUTED));
    p.stroke_path(
        &Path::polyline(&[hinge, Point(dx, hinge.1 - dw)]),
        &Stroke::new(2.),
        &solid(INK),
    );
    // Windows: open the wall, then three thin lines.
    for (x, y, len, horizontal) in [(110., y0, 70., true), (x0 + w - t, 70., 0., false)] {
        if horizontal {
            p.fill(Rect(x, y, len, t), CARD);
            for k in 0..3 {
                let yy = y + 0.5 + f64::from(k) * (t - 1.) / 2.;
                p.line(Point(x, yy), Point(x + len, yy), 0.75, INK);
            }
        } else {
            // The bay: a polygon bulging out of the right wall.
            p.fill(Rect(x, y, t, 80.), CARD);
            let bay = Path::polyline(&[
                Point(x + t, y),
                Point(x + t + 18., y + 14.),
                Point(x + t + 18., y + 66.),
                Point(x + t, y + 80.),
            ]);
            p.stroke_path(&bay, &Stroke::new(t).join(Join::Miter), &solid(INK));
            p.stroke_path(
                &Path::polyline(&[Point(x + t / 2., y), Point(x + t / 2., y + 80.)]),
                &thin,
                &solid(INK),
            );
        }
    }
    // Column and a dashed beam over the living room.
    p.fill_path(&Path::circle(Point(150., 120.), 6.), &solid(INK));
    p.stroke_path(
        &Path::polyline(&[Point(x0 + t, 120.), Point(wx, 120.)]),
        &Stroke::new(1.).dash(&[8., 4.], 0.),
        &solid(MUTED),
    );
    // Table and six chairs in the dining room.
    let table = Rect(268., 70., 80., 40.);
    p.stroke_path(
        &Path::rounded_rect(table, 10.),
        &Stroke::new(1.5),
        &solid(INK),
    );
    for (cx, cy) in [
        (288., 62.),
        (308., 62.),
        (328., 62.),
        (288., 118.),
        (308., 118.),
        (328., 118.),
    ] {
        p.stroke_path(
            &Path::circle(Point(cx, cy), 5.),
            &Stroke::new(1.),
            &solid(INK),
        );
    }
    // Dimension line with oblique ticks across the top.
    let dim = Stroke::new(0.75);
    p.stroke_path(
        &Path::polyline(&[Point(x0, 20.), Point(x0 + w, 20.)]),
        &dim,
        &solid(MUTED),
    );
    for x in [x0, x0 + w] {
        p.stroke_path(
            &Path::polyline(&[Point(x - 4., 24.), Point(x + 4., 16.)]),
            &Stroke::new(1.5).cap(Cap::Square),
            &solid(MUTED),
        );
    }
    // North arrow: a circle and a two-tone point.
    let n = Point(480., 80.);
    p.stroke_path(&Path::circle(n, 24.), &Stroke::new(1.), &solid(MUTED));
    p.fill_path(
        &Path::polygon(&[Point(n.0, n.1 - 22.), Point(n.0 + 8., n.1 + 12.), n]),
        &solid(INK),
    );
    p.fill_path(
        &Path::polygon(&[Point(n.0, n.1 - 22.), n, Point(n.0 - 8., n.1 + 12.)]),
        &solid(PALE),
    );
    // Scale bar: alternate filled and open blocks.
    for i in 0..5 {
        let r = Rect(440. + f64::from(i) * 18., 176., 18., 6.);
        if i % 2 == 0 {
            p.fill(r, INK);
        } else {
            p.stroke_path(&Path::rect(r), &Stroke::new(0.75), &solid(INK));
        }
    }
}
