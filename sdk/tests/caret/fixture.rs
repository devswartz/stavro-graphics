//! A document kept as a retained image, with a caret and a few translucent
//! marks drawn over it, and the checks B01 to B04 and B06 on any [Stage].
//! It uses the SDK alone. The blink timer belongs to the program: see [Blink].

use stavro_graphics_sdk::cache::{ByteCache, CacheStats};
use stavro_graphics_sdk::fonts::bundled;
use stavro_graphics_sdk::{
    image_from_rgba, Affine, Caret, Damage, Direction, FontBook, Image, Layer, Offscreen,
    OffscreenPool, Painter, Paragraph, PixelRect, Point, Rect, RetainedFrame, Rgba, Shadow,
    TextMeasure, TextSpan, TextStyle, Transform, Work, WorkMeter,
};
use std::cell::Cell;
use std::ops::Range;
use std::time::Duration;

pub const PAGE: (f64, f64) = (320., 200.);
/// The view in logical units: larger than the page, so that it has a border.
pub const VIEW: (f64, f64) = (344., 224.);
pub const DESK: Rgba = [214, 218, 224, 255];
const PAPER: Rgba = [255, 253, 247, 255];
const INK: Rgba = [32, 39, 47, 255];
const SELECTION: Rgba = [150, 190, 240, 255];
const TEXT_AT: Point = Point(16., 12.);
const CARET_WIDTH: f64 = 1.;
const UNDER_TEXT: &str = "The next page waits here and is uncovered as the first one slides away.";
/// The cache's key for that page; the first page's are its editions.
const UNDER: u64 = u64::MAX;
const CACHE_BYTES: usize = 8 << 20;
pub const TEXT: &str =
    "A stationary page keeps its glyphs, its picture and its selection while the caret blinks.";

/// Where frames go: a surface, and what the host does to present it.
pub trait Stage {
    fn scale(&self) -> f64;
    /// Lend the pool that makes the document's image.
    fn offscreen(&mut self, use_it: &mut dyn FnMut(&mut dyn Offscreen));
    /// Draw a frame of which `damage` changed, and present it.
    fn frame(&mut self, damage: Damage, draw: &mut dyn FnMut(&mut dyn Painter));
    /// What was presented, as RGBA.
    fn screen(&self) -> &[u8];
    /// The meters of the document's image and of the frame over it.
    fn meters(&self) -> &Meters;
    /// Make what this stage draws with the current one, as OpenGL needs before
    /// images made with it are dropped.
    fn current(&self) {}
}

#[derive(Default)]
pub struct Meters {
    pub document: WorkMeter,
    pub frame: WorkMeter,
}

/// The CPU: a retained frame, of which only the repainted pixels are copied
/// to the screen.
pub struct Cpu {
    fonts: FontBook,
    pool: OffscreenPool,
    frame: RetainedFrame,
    scale: f64,
    screen: Vec<u8>,
    meters: Meters,
}

impl Cpu {
    pub fn new(scale: f64) -> Cpu {
        let meters = Meters::default();
        let mut pool = OffscreenPool::new();
        pool.set_meter(Some(meters.document.clone()));
        let mut frame = RetainedFrame::default();
        frame.set_meter(Some(meters.frame.clone()));
        Cpu {
            fonts: bundled::book().expect("the bundled fonts load"),
            pool,
            frame,
            scale,
            screen: Vec::new(),
            meters,
        }
    }
}

/// The view's size in device pixels.
pub fn pixels(scale: f64) -> (u32, u32) {
    let px = |v: f64| (v * scale).round() as u32;
    (px(VIEW.0), px(VIEW.1))
}

impl Stage for Cpu {
    fn scale(&self) -> f64 {
        self.scale
    }
    fn offscreen(&mut self, use_it: &mut dyn FnMut(&mut dyn Offscreen)) {
        use_it(&mut self.pool.raster(&self.fonts));
    }
    fn frame(&mut self, damage: Damage, draw: &mut dyn FnMut(&mut dyn Painter)) {
        let size = pixels(self.scale);
        let areas = self
            .frame
            .paint(size, self.scale, DESK, &self.fonts, damage, |p| draw(p))
            .expect("the frame draws");
        self.screen.resize(self.frame.data().len(), 0);
        for a in areas {
            for y in a.y..a.y + a.h {
                let from = (y as usize * size.0 as usize + a.x as usize) * 4;
                let row = from..from + a.w as usize * 4;
                self.screen[row.clone()].copy_from_slice(&self.frame.data()[row]);
            }
        }
        let presented = areas.into_iter().map(PixelRect::area).sum::<u64>();
        self.meters
            .frame
            .record(|w| w.presented_pixels += presented);
    }
    fn screen(&self) -> &[u8] {
        &self.screen
    }
    fn meters(&self) -> &Meters {
        &self.meters
    }
}

