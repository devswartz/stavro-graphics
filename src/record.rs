//! A drawing kept as its commands: record once, replay into any painter.
//!
//! [Recording::new] runs drawing code against a recorder and keeps every
//! call. [Recording::replay] makes the same calls on another painter, so the
//! result is that of the drawing code itself: the same pixels, and on a PDF
//! page the same text, for a run is kept with the text it spells and the
//! fonts it was measured with. The drawing code, and the shaping and layout
//! behind it, do not run again. That is what makes an evicted or lost image
//! cheap to rebuild (see [tiles](crate::tiles)).
//!
//! ```
//! use stavro_graphics::record::Recording;
//! use stavro_graphics::{recording::Surface, Painter, Rect};
//!
//! let page = Recording::new(|p| p.fill(Rect(0., 0., 40., 30.), [90, 160, 40, 255]));
//! let mut surface = Surface::default();
//! page.replay(&mut surface.painter());
//! page.replay(&mut surface.painter());
//! assert_eq!(page.replays(), 2);
//! ```
//!
//! Replaying is drawing: every glyph and shape is rasterized again. For
//! something that moves over a still page, such as a caret, draw the page
//! into an [Image] or tiles and leave the recording alone;
//! [Recording::replays] then stands still.
//!
//! # What a replay does
//!
//! - It starts from the painter's transform and clip, and what the recording
//!   does to them stays inside: afterwards they are what they were. A layer
//!   or clip around the replay applies to all of it.
//! - Every painter method is kept as it was called, with its numbers
//!   unrounded. A recording has no scale: replay it at any zoom.
//! - The recorder says yes to every [Painter::supports]. A painter that
//!   lacks an operation reports it when the recording is replayed, not when
//!   it is made.
//! - Errors, such as a number that is not finite, come up at replay too, on
//!   the surface that is drawn to.
//!
//! # Lifetime
//!
//! A recording never changes. When the content changes, make a new one and
//! invalidate what was drawn from the old. Two things it refers to can go
//! stale by themselves:
//!
//! - **Images.** A recording holds a handle to each image it draws
//!   ([Recording::images]), so it draws the same after a cache has evicted
//!   that image; but the pixels stay in memory for as long, beyond the
//!   cache's count. An image on the GPU ends with its context: drop the
//!   recording before the context and record again. Images from
//!   `load_image`, `image_from_rgba` or an offscreen on the CPU are not
//!   bound to a context.
//! - **Fonts.** Runs drawn with [Painter::glyph_run] keep their
//!   [FontSetId](crate::FontSetId). A surface with other fonts refuses them
//!   and reports it; lay the text out and record again.
//!
//! # Threads
//!
//! A recording stays on the thread that made it, because images do. A worker
//! can lay text out and send the layout; the drawing thread records it.
//!
//! ```compile_fail
//! fn send<T: Send>() {}
//! send::<stavro_graphics::record::Recording>();
//! ```

use crate::{
    Affine, Capability, FontId, Glyph, GlyphText, Image, Layer, Mask, Mesh, Paint, Painter, Path,
    PlacedRun, Point, Rect, Rgba, Stroke, Transform,
};
use std::cell::Cell;
use std::mem::{size_of, size_of_val};
use std::rc::Rc;

/// One call of a [Painter] method.
#[derive(Debug)]
enum Op {
    Save,
    Restore,
    Transform(Transform),
    Clip(Rect),
    Fill(Rect, Rgba),
    Line(Point, Point, f64, Rgba),
    Glyphs(FontId, f64, Box<[Glyph]>, Rgba),
    GlyphsWithText(FontId, f64, Box<[Glyph]>, GlyphText, Rgba),
    GlyphRun(PlacedRun, Rgba),
    Unsupported(Capability),
    Polyline(Box<[Point]>, f64, Rgba),
    Concat(Affine),
    ClipPath(Path),
    FillPath(Path, Paint),
    StrokePath(Path, Stroke, Paint),
    DrawImage(Image, Rect, Rect, f64),
    SaveLayer(Box<Layer>),
    DrawMesh(Image, Mesh, f64),
}

