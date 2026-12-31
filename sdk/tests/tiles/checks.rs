//! A long document in tiles, with a caret over it, on any [Stage] of the
//! caret fixture: B05, the blink of B01 again after tiles were evicted and
//! after the surface was lost. It uses the SDK alone.

use crate::fixture::{shape, Stage, DESK, TOGGLES, VIEW};
use stavro_graphics_sdk::fonts::bundled;
use stavro_graphics_sdk::{
    Affine, Damage, Layer, Paint, Painter, Path, Point, Recording, Rect, Rgba, Shadow, Stroke,
    TileStats, Tiles, Transform,
};

const LONG: (f64, f64) = (320., 4000.);
const SIDE: u32 = 128;
const INK: Rgba = [32, 39, 47, 255];
const PAPER: Rgba = [255, 253, 247, 255];

/// What the page has beside its text and soft-edged boxes, which run across
/// the tiles.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Page {
    edited: bool,
    /// Rings across the tiles. The CPU renderer antialiases a curve that
    /// leaves the surface a little differently, so this page is compared only
    /// with its own tiles before they went.
    rings: bool,
}

fn draw_page(p: &mut dyn Painter, page: Page) {
    let fonts = bundled::book().expect("the bundled fonts load");
    let text = shape(
        &fonts,
        "A page far longer than any surface keeps to its budget, tile by tile.",
    );
    p.fill(Rect(0., 0., LONG.0, LONG.1), PAPER);
    for i in 0..40 {
        let y = 100. * f64::from(i);
        for (run, color) in text.placed(Point(16., y + 8.5)) {
            p.glyph_run(&run, color);
        }
        let mut layer = Layer::opacity(0.8).shadow(Shadow {
            offset: Point(1., 2.),
            blur: 2.,
            color: [20, 20, 40, 160],
        });
        // A layer without bounds is blurred for every tile, near or far, which
        // software WebGL is slow at. The first has none, to cover that case: it
        // is in view at once and crosses tiles at every scale. The bounds of
        // the others hold the box and its shadow (the offset and three blurs).
        if i > 0 {
            layer = layer.bounds(Rect(82.5, y + 52.25, 96., 43.));
        }
        p.save_layer(&layer);
        let hue = (i * 6) as u8;
        p.fill(Rect(90.5, y + 60.25, 80., 25.), [hue, 120, 200, 255]);
        p.restore();
        if page.rings {
            let ring = Path::circle(Point(230., y + 72.), 19.);
            p.stroke_path(&ring, &Stroke::new(1.5), &Paint::Solid(INK));
        }
    }
    if page.edited {
        p.fill(EDIT, [220, 30, 30, 255]);
    }
}

const EDIT: Rect = Rect(30., 40., 50., 6.);

/// The program: the document, its tiles and a caret. The stage is lent to
/// every call.
struct Long {
    content: Page,
    page: Recording,
    tiles: Tiles,
    /// How far down the view is, in surface units.
    top: f64,
    zoom: f64,
    caret: bool,
    /// Levels a pixel may differ from direct drawing: none on the CPU. A GPU
    /// rounds a blurred shadow by where it is in its target.
    slack: u8,
    /// The first frame's pixels.
    first: Vec<u8>,
}

/// What a frame, or a blink, cost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cost {
    pub page_replays: u64,
    pub painted: u64,
    pub direct: u64,
    pub misses: u64,
    pub evictions: u64,
    /// Replays into tiles, as the renderer's meter has it.
    pub renders: u64,
    pub glyph_runs: u64,
}

/// A budget with room for the view and `spare` tiles more.
fn budget(scale: f64, spare: usize) -> usize {
    let across = |v: f64| (v * scale / f64::from(SIDE)).ceil() as usize + 1;
    let page = across(LONG.0) - 1;
    (page * across(VIEW.1) + spare) * Tiles::new(1., 1., 0).with_side(SIDE).tile_bytes()
}