/// The page: a selection, text and a picture with a soft edge.
struct Document {
    text: Paragraph,
    picture: Image,
    selection: Range<usize>,
    /// Counts what the library's meters should agree with.
    drawn: Cell<u64>,
}

impl Document {
    fn new(text: Paragraph) -> Document {
        let soft = |x: u32, y: u32| (x.min(47 - x).min(y).min(31 - y) * 32).min(255) as u8;
        let rgba: Vec<u8> = (0..32)
            .flat_map(|y| (0..48).flat_map(move |x| [90, 130, 60 + 4 * x as u8, soft(x, y)]))
            .collect();
        Document {
            text,
            picture: image_from_rgba(48, 32, &rgba, 1.).expect("the sizes match"),
            selection: 13..23,
            drawn: Cell::new(0),
        }
    }
    /// Draw the retained image, or the document without one.
    fn show(&self, image: Option<&Image>, p: &mut dyn Painter) {
        match image {
            Some(i) => p.draw_image(i, i.bounds(), i.bounds(), 1.),
            None => self.draw(p),
        }
    }
    fn draw(&self, p: &mut dyn Painter) {
        self.drawn.set(self.drawn.get() + 1);
        p.fill(Rect(0., 0., PAGE.0, PAGE.1), PAPER);
        for r in self.text.selection_rects(self.selection.clone()) {
            p.fill(Rect(r.0 + TEXT_AT.0, r.1 + TEXT_AT.1, r.2, r.3), SELECTION);
        }
        for (run, color) in self.text.placed(TEXT_AT) {
            p.glyphs(run.font, run.size, &run.glyphs, color);
        }
        let at = Rect(240., 140., 48., 32.);
        p.draw_image(&self.picture, self.picture.bounds(), at, 1.);
    }
}

/// A translucent note with a shadow, over the document.
pub type Mark = Rect;

/// What the shadow reaches beyond the mark: its offset and three times its
/// blur. This is the caller's part of the damage.
const SHADOW: Shadow = Shadow {
    offset: Point(1., 2.),
    blur: 1.5,
    color: [20, 20, 40, 160],
};
const MARK_MARGIN: f64 = 2. + 3. * 1.5;

fn draw_mark(p: &mut dyn Painter, r: Mark) {
    let bounds = Rect(r.0 - 8., r.1 - 8., r.2 + 16., r.3 + 16.);
    p.save_layer(&Layer::opacity(0.6).shadow(SHADOW).bounds(bounds));
    p.fill(r, [250, 210, 80, 200]);
    p.restore();
}

/// How the page lies in the view.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub at: Transform,
    /// Clips in the view and in the page, one inside the other.
    pub window: Rect,
    pub pane: Rect,
}

/// On whole pixels at every scale used here.
pub const ALIGNED: Place = Place {
    at: Transform {
        offset: Point(8., 8.),
        scale: 1.,
    },
    window: Rect(0., 0., VIEW.0, VIEW.1),
    pane: Rect(0., 0., PAGE.0, PAGE.1),
};
/// On fractions of a pixel, zoomed, and cut by both clips.
pub const FRACTIONAL: Place = Place {
    at: Transform {
        offset: Point(5.3, 9.7),
        scale: 1.07,
    },
    window: Rect(12.4, 6.1, 300.3, 190.7),
    pane: Rect(3.2, 4.6, 280.9, 170.3),
};

/// The program: a document, what lies over it, and a stage.
pub struct Scene<S> {
    /// Before the stage: a GPU image must go before its context.
    cache: ByteCache<u64, Image>,
    document: Document,
    /// A second page that lies still under the first, if there is one.
    under: Option<Document>,
    edition: u64,
    /// False makes the control, which draws the document in every frame.
    retain: bool,
    pub place: Place,
    pub caret: usize,
    pub caret_shown: bool,
    pub marks: Vec<Mark>,
    /// Calls that shape text.
    shaped: u64,
    frames: u64,
    fonts: FontBook,
    pub stage: S,
}

/// What the scene did since [Scene::reset].
#[derive(Debug, Clone, Copy)]
pub struct Report {
    pub document: Work,
    pub frame: Work,
    pub cache: CacheStats,
    pub drawn: u64,
    pub shaped: u64,
    pub frames: u64,
}