/// A finished drawing. Clones share it. See the [module](self).
#[derive(Debug, Clone)]
pub struct Recording(Rc<Inner>);

#[derive(Debug)]
struct Inner {
    ops: Vec<Op>,
    images: Vec<Image>,
    bytes: usize,
    balanced: bool,
    replays: Cell<u64>,
}

impl Recording {
    /// Run `draw` once and keep what it draws.
    ///
    /// Each save must have its restore. If one has not, the recording still
    /// leaves the painter as it found it: a missing restore is added at the
    /// end, one without a save is left out, and [Recording::is_balanced] is
    /// false.
    pub fn new(draw: impl FnOnce(&mut dyn Painter)) -> Recording {
        let mut r = Recorder::default();
        draw(&mut r);
        let balanced = r.depth == 0 && !r.unmatched;
        r.ops.extend((0..r.depth).map(|_| Op::Restore));
        r.ops.shrink_to_fit();
        Recording(Rc::new(Inner {
            bytes: r.bytes + size_of_val(&r.ops[..]),
            ops: r.ops,
            images: r.images,
            balanced,
            replays: Cell::new(0),
        }))
    }

    /// Draw it.
    pub fn replay(&self, painter: &mut dyn Painter) {
        self.0.replays.set(self.0.replays.get() + 1);
        painter.save();
        for op in &self.0.ops {
            op.replay(painter);
        }
        painter.restore();
    }

    /// How often it was replayed, by any clone.
    pub fn replays(&self) -> u64 {
        self.0.replays.get()
    }

    /// The images it draws or masks with, each once. It keeps them alive.
    pub fn images(&self) -> &[Image] {
        &self.0.images
    }

    /// About how much memory the commands take, for the budget of a
    /// [ByteCache](crate::cache::ByteCache). The images' pixels are not
    /// included.
    pub fn bytes(&self) -> usize {
        self.0.bytes
    }

    /// Whether every save had a restore and every restore a save.
    pub fn is_balanced(&self) -> bool {
        self.0.balanced
    }

    /// Whether nothing was recorded.
    pub fn is_empty(&self) -> bool {
        self.0.ops.is_empty()
    }
}

impl Op {
    fn replay(&self, p: &mut dyn Painter) {
        match self {
            Op::Save => p.save(),
            Op::Restore => p.restore(),
            Op::Transform(t) => p.transform(*t),
            Op::Clip(r) => p.clip(*r),
            Op::Fill(r, color) => p.fill(*r, *color),
            Op::Line(from, to, width, color) => p.line(*from, *to, *width, *color),
            Op::Glyphs(font, size, glyphs, color) => p.glyphs(*font, *size, glyphs, *color),
            Op::GlyphsWithText(font, size, glyphs, text, color) => {
                p.glyphs_with_text(*font, *size, glyphs, text, *color)
            }
            Op::GlyphRun(run, color) => p.glyph_run(run, *color),
            Op::Unsupported(capability) => p.unsupported(*capability),
            Op::Polyline(points, width, color) => p.polyline(points, *width, *color),
            Op::Concat(m) => p.concat(*m),
            Op::ClipPath(path) => p.clip_path(path),
            Op::FillPath(path, paint) => p.fill_path(path, paint),
            Op::StrokePath(path, stroke, paint) => p.stroke_path(path, stroke, paint),
            Op::DrawImage(image, src, dst, opacity) => p.draw_image(image, *src, *dst, *opacity),
            Op::SaveLayer(layer) => p.save_layer(layer),
            Op::DrawMesh(image, mesh, opacity) => p.draw_mesh(image, mesh, *opacity),
        }
    }
}

#[derive(Default)]
struct Recorder {
    ops: Vec<Op>,
    images: Vec<Image>,
    /// What the commands hold beside [Op] itself.
    bytes: usize,
    depth: usize,
    /// There was a restore without a save.
    unmatched: bool,
}