impl Long {
    fn new(scale: f64, budget: usize, rings: bool) -> Long {
        let content = Page {
            rings,
            ..Page::default()
        };
        Long {
            content,
            page: Recording::new(|p| draw_page(p, content)),
            tiles: Tiles::new(LONG.0, LONG.1, budget).with_side(SIDE),
            top: 0.,
            zoom: 1.,
            caret: false,
            slack: 0,
            first: Vec::new(),
        }
        .checked(scale)
    }

    fn checked(self, scale: f64) -> Long {
        // The page as one image would be over the budget, or prove nothing.
        let whole = LONG.0 * scale * LONG.1 * scale * 4.;
        assert!(self.stats().cache.budget as f64 * 2. < whole);
        self
    }

    fn stats(&self) -> TileStats {
        self.tiles.stats()
    }

    fn at(&self) -> Transform {
        Transform {
            offset: Point(8.3, 8.3 - self.top),
            scale: self.zoom,
        }
    }

    /// The caret stays in view, on the page.
    fn caret_rect(&self) -> Rect {
        let y = ((self.top + 60.) / self.zoom).round();
        Rect(47., y, 1., 18.)
    }

    fn show(&mut self, stage: &mut impl Stage, damage: Damage) {
        let (scale, page) = (stage.scale(), self.page.clone());
        let mut at = self.at();
        stage.offscreen(&mut |o| {
            let view = Rect(0., 0., VIEW.0, VIEW.1);
            at = self
                .tiles
                .prepare(o, scale, at, view, &mut |p| page.replay(p))
                .expect("the tiles are painted");
        });
        let caret = self.caret.then(|| self.caret_rect());
        stage.frame(damage, &mut |p| {
            self.tiles.draw(p, &mut |p| page.replay(p));
            draw_caret(p, at, caret);
        });
        let c = self.stats().cache;
        assert!(c.peak_bytes <= c.budget, "over the budget: {c:?}");
    }

    /// Show a frame, and count what it cost.
    fn cost(&mut self, stage: &mut impl Stage, act: impl FnOnce(&mut Long, &mut dyn Act)) -> Cost {
        stage.meters().document.take();
        stage.meters().frame.take();
        let (before, replays) = (self.stats(), self.page.replays());
        act(self, &mut Shown(stage));
        let (after, m) = (self.stats(), stage.meters());
        let (document, frame) = (m.document.work(), m.frame.work());
        Cost {
            page_replays: self.page.replays() - replays,
            painted: after.painted - before.painted,
            direct: after.direct - before.direct,
            misses: after.cache.misses - before.cache.misses,
            evictions: after.cache.evictions - before.cache.evictions,
            renders: document.replays,
            glyph_runs: document.glyph_runs + frame.glyph_runs,
        }
    }

    /// B01 on the tiles in view: [TOGGLES] changes of a caret.
    fn blink(&mut self, stage: &mut impl Stage) -> Cost {
        self.show(stage, Damage::All);
        let base = stage.screen().to_vec();
        // The caret's place on the surface, within a pixel.
        let c = self.caret_rect();
        let to = self.at().to_view(Point(c.0, c.1));
        let damage = Damage::rect(Rect(to.0, to.1, c.2 * self.zoom, c.3 * self.zoom), 1.);
        self.cost(stage, |long, act| {
            for i in 0..TOGGLES {
                long.caret = i % 2 == 0;
                act.show(long, damage);
                let same = act.screen() == &base[..];
                assert_eq!(same, !long.caret, "toggle {i}");
            }
        })
    }