impl<S: Stage> Scene<S> {
    pub fn new(stage: S, place: Place, retain: bool) -> Scene<S> {
        let fonts = bundled::book().expect("the bundled fonts load");
        let document = Document::new(shape(&fonts, TEXT));
        Scene {
            cache: ByteCache::new(CACHE_BYTES),
            document,
            under: None,
            edition: 0,
            retain,
            place,
            caret: 30,
            caret_shown: false,
            marks: Vec::new(),
            shaped: 1,
            frames: 0,
            fonts,
            stage,
        }
    }

    /// Lay another page under this one, where [ALIGNED] has it.
    pub fn lay_under(&mut self) {
        self.under = Some(Document::new(shape(&self.fonts, UNDER_TEXT)));
        self.shaped += 1;
    }

    /// Replace the text. The old image goes, so no later frame can show it.
    /// Returns the damage: where the text was and is.
    pub fn edit(&mut self, text: &str) -> Damage {
        let old = self.document.text.height;
        self.document.text = shape(&self.fonts, text);
        self.shaped += 1;
        self.edition += 1;
        let tall = old.max(self.document.text.height);
        // Glyphs may reach a little beyond their line.
        self.damage(Rect(0., TEXT_AT.1, PAGE.0, tall), 4.)
    }

    fn caret_rect(&self) -> Rect {
        let c = self.document.text.caret_rect(Caret::downstream(self.caret));
        let c = c.expect("a caret in the text");
        let (x, y) = ((TEXT_AT.0 + c.x).round(), (TEXT_AT.1 + c.top).round());
        Rect(x, y, CARET_WIDTH, (c.bottom - c.top).round())
    }

    /// The caret's place now, as damage in the view.
    pub fn caret_damage(&self) -> Damage {
        self.damage(self.caret_rect(), 0.)
    }

    /// The page's place now, as damage in the view.
    pub fn page_damage(&self) -> Damage {
        self.damage(Rect(0., 0., PAGE.0, PAGE.1), 0.)
    }

    /// Drop the page's image, as for another scale or a lost GPU context.
    pub fn forget(&mut self) {
        self.cache.clear();
    }

    pub fn mark_damage(&self, mark: Mark) -> Damage {
        self.damage(mark, MARK_MARGIN)
    }

    fn damage(&self, r: Rect, margin: f64) -> Damage {
        let Transform { offset, scale } = self.place.at;
        let to_view = Affine {
            a: scale,
            b: 0.,
            c: 0.,
            d: scale,
            e: offset.0,
            f: offset.1,
        };
        Damage::rect(r, margin)
            .within(self.place.pane)
            .mapped(to_view)
            .within(self.place.window)
    }

    /// Draw one frame of which `damage` changed.
    pub fn show(&mut self, damage: Damage) {
        self.frames += 1;
        let pages = [
            Some((self.edition, &self.document, self.place.at.scale)),
            self.under.as_ref().map(|d| (UNDER, d, 1.)),
        ];
        for (key, document, zoom) in pages.into_iter().flatten() {
            if !self.retain || self.cache.get(&key).is_some() {
                continue;
            }
            // Draw into the pixels of the edition before, if it has gone.
            let ages = self.cache.keys_by_age();
            let last = ages.iter().find(|k| key != UNDER && **k != UNDER);
            let mut old = last.and_then(|k| self.cache.remove(k));
            let scale = self.stage.scale() * zoom;
            let mut made = None;
            self.stage.offscreen(&mut |o| {
                let image = o.paint(PAGE.0, PAGE.1, scale, old.take(), &mut |p| document.draw(p));
                made = Some(image.expect("the document draws"));
            });
            let image = made.expect("the stage lends its pool");
            let (w, h) = image.pixel_size();
            let bytes = w as usize * h as usize * 4;
            self.cache
                .insert(key, image, bytes)
                .expect("the page fits the cache");
        }
        let image = self.cache.peek(&self.edition);
        let (document, under) = (&self.document, self.under.as_ref());
        let under = under.map(|d| (d, self.cache.peek(&UNDER)));
        let caret = self.caret_shown.then(|| self.caret_rect());
        let (place, marks) = (self.place, &self.marks);
        self.stage.frame(damage, &mut |p| {
            p.save();
            p.clip(place.window);
            if let Some((document, image)) = under {
                p.save();
                p.transform(ALIGNED.at);
                p.clip(ALIGNED.pane);
                document.show(image, p);
                p.restore();
            }
            p.transform(place.at);
            p.clip(place.pane);
            document.show(image, p);
            for m in marks {
                draw_mark(p, *m);
            }
            if let Some(r) = caret {
                p.fill(r, INK);
            }
            p.restore();
        });
    }