impl Recorder {
    fn hold(&mut self, image: &Image) {
        if !self.images.contains(image) {
            self.images.push(image.clone());
        }
    }
    fn text_bytes(&mut self, glyphs: &[Glyph], text: &GlyphText) {
        self.bytes += size_of_val(glyphs) + text.text().len() + size_of_val(text.starts());
    }
    fn paint_bytes(&mut self, path: &Path, paint: Option<&Paint>) {
        self.bytes += size_of_val(&path.verbs[..]);
        if let Some(Paint::Linear { stops, .. } | Paint::Radial { stops, .. }) = paint {
            self.bytes += size_of_val(&stops[..]);
        }
    }
}

impl Painter for Recorder {
    fn save(&mut self) {
        self.depth += 1;
        self.ops.push(Op::Save);
    }
    fn restore(&mut self) {
        if self.depth == 0 {
            self.unmatched = true;
            return;
        }
        self.depth -= 1;
        self.ops.push(Op::Restore);
    }
    fn transform(&mut self, transform: Transform) {
        self.ops.push(Op::Transform(transform));
    }
    fn clip(&mut self, rect: Rect) {
        self.ops.push(Op::Clip(rect));
    }
    fn fill(&mut self, rect: Rect, color: Rgba) {
        self.ops.push(Op::Fill(rect, color));
    }
    fn line(&mut self, from: Point, to: Point, width: f64, color: Rgba) {
        self.ops.push(Op::Line(from, to, width, color));
    }
    fn glyphs(&mut self, font: FontId, size: f64, glyphs: &[Glyph], color: Rgba) {
        self.bytes += size_of_val(glyphs);
        self.ops.push(Op::Glyphs(font, size, glyphs.into(), color));
    }
    fn glyphs_with_text(
        &mut self,
        font: FontId,
        size: f64,
        glyphs: &[Glyph],
        text: &GlyphText,
        color: Rgba,
    ) {
        self.text_bytes(glyphs, text);
        let op = Op::GlyphsWithText(font, size, glyphs.into(), text.clone(), color);
        self.ops.push(op);
    }
    fn glyph_run(&mut self, run: &PlacedRun, color: Rgba) {
        self.text_bytes(&run.glyphs, &run.source);
        self.ops.push(Op::GlyphRun(run.clone(), color));
    }
    fn supports(&self, _: Capability) -> bool {
        true
    }
    fn unsupported(&mut self, capability: Capability) {
        self.ops.push(Op::Unsupported(capability));
    }
    fn polyline(&mut self, points: &[Point], width: f64, color: Rgba) {
        self.bytes += size_of_val(points);
        self.ops.push(Op::Polyline(points.into(), width, color));
    }
    fn concat(&mut self, m: Affine) {
        self.ops.push(Op::Concat(m));
    }
    fn clip_path(&mut self, path: &Path) {
        self.paint_bytes(path, None);
        self.ops.push(Op::ClipPath(path.clone()));
    }
    fn fill_path(&mut self, path: &Path, paint: &Paint) {
        self.paint_bytes(path, Some(paint));
        self.ops.push(Op::FillPath(path.clone(), paint.clone()));
    }
    fn stroke_path(&mut self, path: &Path, stroke: &Stroke, paint: &Paint) {
        self.paint_bytes(path, Some(paint));
        if let Some(dash) = &stroke.dash {
            self.bytes += size_of_val(&dash.intervals[..]);
        }
        let op = Op::StrokePath(path.clone(), stroke.clone(), paint.clone());
        self.ops.push(op);
    }
    fn draw_image(&mut self, image: &Image, src: Rect, dst: Rect, opacity: f64) {
        self.hold(image);
        let op = Op::DrawImage(image.clone(), src, dst, opacity);
        self.ops.push(op);
    }
    fn save_layer(&mut self, layer: &Layer) {
        if let Some(Mask::Image { image, .. }) = &layer.mask {
            self.hold(image);
        }
        self.depth += 1;
        self.bytes += size_of::<Layer>();
        self.ops.push(Op::SaveLayer(Box::new(layer.clone())));
    }
    fn draw_mesh(&mut self, image: &Image, mesh: &Mesh, opacity: f64) {
        self.hold(image);
        self.bytes += size_of_val(&mesh.positions[..])
            + size_of_val(&mesh.texcoords[..])
            + mesh.colors.as_deref().map_or(0, size_of_val)
            + size_of_val(&mesh.indices[..]);
        let op = Op::DrawMesh(image.clone(), mesh.clone(), opacity);
        self.ops.push(op);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CountingPainter, PaintCounts};