    /// How many pixels differ, by more than the slack, from drawing the page
    /// itself in one whole frame at the same place.
    fn unlike(&self, stage: &mut impl Stage, compare: &mut impl Stage) -> usize {
        let (at, d) = (self.at(), stage.scale());
        let snap = |v: f64| (v * d).round() / d;
        let at = Transform {
            offset: Point(snap(at.offset.0), snap(at.offset.1)),
            ..at
        };
        let caret = self.caret.then(|| self.caret_rect());
        compare.frame(Damage::All, &mut |p| {
            p.save();
            p.transform(at);
            draw_page(p, self.content);
            p.restore();
            draw_caret(p, at, caret);
        });
        let (a, b) = (stage.screen(), compare.screen());
        assert_eq!(a.len(), b.len(), "the screens' sizes");
        let ink = b
            .chunks(4)
            .filter(|p| p[..3] != DESK[..3] && p[..3] != PAPER[..3]);
        assert!(ink.count() > 500, "there is something to compare");
        let far = |(a, b): (&u8, &u8)| a.abs_diff(*b) > self.slack;
        let pixels = a.chunks(4).zip(b.chunks(4));
        let wrong = pixels.filter(|(a, b)| a.iter().zip(*b).any(far)).count();
        // The tiles are this stage's, and may be dropped next.
        stage.current();
        wrong
    }

    fn same(&self, stage: &mut impl Stage, compare: &mut impl Stage, what: &str) {
        if self.content.rings {
            return;
        }
        let wrong = self.unlike(stage, compare);
        assert_eq!(wrong, 0, "{what}: pixels unlike direct drawing");
    }

    /// The first half of B05, on a new document: warm; evicted and rebuilt;
    /// warm again. Afterwards the caller loses the surface.
    fn evicted(&mut self, stage: &mut impl Stage, compare: &mut impl Stage) -> [Cost; 2] {
        let cold = self.cost(stage, |long, act| act.show(long, Damage::All));
        assert!(cold.painted > 0 && cold.painted == cold.renders, "{cold:?}");
        assert_eq!((cold.page_replays, cold.direct), (cold.painted, 0));
        self.same(stage, compare, "cold");
        self.first = stage.screen().to_vec();
        assert_warm(self.blink(stage));

        // Away until the first tiles are gone, and back.
        let away = self.cost(stage, |long, act| {
            for step in 1..=12 {
                long.top = 251.7 * f64::from(step);
                act.show(long, Damage::All);
            }
        });
        assert!(away.evictions > 0, "{away:?}");
        self.same(stage, compare, "scrolled");
        self.top = 0.;
        let evicted = self.cost(stage, |long, act| act.show(long, Damage::All));
        assert_eq!(evicted.painted, cold.painted, "all of them were gone");
        assert_eq!((evicted.misses, evicted.direct), (evicted.painted, 0));
        self.same(stage, compare, "evicted and rebuilt");
        assert!(stage.screen() == &self.first[..], "as before the eviction");
        assert_warm(self.blink(stage));
        [cold, evicted]
    }

    /// What a host does before its context goes, or when it is suspended.
    fn suspend(&mut self) {
        self.tiles.clear();
        assert_eq!(self.stats().cache.bytes, 0);
    }

    /// The second half, on the surface that came after [Long::suspend].
    fn recovered(&mut self, stage: &mut impl Stage, compare: &mut impl Stage) -> Cost {
        let lost = self.cost(stage, |long, act| act.show(long, Damage::All));
        assert!(lost.painted > 0);
        assert_eq!((lost.painted, lost.direct), (lost.renders, 0));
        self.same(stage, compare, "lost and rebuilt");
        assert!(stage.screen() == &self.first[..], "as before the loss");
        assert_warm(self.blink(stage));
        lost
    }

    fn edit(&mut self, edited: bool) {
        self.content.edited = edited;
        self.page = Recording::new(|p| draw_page(p, self.content));
    }

