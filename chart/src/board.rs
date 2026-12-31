//! The M5 board: images, layers and offscreen caches, as a card below the
//! M4 gallery.
//!
//! - **Photo** (top left): the bundled photo cropped and scaled, faded and
//!   masked by a radial vignette, behind translucent text and a vector star
//!   with a drop shadow.
//! - **Spotlight** (top right): the whole photo masked by a computed soft
//!   brush image, a highlighter stroke in multiply blend, and gradient notes
//!   casting shadows.
//! - **Cached page** (bottom): a small page ([NotePage], a [View] with text,
//!   a staff and the M0 note glyphs) is rendered once to an offscreen
//!   Surface and reused twice: as a layer that slides across the panel
//!   (key `Y`) and as a thumbnail. Handwritten annotations sit in their own
//!   cache over it with multiply blend; key `W` edits them, which
//!   re-renders only that cache. Key `U` switches the caches off so the
//!   same frame is drawn directly, for comparison.
//!
//! The demo owns the cache policy: [Board::refresh] renders what is
//! missing, stale or at the wrong resolution, and the host calls it before
//! drawing a frame. Counters show what each frame cost. All geometry is in
//! board units (a card [BOARD] wide and tall) except the page and its
//! annotations, which use page units ([PAGE]).

use crate::chart::Staff;
use stavro_application::{Reply, View};
use stavro_graphics::anim::{Easing, Track};
use stavro_graphics::{
    Affine, Blend, FontId, Glyph, GradientStop, Image, Layer, Mask, Offscreen, OffscreenError,
    Paint, Painter, Path, PlacedRun, Point, Rect, Rgba, Shadow, Stroke, TextError, TextMeasure,
    TextStyle,
};
use std::cell::Cell;
use std::f64::consts::{FRAC_PI_2, PI};
use std::time::Duration;

/// Card size in board units.
pub const BOARD: (f64, f64) = (576., 560.);
/// The cached page's size in page units (whole device pixels at the
/// demo's 4/3 board scale times 1, 1.25 and 2).
pub const PAGE: (f64, f64) = (240., 258.);
/// Where the page rests on the board (its top-left, board units).
pub const PAGE_AT: Point = Point(24., 276.);
/// How far `Y` slides the page to the right, in board units.
pub const SLIDE: f64 = 168.;
/// The slide's duration.
pub const SLIDE_TIME: Duration = Duration::from_millis(400);
/// The thumbnail's rectangle on the board (the page at 40%).
pub const THUMB: Rect = Rect(452., 300., 96., 104.);

/// The bundled photo: a procedural landscape (tools/gen-m5-photo.py).
///
/// The bytes are in a static: a constant that owned them would be copied into
/// every compilation unit that names it.
pub const PHOTO_PNG: &[u8] = {
    static PHOTO: [u8; include_bytes!("../../assets/images/lake.png").len()] =
        *include_bytes!("../../assets/images/lake.png");
    &PHOTO
};
/// The part of the photo the first panel shows (photo pixels = units).
pub const PHOTO_CROP: Rect = Rect(60., 40., 360., 240.);
/// The computed spotlight mask's size in pixels.
pub const MASK_SIZE: (u32, u32) = (160, 108);

const PAD: f64 = 12.;
const HEADING: f64 = 30.;
const PAPER: Rgba = [255, 253, 248, 255];
const CARD: Rgba = [255, 255, 255, 255];
const INK: Rgba = [32, 39, 47, 255];
const MUTED: Rgba = [120, 104, 80, 255];
const PALE: Rgba = [232, 224, 210, 255];
const RED_PEN: Rgba = [196, 40, 52, 255];
const BLUE_PEN: Rgba = [28, 76, 178, 255];