    /// A painter that writes down every call it gets, method by method.
    #[derive(Default)]
    struct Log(Vec<String>);

    macro_rules! log {
        ($self:ident, $($arg:expr),*) => {
            $self.0.push([$(format!("{:?}", $arg)),*].join(" "))
        };
    }

    impl Painter for Log {
        fn save(&mut self) {
            log!(self, "save")
        }
        fn restore(&mut self) {
            log!(self, "restore")
        }
        fn transform(&mut self, t: Transform) {
            log!(self, "transform", t)
        }
        fn clip(&mut self, r: Rect) {
            log!(self, "clip", r)
        }
        fn fill(&mut self, r: Rect, c: Rgba) {
            log!(self, "fill", r, c)
        }
        fn line(&mut self, a: Point, b: Point, w: f64, c: Rgba) {
            log!(self, "line", a, b, w, c)
        }
        fn glyphs(&mut self, f: FontId, s: f64, g: &[Glyph], c: Rgba) {
            log!(self, "glyphs", f, s, g, c)
        }
        fn glyphs_with_text(&mut self, f: FontId, s: f64, g: &[Glyph], t: &GlyphText, c: Rgba) {
            log!(self, "glyphs_with_text", f, s, g, t, c)
        }
        fn glyph_run(&mut self, run: &PlacedRun, c: Rgba) {
            log!(self, "glyph_run", run, c)
        }
        fn unsupported(&mut self, capability: Capability) {
            log!(self, "unsupported", capability)
        }
        fn polyline(&mut self, p: &[Point], w: f64, c: Rgba) {
            log!(self, "polyline", p, w, c)
        }
        fn concat(&mut self, m: Affine) {
            log!(self, "concat", m)
        }
        fn clip_path(&mut self, path: &Path) {
            log!(self, "clip_path", path)
        }
        fn fill_path(&mut self, path: &Path, paint: &Paint) {
            log!(self, "fill_path", path, paint)
        }
        fn stroke_path(&mut self, path: &Path, s: &Stroke, paint: &Paint) {
            log!(self, "stroke_path", path, s, paint)
        }
        fn draw_image(&mut self, i: &Image, src: Rect, dst: Rect, o: f64) {
            log!(self, "draw_image", i, src, dst, o)
        }
        fn save_layer(&mut self, layer: &Layer) {
            log!(self, "save_layer", layer)
        }
        fn draw_mesh(&mut self, i: &Image, mesh: &Mesh, o: f64) {
            log!(self, "draw_mesh", i, mesh, o)
        }
    }

    const RED: Rgba = [200, 0, 0, 255];
    const UNIT: Rect = Rect(0., 0., 1., 1.);