    pub fn show_caret(&mut self, shown: bool) {
        self.caret_shown = shown;
        self.show(self.caret_damage());
    }

    /// Start counting again.
    pub fn reset(&mut self) {
        self.stage.meters().document.take();
        self.stage.meters().frame.take();
        self.document.drawn.set(0);
        if let Some(d) = &self.under {
            d.drawn.set(0);
        }
        (self.shaped, self.frames) = (0, 0);
    }

    pub fn report(&self) -> Report {
        Report {
            document: self.stage.meters().document.work(),
            frame: self.stage.meters().frame.work(),
            cache: self.cache.stats(),
            drawn: self.document.drawn.get() + self.under.as_ref().map_or(0, |d| d.drawn.get()),
            shaped: self.shaped,
            frames: self.frames,
        }
    }

    /// Fail unless the screen is what a new scene in the same state draws in
    /// one whole frame.
    pub fn matches(&self, stage: S, retain: bool, text: &str, what: &str) -> S {
        let (wrong, stage) = self.unlike(stage, retain, text);
        assert_eq!(wrong, 0, "{what}: pixels unlike a full redraw");
        stage
    }

    /// How many pixels differ from that whole frame.
    pub fn unlike(&self, stage: S, retain: bool, text: &str) -> (usize, S) {
        let mut whole = Scene::new(stage, self.place, retain);
        whole.edit(text);
        if self.under.is_some() {
            whole.lay_under();
        }
        whole.caret = self.caret;
        whole.caret_shown = self.caret_shown;
        whole.marks = self.marks.clone();
        whole.show(Damage::All);
        let (a, b) = (self.stage.screen(), whole.stage.screen());
        assert_eq!(a.len(), b.len(), "the screens' sizes");
        let wrong = a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| a != b);
        let wrong = wrong.count();
        // The other scene's images go with their own stage current; then this
        // scene's is, for whatever its caller drops next.
        whole.forget();
        self.stage.current();
        (wrong, whole.stage)
    }
}

pub fn shape(fonts: &FontBook, text: &str) -> Paragraph {
    let span = TextSpan {
        range: 0..text.len(),
        style: TextStyle {
            fonts: &[bundled::TEXT],
            size: 16.,
        },
        color: INK,
    };
    fonts
        .paragraph(text, &[span], Direction::Ltr, PAGE.0 - 32.)
        .expect("the bundled face has the text")
}

/// The caller's blink timer. It asks to be woken, never for a frame: only a
/// tick that changes the caret needs one.
#[derive(Default)]
pub struct Blink {
    next: Option<Duration>,
    shown: bool,
}

impl Blink {
    pub const PERIOD: Duration = Duration::from_millis(500);

    pub fn start(&mut self, now: Duration) {
        (self.next, self.shown) = (Some(now + Self::PERIOD), true);
    }
    pub fn stop(&mut self) {
        self.next = None;
    }
    /// When to call [Blink::tick] next; `None` when stopped.
    pub fn wake_at(&self) -> Option<Duration> {
        self.next
    }
    /// The caret's new state, if it changed by `now`.
    pub fn tick(&mut self, now: Duration) -> Option<bool> {
        let due = self.next.filter(|next| now >= *next)?;
        self.next = Some(due + Self::PERIOD);
        self.shown = !self.shown;
        Some(self.shown)
    }
}

/// B01: what a warm blink did that it must not do; empty if it passes.
pub fn blink_faults(r: &Report) -> Vec<String> {
    let counts = [
        ("document callbacks", r.drawn),
        ("document replays", r.document.replays),
        ("shaping calls", r.shaped),
        (
            "glyph runs",
            r.document.glyph_runs + r.frame.glyph_runs + r.frame.skipped,
        ),
        ("document pixels rebuilt", r.document.repainted_pixels),
    ];
    counts
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(what, n)| format!("{n} {what}"))
        .collect()
}

pub const TOGGLES: u64 = 100;

/// Warm the scene, toggle the caret [TOGGLES] times and report that alone.
/// The page must be the same afterwards.
pub fn blink<S: Stage>(scene: &mut Scene<S>) -> Report {
    scene.show(Damage::All);
    scene.show_caret(true);
    scene.show_caret(false);
    let base = scene.stage.screen().to_vec();
    scene.reset();
    for i in 0..TOGGLES {
        scene.show_caret(i % 2 == 0);
        let same = scene.stage.screen() == &base[..];
        assert_eq!(same, i % 2 == 1, "toggle {i}");
    }
    scene.report()
}