/// The three panels as `(name, rect)` in board units.
pub fn panels() -> [(&'static str, Rect); 3] {
    let w = (BOARD.0 - 3. * PAD) / 2.;
    [
        (
            "Photo: crop, scale, mask, fade",
            Rect(PAD, HEADING + PAD, w, 200.),
        ),
        (
            "Image mask, blend, gradients, shadows",
            Rect(2. * PAD + w, HEADING + PAD, w, 200.),
        ),
        (
            "Cached page: moving layer (Y), thumbnail, annotations (W)",
            Rect(PAD, HEADING + 2. * PAD + 200., BOARD.0 - 2. * PAD, 294.),
        ),
    ]
}

/// Where the first panel draws the cropped photo.
pub const PHOTO_DST: Rect = Rect(18., 60., 258., 172.);
/// Where the second panel draws the masked photo.
pub fn spot_dst() -> Rect {
    let r = panels()[1].1;
    Rect(r.0 + 6., r.1 + 18., r.2 - 12., r.3 - 24.)
}

/// The spotlight mask: a soft-edged brush shape, computed here (opaque
/// centre, feathered and slightly ragged edge). Unpremultiplied RGBA.
pub fn mask_pixels() -> Vec<u8> {
    let (w, h) = MASK_SIZE;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let u = (f64::from(x) + 0.5) / f64::from(w) * 2. - 1.;
            let v = (f64::from(y) + 0.5) / f64::from(h) * 2. - 1.;
            let angle = v.atan2(u);
            let edge = 0.86 + 0.05 * (5. * angle).sin() + 0.03 * (11. * angle + 1.).sin();
            let r = (u.powi(4) + v.powi(4)).powf(0.25) / edge;
            let a = ((1. - r) / 0.18).clamp(0., 1.);
            let a = a * a * (3. - 2. * a);
            out.extend_from_slice(&[0, 0, 0, (a * 255.).round() as u8]);
        }
    }
    out
}

/// Lays text out once, at construction, and counts the layouts.
pub(crate) struct Placer<'a> {
    pub(crate) measure: &'a dyn TextMeasure,
    pub(crate) fonts: &'a [FontId],
    pub(crate) layouts: &'a mut u64,
}

impl Placer<'_> {
    /// Lay `text` out at `size` in `width` and place its lines from `at`,
    /// `leading` apart; returns the baseline after the last line.
    pub(crate) fn place(
        &mut self,
        text: &str,
        size: f64,
        at: Point,
        width: f64,
        leading: f64,
        out: &mut Vec<PlacedRun>,
    ) -> Result<f64, TextError> {
        *self.layouts += 1;
        let style = TextStyle {
            fonts: self.fonts,
            size,
        };
        let l = self.measure.layout(text, style, width)?;
        let mut y = at.1;
        for line in &l.lines {
            line.place_into(Point(at.0, y), out);
            y += leading;
        }
        Ok(y)
    }
}

/// One M0 note glyph and its stem, relative to the note's origin, in chart
/// units.
#[derive(Debug, Clone)]
struct Note {
    run: PlacedRun,
    stem: Rect,
}