    fn everything(p: &mut dyn Painter, image: &Image, mask: &Image) {
        let glyphs = [Glyph {
            id: 7,
            baseline: Point(1.25, 0.1 + 0.2),
        }];
        let mut text = GlyphText::default();
        text.push("fi");
        let path = Path::circle(Point(3., 4.), 5.);
        p.transform(Transform {
            offset: Point(3., 4.),
            scale: 1.5,
        });
        p.clip(Rect(0., 0., 9., 9.));
        p.save();
        p.concat(Affine::rotate(0.3));
        p.clip_path(&path);
        p.fill(UNIT, RED);
        p.line(Point(0., 0.), Point(5., 5.), 0.5, RED);
        p.polyline(&[Point(1., 2.), Point(3., 4.)], 2., RED);
        p.restore();
        p.glyphs(FontId(1), 12., &glyphs, RED);
        p.glyphs_with_text(FontId(1), 12., &glyphs, &text, RED);
        let run = PlacedRun {
            font: FontId(2),
            size: 9.,
            glyphs: glyphs.to_vec(),
            source: text,
            fonts: None,
        };
        p.glyph_run(&run, RED);
        p.save_layer(&Layer::opacity(0.5).mask(Mask::Image {
            image: mask.clone(),
            src: UNIT,
            dst: UNIT,
        }));
        p.fill_path(&path, &RED.into());
        p.stroke_path(&path, &Stroke::new(2.).dash(&[3., 1.], 0.), &RED.into());
        p.draw_image(image, UNIT, Rect(5., 5., 2., 2.), 0.7);
        p.draw_mesh(image, &Mesh::grid(UNIT, UNIT, 2, 2), 1.);
        p.restore();
        p.unsupported(Capability::DrawMesh);
    }

    #[test]
    fn a_replay_makes_every_call_again() {
        let (image, mask) = (Image::new(4, 4, 1., ()), Image::new(4, 4, 1., ()));
        let mut direct = Log::default();
        direct.save();
        everything(&mut direct, &image, &mask);
        direct.restore();
        let recording = Recording::new(|p| everything(p, &image, &mask));
        for n in 1..=2 {
            let mut again = Log::default();
            recording.replay(&mut again);
            assert_eq!(again.0, direct.0);
            assert_eq!(recording.clone().replays(), n);
        }
        // Every method of the trait but `supports`, so one that is added
        // later and forgotten here at least has this list to be added to.
        let mut names: Vec<&str> = direct
            .0
            .iter()
            .filter_map(|l| l.split(' ').next())
            .collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 18);
        assert_eq!(recording.images(), [mask, image], "each image once");
        assert!(recording.is_balanced() && !recording.is_empty());
        assert!(recording.bytes() > 1000 && recording.bytes() < 20_000);
    }

    #[test]
    fn a_recording_keeps_its_images() {
        let image = Image::new(4, 4, 1., ());
        let recording = Recording::new(|p| p.draw_image(&image, UNIT, UNIT, 1.));
        assert!(image.handles() > 1);
        drop(recording);
        assert_eq!(image.handles(), 1);
    }

    #[test]
    fn an_uneven_drawing_cannot_touch_the_painter_around_it() {
        let deep = Recording::new(|p| {
            p.save();
            p.save_layer(&Layer::default());
        });
        let mut log = Log::default();
        deep.replay(&mut log);
        let count = |log: &Log, name: &str| {
            let named = |l: &&String| l.starts_with(&format!("{name:?}"));
            log.0.iter().filter(named).count()
        };
        assert_eq!(count(&log, "save") + count(&log, "save_layer"), 3);
        assert_eq!(count(&log, "restore"), 3);
        assert!(!deep.is_balanced());

        let high = Recording::new(|p| {
            p.restore();
            p.fill(UNIT, RED);
        });
        let mut log = Log::default();
        high.replay(&mut log);
        assert_eq!((count(&log, "save"), count(&log, "restore")), (1, 1));
        assert!(!high.is_balanced());
    }

    #[test]
    fn a_recording_replays_into_a_recording() {
        let image = Image::new(4, 4, 1., ());
        let inner = Recording::new(|p| everything(p, &image, &image));
        let outer = Recording::new(|p| inner.replay(p));
        let counts = |r: &Recording| {
            let counts = Cell::new(PaintCounts::default());
            r.replay(&mut CountingPainter::new(&mut Log::default(), &counts));
            counts.get()
        };
        let (a, b) = (counts(&inner), counts(&outer));
        assert_eq!(b.calls, a.calls + 2, "one save and restore more");
        assert_eq!((a.glyph_runs, a.images, a.meshes), (3, 1, 1));
        assert_eq!((b.glyph_runs, b.images, b.meshes), (3, 1, 1));
        assert!(Recording::new(|_| {}).is_empty());
    }
}