    /// An edit, a new zoom and another size.
    fn changes(&mut self, stage: &mut impl Stage, compare: &mut impl Stage) {
        self.edit(true);
        // Without invalidation the old tiles stay: the control.
        self.show(stage, Damage::All);
        assert!(self.unlike(stage, compare) > 0, "the control passes");
        self.tiles.invalidate(EDIT);
        let edit = self.cost(stage, |long, act| act.show(long, Damage::All));
        let edit_tiles = |scale: f64| {
            let last = |start: f64, len: f64| {
                let to = |v: f64| (v * scale / f64::from(SIDE)).floor() as u64;
                to(start + len) - to(start) + 1
            };
            last(EDIT.0, EDIT.2) * last(EDIT.1, EDIT.3)
        };
        assert_eq!(edit.painted, edit_tiles(stage.scale()), "{edit:?}");
        assert_eq!(self.unlike(stage, compare), 0, "edited");

        self.edit(false);
        self.tiles.invalidate(EDIT);
        for zoom in [1.37, 0.8] {
            self.zoom = zoom;
            self.top = 333.3;
            self.show(stage, Damage::All);
            self.same(stage, compare, &format!("zoom {zoom}"));
            self.show(stage, Damage::All);
            assert_eq!(self.stats().direct, 0, "zoom {zoom}");
        }
        (self.zoom, self.top) = (1., 0.);
        self.tiles.resize(LONG.0, 100.);
        self.show(stage, Damage::All);
        assert!(self.unlike(stage, compare) > 0, "it is cut off");
        self.tiles.resize(LONG.0, LONG.1);
        self.show(stage, Damage::All);
        self.same(stage, compare, "full size again");
    }
}

fn draw_caret(p: &mut dyn Painter, at: Transform, caret: Option<Rect>) {
    if let Some(r) = caret {
        p.save();
        p.concat(Affine::from(at));
        p.fill(r, INK);
        p.restore();
    }
}

fn assert_warm(c: Cost) {
    let still = Cost {
        page_replays: 0,
        painted: 0,
        direct: 0,
        misses: 0,
        evictions: 0,
        renders: 0,
        glyph_runs: 0,
    };
    assert_eq!(c, still, "a warm blink");
}

/// A [Stage] without its type, for the closures of [Long::cost].
trait Act {
    fn show(&mut self, long: &mut Long, damage: Damage);
    fn screen(&self) -> &[u8];
}

struct Shown<'a, S>(&'a mut S);

impl<S: Stage> Act for Shown<'_, S> {
    fn show(&mut self, long: &mut Long, damage: Damage) {
        long.show(self.0, damage);
    }
    fn screen(&self) -> &[u8] {
        self.0.screen()
    }
}

/// B05 as a whole. `lose` ends what the stage draws with and starts anew.
/// Returns what the cold frame, the eviction and the loss cost.
pub fn b05<S: Stage>(
    stage: &mut S,
    compare: &mut S,
    (rings, slack): (bool, u8),
    lose: impl FnOnce(),
) -> [Cost; 3] {
    let started = Started::new(stage, compare, (rings, slack));
    lose();
    started.finish(stage, compare)
}

/// B05 up to the loss, for a surface that is not lost and back at once.
pub struct Started(Long, [Cost; 2]);

impl Started {
    pub fn new<S: Stage>(stage: &mut S, compare: &mut S, (rings, slack): (bool, u8)) -> Started {
        let scale = stage.scale();
        let mut long = Long::new(scale, budget(scale, 6), rings);
        long.slack = slack;
        let costs = long.evicted(stage, compare);
        long.suspend();
        Started(long, costs)
    }

    /// The rest, on what the stage draws with now.
    pub fn finish<S: Stage>(self, stage: &mut S, compare: &mut S) -> [Cost; 3] {
        let Started(mut long, [cold, evicted]) = self;
        let lost = long.recovered(stage, compare);
        if !long.content.rings {
            long.changes(stage, compare);
        }
        [cold, evicted, lost]
    }
}

/// A budget smaller than the view: right pixels, but the document is drawn
/// in every frame, and the counters say so.
pub fn too_small<S: Stage>(stage: &mut S, compare: &mut S, slack: u8) {
    let scale = stage.scale();
    let two = 2 * Tiles::new(1., 1., 0).with_side(SIDE).tile_bytes();
    let mut long = Long::new(scale, two, false);
    long.slack = slack;
    long.show(stage, Damage::All);
    long.same(stage, compare, "a small budget");
    let blink = long.blink(stage);
    assert!(
        blink.direct > 0 && blink.page_replays >= TOGGLES,
        "{blink:?}"
    );
    assert_eq!(blink.painted, 0, "the kept tiles stay");
}