/// B01, with the control that must fail it. Returns both reports.
pub fn b01<S: Stage>(mut stage: impl FnMut() -> S) -> [Report; 2] {
    let warm = blink(&mut Scene::new(stage(), ALIGNED, true));
    assert_eq!(blink_faults(&warm), Vec::<String>::new());
    assert_eq!(warm.frames, TOGGLES);
    let control = blink(&mut Scene::new(stage(), ALIGNED, false));
    assert!(!blink_faults(&control).is_empty(), "the control passes B01");
    assert_eq!(control.drawn, TOGGLES);
    [warm, control]
}

/// B02: the caret moves within a line, across lines and to the clipped edge.
pub fn b02<S: Stage>(mut stage: impl FnMut() -> S) {
    for place in [ALIGNED, FRACTIONAL] {
        let mut scene = Scene::new(stage(), place, true);
        scene.show(Damage::All);
        scene.show_caret(true);
        scene.reset();
        for to in [31, 32, 70, 0, TEXT.len()] {
            let old = scene.caret_damage();
            scene.caret = to;
            scene.show(old.union(scene.caret_damage()));
            scene.matches(stage(), true, TEXT, &format!("caret to {to}, {place:?}"));
        }
        assert_eq!(blink_faults(&scene.report()), Vec::<String>::new());
    }
}

/// B03: an edit under a visible caret, which is then hidden. `direct` also
/// compares with a document that was never an image.
pub fn b03<S: Stage>(mut stage: impl FnMut() -> S, direct: bool) {
    let after = "A stationary page keeps an EDITED line under the caret.";
    let mut scene = Scene::new(stage(), ALIGNED, true);
    scene.show(Damage::All);
    scene.show_caret(true);
    let before = scene.stage.screen().to_vec();
    scene.reset();
    let caret = scene.caret_damage();
    let damage = scene.edit(after);
    scene.show(damage.union(caret).union(scene.caret_damage()));
    assert!(scene.stage.screen() != &before[..], "the edit shows");
    assert_eq!(scene.report().document.replays, 1, "one refresh");
    for (shown, what) in [(true, "edited"), (false, "caret hidden")] {
        if !shown {
            scene.show_caret(false);
        }
        scene.matches(stage(), true, after, what);
        if direct {
            scene.matches(stage(), false, after, what);
        }
    }
    assert_eq!(scene.report().document.replays, 1, "hiding draws nothing");
}

/// B04: distant places change in one frame, with translucent, shadowed
/// marks. Returns the pixels repainted for two places and for three.
pub fn b04<S: Stage>(mut stage: impl FnMut() -> S) -> [u64; 2] {
    let corner = Rect(12., 150., 30., 20.);
    let far = Rect(250., 20., 25., 18.);
    let mut out = [0; 2];
    for place in [FRACTIONAL, ALIGNED] {
        for (i, marks) in [vec![corner], vec![corner, far]].into_iter().enumerate() {
            let mut scene = Scene::new(stage(), place, true);
            scene.caret = 5;
            scene.show(Damage::All);
            scene.reset();
            scene.caret_shown = true;
            scene.marks = marks.clone();
            let damage = marks
                .iter()
                .fold(scene.caret_damage(), |d, m| d.union(scene.mark_damage(*m)));
            scene.show(damage);
            let what = format!("{} places, {place:?}", marks.len() + 1);
            scene.matches(stage(), true, TEXT, &what);
            out[i] = scene.report().frame.repainted_pixels;
            // And away again.
            scene.caret_shown = false;
            scene.marks.clear();
            scene.show(damage);
            scene.matches(stage(), true, TEXT, &format!("{what}, gone"));
            assert_eq!(blink_faults(&scene.report()), Vec::<String>::new());
        }
    }
    out
}

/// B06: two seconds of a host's loop. A running timer needs a frame for each
/// change and none between; a stopped one needs none at all.
pub fn b06<S: Stage>(stage: S) {
    let mut scene = Scene::new(stage, ALIGNED, true);
    scene.show(Damage::All);
    let mut blink = Blink::default();
    blink.start(Duration::ZERO);
    scene.show_caret(true);
    let mut frames = |blink: &mut Blink, from: u64| {
        scene.reset();
        for ms in from..from + 2000 {
            if let Some(shown) = blink.tick(Duration::from_millis(ms)) {
                scene.show_caret(shown);
            }
        }
        let r = scene.report();
        assert_eq!(r.frame.replays, r.frames, "the meter agrees");
        r.frames
    };
    assert_eq!(frames(&mut blink, 1), 4);
    assert_eq!(blink.wake_at(), Some(Duration::from_millis(2500)));
    blink.stop();
    assert_eq!(blink.wake_at(), None);
    assert_eq!(frames(&mut blink, 2001), 0);
}