fn notes(staff: &Staff, music: &[PlacedRun]) -> Vec<Note> {
    let glyphs = music
        .iter()
        .flat_map(|r| r.glyphs.iter().map(move |g| (r, g)));
    [&staff.quarter, &staff.half]
        .into_iter()
        .zip(glyphs)
        .map(|(note, (run, g))| {
            let o = note.origin;
            Note {
                run: PlacedRun {
                    font: run.font,
                    size: run.size,
                    glyphs: vec![Glyph {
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
        .collect()
}

/// Staff geometry on the page (page units).
const PAGE_STAFF_TOP: f64 = 196.;
const PAGE_SPACE: f64 = 6.;

/// The small page the board caches: a title, a verse, a staff and the M0
/// note glyphs, in page units. Counts its own renders.
pub struct NotePage {
    title: Vec<PlacedRun>,
    subtitle: Vec<PlacedRun>,
    verse: Vec<PlacedRun>,
    notes: Vec<Note>,
    note_scale: f64,
    renders: Cell<u64>,
}

/// An original verse written for this demo.
const VERSE: &str = "The light grows long across the lake, the hills hold still in \
                     amber air; we set our tools down for the day and sing what quiet \
                     we can share.";

impl NotePage {
    fn new(
        fonts: &[FontId],
        measure: &dyn TextMeasure,
        staff: &Staff,
        music: &[PlacedRun],
        layouts: &mut u64,
    ) -> Result<Self, TextError> {
        Self::titled(
            "Evening Hymn",
            "a page cached once, drawn twice",
            fonts,
            measure,
            staff,
            music,
            layouts,
        )
    }

    /// The same page with its own title and subtitle (the M6 desk's chart
    /// and second page).
    pub(crate) fn titled(
        title_text: &str,
        subtitle_text: &str,
        fonts: &[FontId],
        measure: &dyn TextMeasure,
        staff: &Staff,
        music: &[PlacedRun],
        layouts: &mut u64,
    ) -> Result<Self, TextError> {
        let mut placer = Placer {
            measure,
            fonts,
            layouts,
        };
        let mut title = Vec::new();
        placer.place(
            title_text,
            16.,
            Point(16., 32.),
            f64::INFINITY,
            0.,
            &mut title,
        )?;
        let mut subtitle = Vec::new();
        placer.place(
            subtitle_text,
            8.,
            Point(16., 46.),
            f64::INFINITY,
            0.,
            &mut subtitle,
        )?;
        let mut verse = Vec::new();
        placer.place(VERSE, 10., Point(16., 74.), PAGE.0 - 32., 16., &mut verse)?;
        Ok(NotePage {
            title,
            subtitle,
            verse,
            notes: notes(staff, music),
            note_scale: PAGE_SPACE / staff.space,
            renders: Cell::new(0),
        })
    }

    /// Glyph runs one direct render draws.
    pub fn glyph_runs(&self) -> usize {
        self.title.len() + self.subtitle.len() + self.verse.len() + self.notes.len()
    }

    pub fn renders(&self) -> u64 {
        self.renders.get()
    }
}

impl View for NotePage {
    fn render(&self, p: &mut dyn Painter) {
        self.renders.set(self.renders.get() + 1);
        p.save();
        p.clip(Rect(0., 0., PAGE.0, PAGE.1));
        p.fill(Rect(0., 0., PAGE.0, PAGE.1), PAPER);
        // A soft header band: a gradient behind the title.
        p.fill_path(
            &Path::rect(Rect(0., 0., PAGE.0, 54.)),
            &Paint::Linear {
                start: Point(0., 0.),
                end: Point(0., 54.),
                stops: vec![
                    GradientStop::new(0., [246, 232, 206, 255]),
                    GradientStop::new(1., PAPER),
                ],
            },
        );
        for r in &self.title {
            r.draw(p, INK);
        }
        for r in &self.subtitle {
            r.draw(p, MUTED);
        }
        for r in &self.verse {
            r.draw(p, INK);
        }
        let s = PAGE_SPACE;
        for i in 0..5 {
            let y = PAGE_STAFF_TOP + s * f64::from(i);
            p.line(Point(16., y), Point(PAGE.0 - 16., y), 0.13 * s, INK);
        }
        let q = Point(70., PAGE_STAFF_TOP + 3.5 * s);
        let h = Point(140., PAGE_STAFF_TOP + 0.5 * s);
        for (note, at) in self.notes.iter().zip([q, h]) {
            p.save();
            p.concat(
                Affine::scale(self.note_scale, self.note_scale).then(Affine::translate(at.0, at.1)),
            );
            note.run.draw(p, INK);
            p.fill(note.stem, INK);
            p.restore();
        }
        p.restore();
    }
}

/// Handwritten marks over the page, in page units. Each edit makes a new
/// version: an arrow comes and goes and the pen colour alternates.
pub struct Annotation {
    edits: u64,
    renders: Cell<u64>,
}

/// Snap a generated coordinate to 1/1024 unit. Trigonometry is not
/// correctly rounded, so `sin` and `cos` may differ in the last bit between
/// the native and wasm builds; snapping keeps the recorded ops (and the web
/// parity dump) identical on every target. 1/1024 unit is far below a pixel.
pub fn snap(v: f64) -> f64 {
    (v * 1024.).round() / 1024.
}

/// A hand-drawn wobble: `n` points of `f(t)` for t in 0..=1, nudged by a
/// smooth deterministic tremor, snapped to the [snap] grid.
fn hand(n: usize, seed: f64, f: impl Fn(f64) -> Point) -> Vec<Point> {
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let Point(x, y) = f(t);
            let j = 0.7 * (t * 23. + seed).sin() + 0.4 * (t * 41. + 2. * seed).sin();
            Point(snap(x + 0.5 * j), snap(y + j))
        })
        .collect()
}

impl Annotation {
    fn new() -> Self {
        Annotation {
            edits: 0,
            renders: Cell::new(0),
        }
    }

    /// Content version: changes on every edit.
    pub fn version(&self) -> u64 {
        self.edits
    }

    pub fn renders(&self) -> u64 {
        self.renders.get()
    }

    pub fn color(&self) -> Rgba {
        if self.edits % 4 >= 2 {
            BLUE_PEN
        } else {
            RED_PEN
        }
    }

    /// The strokes as polylines in page units.
    pub fn strokes(&self) -> Vec<Vec<Point>> {
        // A loose loop around the title, overshooting where it closes.
        let mut out = vec![hand(48, 0.3, |t| {
            let a = -0.4 + t * 2.15 * PI;
            Point(68. + 60. * a.cos(), 26. + 15. * a.sin())
        })];
        // A wavy underline under the second verse line.
        out.push(hand(30, 1.7, |t| {
            Point(16. + 150. * t, 95. + 1.6 * (t * 14.).sin())
        }));
        // A check mark beside the staff.
        out.push(vec![
            Point(186., 206.),
            Point(194., 216.),
            Point(197., 214.),
            Point(214., 188.),
        ]);
        if self.edits % 2 == 1 {
            // An arrow pointing at the verse.
            out.push(hand(16, 3.1, |t| Point(206. - 40. * t, 148. - 34. * t)));
            out.push(vec![
                Point(176., 112.),
                Point(166., 114.),
                Point(170., 123.),
            ]);
        }
        out
    }
}

impl View for Annotation {
    fn render(&self, p: &mut dyn Painter) {
        self.renders.set(self.renders.get() + 1);
        let color = self.color();
        for s in self.strokes() {
            p.polyline(&s, 2.2, color);
        }
    }
}

/// One cached image and what it was made from.
#[derive(Default)]
struct Cache {
    image: Option<Image>,
    scale: f64,
    version: u64,
}

impl Cache {
    /// The image, if it shows content `version` (at whatever scale).
    fn current(&self, version: u64) -> Option<&Image> {
        self.image.as_ref().filter(|_| self.version == version)
    }
}

/// What a refresh re-rendered.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Refreshed {
    pub page: bool,
    pub annotation: bool,
}

/// What drawing has cost so far.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BoardCounters {
    /// Text layouts the board ran (all at construction).
    pub layouts: u64,
    /// Times the page view rendered (into a cache or directly).
    pub page_renders: u64,
    /// Times the annotation view rendered.
    pub annotation_renders: u64,
    /// Board frames that drew the page from its cache.
    pub cached_draws: u64,
    /// Board frames that drew the page directly (caches off or missing).
    pub direct_draws: u64,
    /// Cache refreshes: page and annotation.
    pub page_refreshes: u64,
    pub annotation_refreshes: u64,
}

pub struct Board {
    labels: Vec<PlacedRun>,
    captions: Vec<PlacedRun>,
    page: NotePage,
    annotation: Annotation,
    photo: Image,
    mask: Image,
    page_cache: Cache,
    note_cache: Cache,
    use_cache: bool,
    slide: Track<f64>,
    layouts: u64,
    cached_draws: Cell<u64>,
    direct_draws: Cell<u64>,
    page_refreshes: u64,
    annotation_refreshes: u64,
}

impl Board {
    /// Lay out the labels and the page once. `photo` and `mask` come from
    /// the host's backend ([PHOTO_PNG] decoded, [mask_pixels] uploaded).
    pub fn new(
        fonts: &[FontId],
        measure: &dyn TextMeasure,
        staff: &Staff,
        music: &[PlacedRun],
        photo: Image,
        mask: Image,
    ) -> Result<Self, TextError> {
        let mut layouts = 0;
        let mut placer = Placer {
            measure,
            fonts,
            layouts: &mut layouts,
        };
        let mut labels = Vec::new();
        placer.place(
            "M5 · Images and offscreen",
            15.,
            Point(PAD + 2., HEADING - 4.),
            f64::INFINITY,
            0.,
            &mut labels,
        )?;
        for (name, r) in panels() {
            placer.place(
                name,
                9.,
                Point(r.0 + 8., r.1 + 13.),
                f64::INFINITY,
                0.,
                &mut labels,
            )?;
        }
        let mut captions = Vec::new();
        placer.place(
            "Evening light over still water",
            15.,
            Point(30., 182.),
            f64::INFINITY,
            0.,
            &mut captions,
        )?;
        placer.place(
            "translucent text over a masked, faded photo",
            8.,
            Point(30., 198.),
            f64::INFINITY,
            0.,
            &mut captions,
        )?;
        let page = NotePage::new(fonts, measure, staff, music, &mut layouts)?;
        Ok(Board {
            labels,
            captions,
            page,
            annotation: Annotation::new(),
            photo,
            mask,
            page_cache: Cache::default(),
            note_cache: Cache::default(),
            use_cache: true,
            slide: Track::new(0.),
            layouts,
            cached_draws: Cell::new(0),
            direct_draws: Cell::new(0),
            page_refreshes: 0,
            annotation_refreshes: 0,
        })
    }

    pub fn size(&self) -> (f64, f64) {
        BOARD
    }

    pub fn page(&self) -> &NotePage {
        &self.page
    }

    pub fn annotation(&self) -> &Annotation {
        &self.annotation
    }

    pub fn photo(&self) -> &Image {
        &self.photo
    }

    /// The cached page and annotation images, if any.
    pub fn caches(&self) -> (Option<&Image>, Option<&Image>) {
        (
            self.page_cache.image.as_ref(),
            self.note_cache.image.as_ref(),
        )
    }

    /// Pixels per page unit of the current caches.
    pub fn cache_scale(&self) -> f64 {
        self.page_cache.scale
    }

    pub fn counters(&self) -> BoardCounters {
        BoardCounters {
            layouts: self.layouts,
            page_renders: self.page.renders(),
            annotation_renders: self.annotation.renders(),
            cached_draws: self.cached_draws.get(),
            direct_draws: self.direct_draws.get(),
            page_refreshes: self.page_refreshes,
            annotation_refreshes: self.annotation_refreshes,
        }
    }

    pub fn caching(&self) -> bool {
        self.use_cache
    }

    /// Caches on (the default) or off (every frame draws the page directly).
    /// Turning them off drops the images.
    pub fn set_caching(&mut self, on: bool) {
        self.use_cache = on;
        if !on {
            self.page_cache = Cache::default();
            self.note_cache = Cache::default();
        }
    }

    /// The page's current slide offset in board units.
    pub fn slide(&self) -> f64 {
        self.slide.value()
    }

    pub fn slide_at(&self, t: Duration) -> f64 {
        self.slide.value_at(t)
    }

    /// The page's rectangle on the board now.
    pub fn page_rect(&self) -> Rect {
        Rect(PAGE_AT.0 + self.slide(), PAGE_AT.1, PAGE.0, PAGE.1)
    }

    pub fn animating(&self) -> bool {
        !self.slide.is_settled()
    }

    /// `Y`: slide the page across the panel, or back.
    pub fn toggle_slide(&mut self, now: Duration) -> Reply {
        let target = if self.slide.target() > 0. { 0. } else { SLIDE };
        self.slide
            .animate_to(target, now, SLIDE_TIME, Easing::EaseInOut);
        Reply {
            handled: true,
            redraw: true,
            next_frame: self.animating(),
            ..Reply::default()
        }
    }

    /// `W`: edit the annotation. Only its cache goes stale.
    pub fn edit_annotation(&mut self) -> Reply {
        self.annotation.edits += 1;
        Reply {
            handled: true,
            redraw: true,
            ..Reply::default()
        }
    }

    pub fn frame(&mut self, now: Duration) -> Reply {
        let was = self.animating();
        self.slide.advance(now);
        Reply {
            handled: was,
            redraw: was,
            next_frame: self.animating(),
            ..Reply::default()
        }
    }

    /// Forget the cached images (their GPU context was lost). Content and
    /// state stay; the next refresh renders the caches again.
    pub fn drop_caches(&mut self) {
        self.page_cache = Cache::default();
        self.note_cache = Cache::default();
    }

    /// Bring the caches up to date for drawing at `scale` pixels per page
    /// unit. Content that changed is always re-rendered; a resolution
    /// change only when `settled` (not mid-zoom), so a zoom animation
    /// reuses the old pixels and the cache is exact again at rest. Old
    /// images are handed back for their surfaces to be recycled.
    pub fn refresh(
        &mut self,
        offscreen: &mut dyn Offscreen,
        scale: f64,
        settled: bool,
    ) -> Result<Refreshed, OffscreenError> {
        let mut done = Refreshed::default();
        if !self.use_cache {
            return Ok(done);
        }
        done.page = refresh_one(
            offscreen,
            &mut |p| self.page.render(p),
            0,
            &mut self.page_cache,
            scale,
            settled,
        )?;
        done.annotation = refresh_one(
            offscreen,
            &mut |p| self.annotation.render(p),
            self.annotation.version(),
            &mut self.note_cache,
            scale,
            settled,
        )?;
        self.page_refreshes += u64::from(done.page);
        self.annotation_refreshes += u64::from(done.annotation);
        Ok(done)
    }

    /// Draw the page and its annotations into `dst` (board units): from the
    /// caches when they hold the current content, else directly.
    fn draw_page(&self, p: &mut dyn Painter, dst: Rect, count: bool) {
        let src = Rect(0., 0., PAGE.0, PAGE.1);
        let page = self.page_cache.current(0).filter(|_| self.use_cache);
        let notes = self
            .note_cache
            .current(self.annotation.version())
            .filter(|_| self.use_cache);
        let place = |p: &mut dyn Painter| {
            p.concat(
                Affine::scale(dst.2 / PAGE.0, dst.3 / PAGE.1).then(Affine::translate(dst.0, dst.1)),
            )
        };
        match page {
            Some(image) => {
                p.draw_image(image, src, dst, 1.);
                if count {
                    self.cached_draws.set(self.cached_draws.get() + 1);
                }
            }
            None => {
                p.save();
                place(p);
                self.page.render(p);
                p.restore();
                if count {
                    self.direct_draws.set(self.direct_draws.get() + 1);
                }
            }
        }
        // Ink on paper: the annotations darken what is under them.
        p.save_layer(&Layer::default().blend(Blend::Multiply).bounds(dst));
        match notes {
            Some(image) => p.draw_image(image, src, dst, 1.),
            None => {
                place(p);
                self.annotation.render(p);
            }
        }
        p.restore();
    }

    /// Draw the card in board units.
    pub fn render(&self, p: &mut dyn Painter) {
        let card = Path::rounded_rect(Rect(0., 0., BOARD.0, BOARD.1), 10.);
        p.fill_path(&card, &PAPER.into());
        for (_, r) in panels() {
            let panel = Path::rounded_rect(r, 6.);
            p.fill_path(&panel, &CARD.into());
            p.stroke_path(&panel, &Stroke::new(0.75), &PALE.into());
        }
        for run in &self.labels {
            run.draw(p, MUTED);
        }
        self.photo_panel(p);
        self.spotlight_panel(p);
        self.page_panel(p);
    }

    fn photo_panel(&self, p: &mut dyn Painter) {
        let d = PHOTO_DST;
        let centre = Point(d.0 + d.2 / 2., d.1 + d.3 / 2.);
        // The photo, cropped and scaled, faded to 92% and vignetted.
        p.save_layer(
            &Layer::opacity(0.92)
                .mask(Mask::Paint(Paint::Radial {
                    center: centre,
                    radius: 150.,
                    stops: vec![
                        GradientStop::new(0., [0, 0, 0, 255]),
                        GradientStop::new(0.55, [0, 0, 0, 255]),
                        GradientStop::new(1., [0, 0, 0, 0]),
                    ],
                }))
                .bounds(d),
        );
        p.save();
        p.clip(d);
        p.draw_image(&self.photo, PHOTO_CROP, d, 1.);
        p.restore();
        p.restore();
        // A dark band so the caption reads, then the caption at 85%.
        p.fill_path(
            &Path::rounded_rect(Rect(24., 164., 246., 42.), 6.),
            &[16, 22, 34, 96].into(),
        );
        p.save_layer(&Layer::opacity(0.85).bounds(Rect(24., 164., 246., 42.)));
        for run in &self.captions {
            run.draw(p, [255, 255, 255, 230]);
        }
        p.restore();
        // A vector star with a drop shadow over the photo.
        let star = five_point_star(Point(236., 92.), 22., 9.);
        p.save_layer(
            &Layer::default()
                .shadow(Shadow {
                    offset: Point(2., 3.),
                    blur: 2.5,
                    color: [0, 0, 0, 120],
                })
                .bounds(Rect(212., 68., 48., 48.)),
        );
        p.fill_path(
            &star,
            &Paint::Linear {
                start: Point(220., 70.),
                end: Point(252., 114.),
                stops: vec![
                    GradientStop::new(0., [255, 232, 120, 255]),
                    GradientStop::new(1., [232, 150, 40, 255]),
                ],
            },
        );
        p.stroke_path(&star, &Stroke::new(1.), &[150, 92, 20, 255].into());
        p.restore();
    }

    fn spotlight_panel(&self, p: &mut dyn Painter) {
        let d = spot_dst();
        // The whole photo through the computed brush mask.
        p.save_layer(
            &Layer::default()
                .mask(Mask::Image {
                    image: self.mask.clone(),
                    src: self.mask.bounds(),
                    dst: d,
                })
                .bounds(d),
        );
        p.draw_image(&self.photo, self.photo.bounds(), d, 1.);
        p.restore();
        // A highlighter stroke: multiply keeps the photo's detail.
        p.save_layer(&Layer::default().blend(Blend::Multiply).bounds(Rect(
            d.0 + 12.,
            d.1 + 22.,
            226.,
            32.,
        )));
        p.stroke_path(
            &Path::polyline(&[
                Point(d.0 + 20., d.1 + 40.),
                Point(d.0 + 120., d.1 + 30.),
                Point(d.0 + 230., d.1 + 46.),
            ]),
            &Stroke::new(12.).cap(stavro_graphics::Cap::Round),
            &[255, 226, 60, 200].into(),
        );
        p.restore();
        // Gradient notes casting soft shadows.
        let notes = [
            (
                Rect(d.0 + 14., d.1 + 104., 64., 46.),
                [255, 236, 150, 255],
                [250, 206, 90, 255],
            ),
            (
                Rect(d.0 + 96., d.1 + 112., 64., 46.),
                [190, 226, 255, 255],
                [120, 180, 240, 255],
            ),
        ];
        for (r, a, b) in notes {
            p.save_layer(
                &Layer::default()
                    .shadow(Shadow {
                        offset: Point(3., 4.),
                        blur: 3.,
                        color: [0, 0, 0, 100],
                    })
                    .bounds(r),
            );
            p.fill_path(
                &Path::rounded_rect(r, 4.),
                &Paint::Linear {
                    start: Point(r.0, r.1),
                    end: Point(r.0, r.1 + r.3),
                    stops: vec![GradientStop::new(0., a), GradientStop::new(1., b)],
                },
            );
            p.restore();
        }
        // A radial "badge" with a shadow.
        let c = Point(d.0 + d.2 - 40., d.1 + d.3 - 34.);
        p.save_layer(
            &Layer::default()
                .shadow(Shadow {
                    offset: Point(0., 3.),
                    blur: 4.,
                    color: [20, 30, 60, 140],
                })
                .bounds(Rect(c.0 - 23., c.1 - 23., 46., 46.)),
        );
        p.fill_path(
            &Path::circle(c, 22.),
            &Paint::Radial {
                center: Point(c.0 - 6., c.1 - 6.),
                radius: 28.,
                stops: vec![
                    GradientStop::new(0., [255, 255, 255, 255]),
                    GradientStop::new(1., [70, 120, 200, 255]),
                ],
            },
        );
        p.restore();
    }

    fn page_panel(&self, p: &mut dyn Painter) {
        let page = self.page_rect();
        // The moving layer: the page (cached or direct) over its shadow. The
        // page is opaque paper, so the shadow is cast by its rectangle alone:
        // the page itself stays out of the shadow layer, which keeps its
        // text vector in print (a PDF rasterizes filtered layers).
        p.save_layer(
            &Layer::default()
                .shadow(Shadow {
                    offset: Point(0., 3.),
                    blur: 4.,
                    color: [0, 0, 0, 90],
                })
                .bounds(page),
        );
        p.fill(page, PAPER);
        p.restore();
        self.draw_page(p, page, true);
        // The thumbnail: the same images at 40%.
        p.save_layer(
            &Layer::default()
                .shadow(Shadow {
                    offset: Point(0., 1.5),
                    blur: 2.,
                    color: [0, 0, 0, 80],
                })
                .bounds(THUMB),
        );
        p.fill(THUMB, PAPER);
        p.restore();
        self.draw_page(p, THUMB, false);
        p.stroke_path(&Path::rect(THUMB), &Stroke::new(0.75), &PALE.into());
    }
}

fn refresh_one(
    offscreen: &mut dyn Offscreen,
    draw: &mut dyn FnMut(&mut dyn Painter),
    version: u64,
    cache: &mut Cache,
    scale: f64,
    settled: bool,
) -> Result<bool, OffscreenError> {
    if cache.current(version).is_some() && (cache.scale == scale || !settled) {
        return Ok(false);
    }
    let old = cache.image.take();
    let image = offscreen.paint(PAGE.0, PAGE.1, scale, old, draw)?;
    *cache = Cache {
        image: Some(image),
        scale,
        version,
    };
    Ok(true)
}

/// A five-pointed star (outer radius `r`, inner `inner`).
fn five_point_star(c: Point, r: f64, inner: f64) -> Path {
    let pts: Vec<Point> = (0..10)
        .map(|i| {
            let a = -FRAC_PI_2 + f64::from(i) * PI / 5.;
            let k = if i % 2 == 0 { r } else { inner };
            Point(snap(c.0 + k * a.cos()), snap(c.1 + k * a.sin()))
        })
        .collect();
    Path::polygon(&pts)
}
