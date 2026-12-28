//! M10: a 100-page document, generated deterministically from [SEED], to
//! measure scrolling, zooming, annotating, resizing and turning pages.
//!
//! Every page carries a title, about a thousand characters of paragraphs
//! across scripts (Latin, Spanish, Korean, Hebrew, Arabic and Devanagari,
//! right-to-left where the script is), M4 vector objects, M1 ink written as
//! real pen samples and, on every third page, the M5 photo. Nothing is a
//! binary asset beyond the photo the demo already bundles.
//!
//! [DocView] shows the pages in a continuous vertical scroll on an M3
//! [Viewport] (wheel, trackpad, pinch, keyboard, touch drag with fling) or
//! as a spread whose pages turn with the M7 curl (B toggles; Q and A, the
//! arrows or a drag on a page edge turn). M2 animations (P) run over
//! either.
//!
//! Performance policy, all here in the demo:
//!
//! - **Culling and virtualisation.** Only pages meeting the visible region
//!   are laid out or painted. Paragraph layouts live in a byte-budget
//!   [ByteCache] ([LAYOUT_BUDGET]), so the document never holds every
//!   page's layout.
//! - **Page cache.** Each visible page is drawn from an M5 offscreen image
//!   held in a byte-budget LRU [ByteCache] ([PAGE_BUDGET]). The images a
//!   page pushes out go before its own is rendered, so the budget bounds
//!   that image too, and one of them is recycled as its surface. While a
//!   zoom animates, cached pages are drawn scaled and re-rendered when the
//!   viewport comes to rest; the images at the old scale are freed first.
//!   A page whose pixels would exceed [PAGE_CAP] (a deep zoom) is drawn
//!   directly, clipped, instead of cached. When a frame has no miss, it
//!   prefetches one adjacent page, below before above, as long as each fits
//!   beside the visible ones.
//! - **Annotation.** A stroke in progress is drawn live over the cached
//!   page; lifting the pen commits it to the page's ink (document data) and
//!   re-renders that page once.
//! - **Resource loss.** [DocView::purge] drops every cached image (a lost
//!   GPU context, a memory warning); the next refresh rebuilds what is
//!   visible from the document, which is never stored in a cache.

use crate::book::{curl_for, mirror};
use crate::curl::{self, Curl, Sheet};
use crate::ink::{Control, Ink, Stroke as InkStroke, Tool, PALETTE};
use stavro_graphics::anim::{Easing, Track};
use stavro_graphics::cache::{ByteCache, CacheStats};
use stavro_graphics::viewport::Viewport;
use stavro_graphics::{
    Affine, Cap, Direction, FontId, GradientStop, Image, Join, Layer, Mesh, Offscreen,
    OffscreenError, Paint, Painter, Paragraph, Path, Point, PointerId, PointerKind, PointerPhase,
    PointerSample, Rect, Reply, Rgba, Stroke, TextError, TextMeasure, TextSpan, TextStyle,
    Transform, VelocityTracker, View,
};
use stavro_graphics_skia::fonts::bundled;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// The committed seed every page is generated from.
pub const SEED: u64 = 0x5354_4156_524f_0010;
pub const PAGES: usize = 100;
/// US Letter in points.
pub const PAGE: (f64, f64) = (612., 792.);
/// Gap between pages in the scroll, page units.
pub const GAP: f64 = 24.;
const MARGIN: f64 = 54.;
const COLUMN: f64 = PAGE.0 - 2. * MARGIN;
/// Characters each page's paragraphs reach at least (title and footer extra).
pub const PAGE_CHARS: usize = 1000;
/// Vector objects per page.
pub const SHAPES_PER_PAGE: usize = 36;
/// Seeded ink strokes per page.
pub const STROKES_PER_PAGE: usize = 3;
/// Pages carrying the photo: every `PHOTO_EVERY`-th, from the first.
pub const PHOTO_EVERY: usize = 3;
/// The page image cache's budget in bytes (RGBA pixels).
pub const PAGE_BUDGET: usize = 64 << 20;
/// A page larger than this (bytes of pixels) is drawn directly.
pub const PAGE_CAP: usize = 16 << 20;
/// The layout cache's budget (an estimate of the layouts' size).
pub const LAYOUT_BUDGET: usize = 8 << 20;
pub const MIN_SCALE: f64 = 0.15;
pub const MAX_SCALE: f64 = 8.;
/// The grab band along a spread page's free edge, page units.
pub const EDGE: f64 = 60.;
const FLICK: f64 = 400.;
const SETTLE_SPEED: f64 = 1600.;
const SETTLE_MIN: f64 = 0.24;
const SETTLE_MAX: f64 = 0.56;
const FLING_RATE: f64 = 4.;
const FLING_REST: f64 = 30.;
/// Keyboard and wheel easing.
const EASE: Duration = Duration::from_millis(160);
/// A pinch is at rest this long after its last zoom sample: until then the
/// cache is drawn scaled, then re-rendered once at the final scale.
pub const PINCH_REST: Duration = Duration::from_millis(120);
/// Number of concurrent M2 sparks P starts.
pub const SPARKS: usize = 24;

const BG: Rgba = [205, 199, 188, 255];
const PAPER: Rgba = [255, 253, 248, 255];
const SHADOW: Rgba = [0, 0, 0, 40];
const INK_TEXT: Rgba = [32, 39, 47, 255];
const TITLE: Rgba = [20, 30, 90, 255];
const MUTED: Rgba = [110, 96, 76, 255];
const THUMB: Rgba = [60, 60, 60, 120];
const FAULT: Rgba = [200, 20, 20, 255];
const BACK_SHOW: f64 = 0.16;
const SPREAD_BG: Rgba = [214, 206, 192, 255];

/// splitmix64: small, deterministic on every target.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// `0..n`.
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n.max(1)
    }
    /// A multiple of 0.25 in `lo..hi` (exact in binary, so geometry is the
    /// same bits everywhere).
    pub fn quarter(&mut self, lo: f64, hi: f64) -> f64 {
        let steps = ((hi - lo) * 4.).max(1.) as u64;
        lo + self.below(steps) as f64 * 0.25
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    English,
    Spanish,
    Korean,
    Hebrew,
    Arabic,
    Devanagari,
}

impl Script {
    fn words(self) -> &'static str {
        match self {
            Script::English => "the quiet river carried morning light across stone and field while voices gathered near the old bridge to sing a slow song of harvest and return under a wide and patient sky",
            Script::Spanish => "la luz de la mañana cruza el río y las voces cantan juntas con alegría bajo los árboles del camino viejo hacia el pueblo donde el pan está caliente",
            Script::Korean => "아침 햇살 강물 노래 함께 우리 목소리 들판 바람 마을 다리 저녁 별빛 고요한 길 따뜻한 빵",
            Script::Hebrew => "אור הבוקר על הנהר והקולות שרים יחד בשמחה ליד הגשר הישן בשדה הרחב תחת שמיים",
            Script::Arabic => "ضوء الصباح على النهر والأصوات تغني معا بفرح قرب الجسر القديم في الحقل الواسع تحت سماء",
            Script::Devanagari => "सुबह की रोशनी नदी पर गिरती है और आवाज़ें साथ में गाती हैं पुराने पुल के पास खेत में",
        }
    }
    fn direction(self) -> Direction {
        match self {
            Script::Hebrew | Script::Arabic => Direction::Rtl,
            _ => Direction::Ltr,
        }
    }
    fn pick(rng: &mut Rng) -> Script {
        match rng.below(10) {
            0..=3 => Script::English,
            4 | 5 => Script::Spanish,
            6 => Script::Korean,
            7 => Script::Hebrew,
            8 => Script::Arabic,
            _ => Script::Devanagari,
        }
    }
}

/// One paragraph's source.
#[derive(Debug, Clone)]
pub struct ParaSource {
    pub text: String,
    pub script: Script,
}

/// One vector object.
#[derive(Debug, Clone)]
pub struct Shape {
    pub path: Path,
    pub paint: Paint,
    pub stroke: Option<Stroke>,
}

/// One page of the document: its data, never a cache.
pub struct PageData {
    pub index: usize,
    pub title: String,
    pub footer: String,
    pub paragraphs: Vec<ParaSource>,
    pub shapes: Vec<Shape>,
    /// The part of the photo it shows and where, page units.
    pub photo: Option<(Rect, Rect)>,
    pub ink: Ink,
}

impl PageData {
    pub fn chars(&self) -> usize {
        self.title.chars().count()
            + self.footer.chars().count()
            + self
                .paragraphs
                .iter()
                .map(|p| p.text.chars().count())
                .sum::<usize>()
    }
}

fn color(rng: &mut Rng, alpha: u8) -> Rgba {
    const HUES: [Rgba; 8] = [
        [178, 34, 52, 0],
        [24, 84, 160, 0],
        [40, 140, 70, 0],
        [214, 140, 20, 0],
        [120, 60, 160, 0],
        [20, 140, 150, 0],
        [90, 90, 90, 0],
        [200, 90, 60, 0],
    ];
    let [r, g, b, _] = HUES[rng.below(8) as usize];
    [r, g, b, alpha]
}

fn paragraph_text(rng: &mut Rng, script: Script, target: usize) -> String {
    let words: Vec<&str> = script.words().split(' ').collect();
    let mut s = String::new();
    let mut n = 0;
    while n < target {
        if !s.is_empty() {
            s.push(' ');
            n += 1;
        }
        let w = words[rng.below(words.len() as u64) as usize];
        s.push_str(w);
        n += w.chars().count();
    }
    s.push('.');
    s
}

/// A vector object in the figure area.
fn shape(rng: &mut Rng, area: Rect) -> Shape {
    let Rect(x, y, w, h) = area;
    let c = Point(
        rng.quarter(x + 20., x + w - 20.),
        rng.quarter(y + 20., y + h - 20.),
    );
    match rng.below(6) {
        0 => Shape {
            path: Path::circle(c, rng.quarter(5., 26.)),
            paint: color(rng, 200).into(),
            stroke: None,
        },
        1 => {
            let r = Rect(
                c.0 - 20.,
                c.1 - 12.,
                rng.quarter(16., 60.),
                rng.quarter(10., 36.),
            );
            Shape {
                path: Path::rounded_rect(r, rng.quarter(2., 8.)),
                paint: color(rng, 170).into(),
                stroke: None,
            }
        }
        2 => {
            let n = 3 + rng.below(5) as usize;
            let pts: Vec<Point> = (0..n)
                .map(|_| Point(c.0 + rng.quarter(-28., 28.), c.1 + rng.quarter(-28., 28.)))
                .collect();
            Shape {
                path: Path::polygon(&pts),
                paint: color(rng, 150).into(),
                stroke: None,
            }
        }
        3 => {
            let mut p = Path::new();
            p.move_to(c).cubic_to(
                Point(c.0 + rng.quarter(-40., 40.), c.1 + rng.quarter(-40., 40.)),
                Point(c.0 + rng.quarter(-40., 40.), c.1 + rng.quarter(-40., 40.)),
                Point(c.0 + rng.quarter(-60., 60.), c.1 + rng.quarter(-30., 30.)),
            );
            Shape {
                path: p,
                paint: color(rng, 255).into(),
                stroke: Some(
                    Stroke::new(rng.quarter(1., 4.))
                        .cap(Cap::Round)
                        .join(Join::Round),
                ),
            }
        }
        4 => {
            let r = Rect(
                c.0 - 18.,
                c.1 - 18.,
                rng.quarter(20., 50.),
                rng.quarter(20., 50.),
            );
            Shape {
                path: Path::rect(r),
                paint: Paint::Linear {
                    start: Point(r.0, r.1),
                    end: Point(r.0 + r.2, r.1 + r.3),
                    stops: vec![
                        GradientStop::new(0., color(rng, 220)),
                        GradientStop::new(1., color(rng, 60)),
                    ],
                },
                stroke: None,
            }
        }
        _ => {
            let pts: Vec<Point> = (0..4)
                .map(|_| Point(c.0 + rng.quarter(-50., 50.), c.1 + rng.quarter(-24., 24.)))
                .collect();
            Shape {
                path: Path::polyline(&pts),
                paint: color(rng, 230).into(),
                stroke: Some(Stroke::new(1.5).dash(&[6., 3.], 0.)),
            }
        }
    }
}

/// Seed one stroke as real pen samples along a quadratic curve.
fn seed_stroke(rng: &mut Rng, ink: &mut Ink, id: u64, t0: u64) {
    ink.control(Control::Color(PALETTE[rng.below(4) as usize]));
    let a = Point(rng.quarter(MARGIN, PAGE.0 - MARGIN), rng.quarter(80., 700.));
    let b = Point(a.0 + rng.quarter(-160., 160.), a.1 + rng.quarter(-60., 60.));
    let m = Point(
        (a.0 + b.0) / 2. + rng.quarter(-50., 50.),
        (a.1 + b.1) / 2. + rng.quarter(-50., 50.),
    );
    let n = 20;
    for k in 0..=n {
        let u = k as f64 / n as f64;
        let v = 1. - u;
        let at = Point(
            v * v * a.0 + 2. * u * v * m.0 + u * u * b.0,
            v * v * a.1 + 2. * u * v * m.1 + u * u * b.1,
        );
        let phase = match k {
            0 => PointerPhase::Down,
            k if k == n => PointerPhase::Up,
            _ => PointerPhase::Move,
        };
        let pressure = 0.3 + 0.6 * (rng.below(64) as f64 / 64.);
        let s =
            PointerSample::new(PointerId(id), PointerKind::Pen, phase, at).with_pressure(pressure);
        ink.pointer(
            s,
            Transform::IDENTITY,
            Duration::from_millis(t0 + 8 * k as u64),
        );
    }
}

/// Generate every page from `seed`.
pub fn generate(seed: u64) -> Vec<PageData> {
    let mut rng = Rng::new(seed);
    let figure = Rect(MARGIN, 470., COLUMN, 270.);
    (0..PAGES)
        .map(|i| {
            let title = format!(
                "Chapter {} · {}",
                i + 1,
                paragraph_text(&mut rng, Script::English, 12).trim_end_matches('.')
            );
            let mut paragraphs = Vec::new();
            let mut n = 0;
            while n < PAGE_CHARS {
                let script = Script::pick(&mut rng);
                let target = (PAGE_CHARS - n).clamp(120, 300);
                let text = paragraph_text(&mut rng, script, target);
                n += text.chars().count();
                paragraphs.push(ParaSource { text, script });
            }
            let shapes = (0..SHAPES_PER_PAGE)
                .map(|_| shape(&mut rng, figure))
                .collect();
            let photo = (i % PHOTO_EVERY == 0).then(|| {
                let crop = Rect(rng.quarter(0., 120.), rng.quarter(0., 80.), 360., 240.);
                let dst = Rect(PAGE.0 - MARGIN - 180., 520., 180., 120.);
                (crop, dst)
            });
            let mut ink = Ink::new();
            ink.control(Control::Tool(Tool::Pen));
            for k in 0..STROKES_PER_PAGE {
                seed_stroke(&mut rng, &mut ink, k as u64 + 1, 1000 * k as u64);
            }
            PageData {
                index: i,
                title,
                footer: format!("— {} —", i + 1),
                paragraphs,
                shapes,
                photo,
                ink,
            }
        })
        .collect()
}

/// A page's laid-out text.
pub struct PageLayout {
    pub title: Paragraph,
    pub footer: Paragraph,
    /// Each paragraph and its top.
    pub paragraphs: Vec<(Paragraph, f64)>,
    pub bytes: usize,
}

fn para_bytes(p: &Paragraph) -> usize {
    let glyphs: usize = p
        .lines
        .iter()
        .flat_map(|l| l.runs.iter())
        .map(|r| r.glyphs.len())
        .sum();
    256 + p.graphemes.len() * 64 + glyphs * 32
}

fn lay_out(page: &PageData, measure: &dyn TextMeasure) -> Result<PageLayout, TextError> {
    let one = |text: &str, fonts: &[FontId], size: f64, color: Rgba, dir: Direction| {
        let span = TextSpan {
            range: 0..text.len(),
            style: TextStyle { fonts, size },
            color,
        };
        measure.paragraph(text, &[span], dir, COLUMN)
    };
    let title = one(
        &page.title,
        &bundled::BOLD_FALLBACK,
        20.,
        TITLE,
        Direction::Ltr,
    )?;
    let footer = one(
        &page.footer,
        &bundled::TEXT_FALLBACK,
        9.,
        MUTED,
        Direction::Ltr,
    )?;
    let mut y = MARGIN + title.height + 14.;
    let mut paragraphs = Vec::new();
    for p in &page.paragraphs {
        let laid = one(
            &p.text,
            &bundled::ALL_SCRIPTS,
            11.,
            INK_TEXT,
            p.script.direction(),
        )?;
        let h = laid.height;
        paragraphs.push((laid, y));
        y += h + 8.;
    }
    let bytes = para_bytes(&title)
        + para_bytes(&footer)
        + paragraphs.iter().map(|(p, _)| para_bytes(p)).sum::<usize>();
    Ok(PageLayout {
        title,
        footer,
        paragraphs,
        bytes,
    })
}

/// One page as a View, in page units: what the cache renders and what a
/// direct draw paints.
pub struct PageView<'a> {
    pub page: &'a PageData,
    pub layout: Option<&'a PageLayout>,
    pub photo: &'a Image,
    /// Draw the stroke in progress (false when it is drawn live on top).
    pub open_stroke: bool,
}

impl View for PageView<'_> {
    fn render(&self, p: &mut dyn Painter) {
        p.fill(Rect(0., 0., PAGE.0, PAGE.1), PAPER);
        if self.open_stroke {
            self.page.ink.render_under(p);
        } else {
            for s in self.page.ink.strokes() {
                if s.kind == crate::ink::StrokeKind::Highlighter {
                    draw_stroke(p, s);
                }
            }
        }
        match self.layout {
            Some(l) => {
                l.title.draw(p, Point(MARGIN, MARGIN));
                for (para, top) in &l.paragraphs {
                    para.draw(p, Point(MARGIN, *top));
                }
                l.footer
                    .draw(p, Point((PAGE.0 - l.footer.width) / 2., PAGE.1 - 36.));
            }
            // A layout that failed is shown, not hidden.
            None => p.fill(Rect(MARGIN, MARGIN, COLUMN, 24.), FAULT),
        }
        for s in &self.page.shapes {
            match &s.stroke {
                Some(st) => p.stroke_path(&s.path, st, &s.paint),
                None => p.fill_path(&s.path, &s.paint),
            }
        }
        if let Some((crop, dst)) = self.page.photo {
            p.draw_image(self.photo, crop, dst, 1.);
        }
        if self.open_stroke {
            self.page.ink.render_over(p);
        } else {
            for s in self.page.ink.strokes() {
                if s.kind == crate::ink::StrokeKind::Pen {
                    draw_stroke(p, s);
                }
            }
        }
    }
}

/// The whole pixels well inside `r` (page units, drawn under `t` at
/// `device_scale`), in page units, or `None` if there are none. Four pixels
/// more than the rounding are left out: a page image's last row and column
/// are not opaque, and a squeezed page samples its mipmaps.
fn inner_pixels(r: Rect, t: Transform, device_scale: f64) -> Option<Rect> {
    let k = t.scale * device_scale;
    let span = |at: f64, len: f64, offset: f64| {
        let o = offset * device_scale;
        let (a, b) = ((o + at * k).ceil() + 4., (o + (at + len) * k).floor() - 4.);
        (b > a).then_some(((a - o) / k, (b - a) / k))
    };
    let (x, w) = span(r.0, r.2, t.offset.0)?;
    let (y, h) = span(r.1, r.3, t.offset.1)?;
    Some(Rect(x, y, w, h))
}

/// Run `draw`, whose content lies in `all`, clipped to the parts of `all`
/// outside `hidden`, which something opaque covers later in the frame. A
/// software GPU pays for every pixel filled, seen or not (M10).
fn draw_outside(
    p: &mut dyn Painter,
    all: Rect,
    hidden: Option<Rect>,
    draw: &dyn Fn(&mut dyn Painter),
) {
    let Rect(x0, y0, w, h) = all;
    let (x1, y1) = (x0 + w, y0 + h);
    let cut = hidden.map(|Rect(x, y, w, h)| {
        let (a, b) = (x.max(x0), (x + w).min(x1));
        let (c, d) = (y.max(y0), (y + h).min(y1));
        (a, b, c, d)
    });
    let Some((a, b, c, d)) = cut.filter(|(a, b, c, d)| a < b && c < d) else {
        draw(p);
        return;
    };
    for (l, t, r, b) in [
        (x0, y0, a, y1),
        (b, y0, x1, y1),
        (a, y0, b, c),
        (a, d, b, y1),
    ] {
        if l < r && t < b {
            p.save();
            p.clip(Rect(l, t, r - l, b - t));
            draw(p);
            p.restore();
        }
    }
}

/// `r` grown by `by` on every side.
fn grown(r: Rect, by: f64) -> Rect {
    Rect(r.0 - by, r.1 - by, r.2 + 2. * by, r.3 + 2. * by)
}

/// A curled page from its cached image `im`: the front mesh, the lifted
/// back's soft shadow, paper and the back mesh. `inner` gives the whole
/// pixels inside a rect ([inner_pixels]). Returns the mesh draws.
fn draw_sheet(
    p: &mut dyn Painter,
    im: &Image,
    sheet: &Sheet,
    c: &Curl,
    lift: f64,
    inner: &dyn Fn(Rect) -> Option<Rect>,
) -> u64 {
    let Sheet { front, back, .. } = sheet;
    let mut meshes = 0;
    if !front.is_empty() {
        p.draw_mesh(im, front, 1.);
        meshes += 1;
    }
    if back.is_empty() {
        return meshes;
    }
    // Along an upright fold (every key turn) the back is a rectangle. Its
    // paper and shadow are then plain rects: as paths of many contours,
    // Skia's GPU backend drew each frame's into a multisampled mask of its
    // own and resolved it, the dearest part of a turn frame (M10). The
    // stroke's inner half is under the paper, so a filled round rect shows
    // the same rim, and neither shadow is drawn where the paper hides it.
    if let Some(b) = back.bounds().filter(|_| upright(c)) {
        if lift > 0. {
            let a = 70. * lift;
            let base = Rect(b.0, b.1 + 3. * lift, b.2, b.3);
            let rim = Path::rounded_rect(grown(base, 5. * lift), 5. * lift);
            draw_outside(p, grown(b, 10.), inner(b), &|p| {
                p.fill(base, [0, 0, 0, (0.6 * a).round() as u8]);
                p.fill_path(&rim, &[0, 0, 0, (0.3 * a).round() as u8].into());
            });
        }
        p.fill(b, PAPER);
        p.draw_mesh(im, back, BACK_SHOW);
        return meshes + 1;
    }
    draw_back_paper(p, c, back, lift);
    p.draw_mesh(im, back, BACK_SHOW);
    meshes + 1
}

/// The paper of a slanted fold's lifted `back`, with its soft shadow.
fn draw_back_paper(p: &mut dyn Painter, c: &Curl, back: &Mesh, lift: f64) {
    // A slanted fold's back is one short contour, and the soft shadow below
    // it that contour, offset down, under a wider and fainter one. A blurred
    // layer (as the M7 book draws) cost about 40% of a turn frame on the CPU
    // renderers. The wide one is a filled convex shape, not a stroke: the
    // stroke's inner half is under the paper, and Skia's GPU backend draws
    // convex paths directly but strokes and many-contour paths through
    // page-sized masks rasterized and uploaded every frame (M10).
    let paper = curl::back_contour(c, PAGE);
    if lift > 0. {
        let a = 70. * lift;
        p.save();
        p.transform(Transform {
            offset: Point(0., 3. * lift),
            scale: 1.,
        });
        p.fill_path(&paper, &[0, 0, 0, (0.6 * a).round() as u8].into());
        p.fill_path(
            &curl::grown_hull(&back.positions, 5. * lift),
            &[0, 0, 0, (0.3 * a).round() as u8].into(),
        );
        p.restore();
    }
    p.fill_path(&paper, &PAPER.into());
}

/// The fold runs straight up the page: every piece of the sheet is a
/// rectangle of the page's full height.
fn upright(c: &Curl) -> bool {
    c.normal.1 == 0.
}

/// The meshes of a page curled by `c`, for its cached image `im`.
fn sheet_of(im: &Image, c: &Curl) -> Sheet {
    curl::sheet(c, PAGE, im.size().0 / PAGE.0)
}

/// What an upright sheet covers, front and back together: they meet at the
/// silhouette. `None` for a slanted fold, whose sheet is no rectangle.
fn covered(sheet: &Sheet, c: &Curl) -> Option<Rect> {
    if !upright(c) {
        return None;
    }
    match (sheet.front.bounds(), sheet.back.bounds()) {
        (Some(a), Some(b)) => {
            let x = a.0.min(b.0);
            let right = (a.0 + a.2).max(b.0 + b.2);
            Some(Rect(x, a.1, right - x, a.3))
        }
        (a, b) => a.or(b),
    }
}

/// The back of a page lying turned on the left: paper with the page's
/// cached image `im` showing through, mirrored.
fn draw_back(p: &mut dyn Painter, im: &Image) {
    p.fill(Rect(-PAGE.0, 0., PAGE.0, PAGE.1), PAPER);
    p.save();
    p.concat(Affine::scale(-1., 1.));
    p.draw_image(im, im.bounds(), Rect(0., 0., PAGE.0, PAGE.1), BACK_SHOW);
    p.restore();
}

/// Draw one ink stroke as [Ink] does (raw path).
fn draw_stroke(p: &mut dyn Painter, s: &InkStroke) {
    let path = s.path(false);
    let uniform = s.kind == crate::ink::StrokeKind::Highlighter
        || s.points.iter().all(|q| q.pressure.is_none());
    if uniform || path.len() == 1 {
        p.polyline(&path, s.segment_width(0), s.color);
    } else {
        for (i, w) in path.windows(2).enumerate() {
            p.polyline(w, s.segment_width(i), s.color);
        }
    }
}

/// A cached page image.
struct Cached {
    image: Image,
    /// Pixels per page unit it was rendered at.
    scale: f64,
    version: u64,
}

fn page_bytes(scale: f64) -> usize {
    let w = (PAGE.0 * scale).ceil() as usize;
    let h = (PAGE.1 * scale).ceil() as usize;
    w * h * 4
}

/// Bytes of a page image's pixels.
fn image_bytes(im: &Image) -> usize {
    let (w, h) = im.pixel_size();
    w as usize * h as usize * 4
}

/// Where a turned page rests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rest {
    Flat,
    Turned,
}

struct Turn {
    page: usize,
    grab: Point,
    from: Rest,
    pointer: Track<Point>,
    contact: Option<PointerId>,
    to: Option<Rest>,
}

impl Turn {
    fn rest(&self, r: Rest) -> Point {
        match r {
            Rest::Flat => self.grab,
            Rest::Turned => mirror(self.grab),
        }
    }
    fn curl(&self) -> Option<Curl> {
        curl_for(self.grab, self.pointer.value())
    }
    fn lift(&self) -> f64 {
        let p = self.pointer.value();
        let d = |a: Point, b: Point| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
        (d(p, self.grab).min(d(p, mirror(self.grab))) / crate::book::FLATTEN).clamp(0., 1.)
    }
}

fn settle(t: &mut Turn, to: Rest, now: Duration) {
    let target = t.rest(to);
    t.to = Some(to);
    let p = t.pointer.value();
    let dist = ((target.0 - p.0).powi(2) + (target.1 - p.1).powi(2)).sqrt();
    t.pointer.cancel_all(now);
    if dist <= 0. {
        t.pointer.set(target, now);
        return;
    }
    let secs = (dist / SETTLE_SPEED).clamp(SETTLE_MIN, SETTLE_MAX);
    t.pointer
        .animate_to(target, now, Duration::from_secs_f64(secs), Easing::Ease);
}

/// One M2 spark: position and opacity on their own tracks.
struct Spark {
    at: Track<Point>,
    alpha: Track<f64>,
    color: Rgba,
    radius: f64,
}

/// What the document has done, for the perf check.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct DocStats {
    pub pages: usize,
    pub chars: usize,
    pub vector_objects: usize,
    pub seeded_strokes: usize,
    pub strokes: usize,
    pub images: usize,
    pub layouts: u64,
    pub layout_cache: CacheStats,
    pub page_cache: CacheStats,
    /// Page renders into the cache, and prefetches among them.
    pub renders: u64,
    pub prefetches: u64,
    /// Pages painted from a current cache, from a cache at another scale
    /// (zoom in flight), directly, and through the curl mesh.
    pub cached_draws: u64,
    pub stale_draws: u64,
    pub direct_draws: u64,
    pub mesh_draws: u64,
    /// Pages painted by the last render, and the most in one render.
    pub painted_last: usize,
    pub painted_max: usize,
    /// Committed strokes added through the pointer.
    pub annotations: u64,
    pub turns_completed: u64,
    pub turns_cancelled: u64,
    pub sparks_started: u64,
    pub purges: u64,
    pub layout_errors: u64,
}

/// The document view (view units; the host sets the view rectangle).
pub struct DocView {
    pages: Vec<PageData>,
    versions: Vec<u64>,
    measure: Rc<dyn TextMeasure>,
    photo: Image,
    layouts: RefCell<ByteCache<usize, Rc<PageLayout>>>,
    layout_runs: Cell<u64>,
    layout_errors: Cell<u64>,
    cache: ByteCache<usize, Cached>,
    spare: Vec<Image>,
    view: Rect,
    viewport: Viewport,
    /// True until a zoom: resizing keeps the page width fitted.
    fit: bool,
    spread: bool,
    current: usize,
    turn: Option<Turn>,
    velocity: VelocityTracker,
    inking: Option<(PointerId, usize)>,
    drag: Option<(PointerId, Point)>,
    sparks: Vec<Spark>,
    seeded: usize,
    renders: u64,
    prefetches: u64,
    cached_draws: Cell<u64>,
    stale_draws: Cell<u64>,
    direct_draws: Cell<u64>,
    mesh_draws: Cell<u64>,
    painted_last: Cell<usize>,
    painted_max: Cell<usize>,
    /// Pages the last render painted, and pages laid out since the last
    /// [DocView::take_laid_out] (the culling evidence).
    painted: RefCell<Vec<usize>>,
    laid_out: RefCell<Vec<usize>>,
    /// The last pinch sample's time plus [PINCH_REST].
    pinch_until: Option<Duration>,
    annotations: u64,
    turns_completed: u64,
    turns_cancelled: u64,
    sparks_started: u64,
    purges: u64,
    /// Pixels per view unit of the last refresh.
    device_scale: f64,
    now: Duration,
}

fn handled() -> Reply {
    Reply {
        handled: true,
        redraw: true,
        ..Reply::default()
    }
}

fn moving() -> Reply {
    Reply {
        handled: true,
        redraw: true,
        next_frame: true,
        ..Reply::default()
    }
}

fn page_top(i: usize) -> f64 {
    i as f64 * (PAGE.1 + GAP)
}

/// Height of the whole scroll, page units.
pub fn doc_height() -> f64 {
    page_top(PAGES) - GAP
}

impl DocView {
    pub fn new(measure: Rc<dyn TextMeasure>, photo: Image, view: Rect) -> Self {
        let pages = generate(SEED);
        let seeded = pages.iter().map(|p| p.ink.strokes().len()).sum();
        let mut d = Self {
            versions: vec![0; pages.len()],
            pages,
            measure,
            photo,
            layouts: RefCell::new(ByteCache::new(LAYOUT_BUDGET)),
            layout_runs: Cell::new(0),
            layout_errors: Cell::new(0),
            cache: ByteCache::new(PAGE_BUDGET),
            spare: Vec::new(),
            view,
            viewport: Viewport::new(Transform::IDENTITY),
            fit: true,
            spread: false,
            current: 0,
            turn: None,
            velocity: VelocityTracker::new(),
            inking: None,
            drag: None,
            sparks: Vec::new(),
            seeded,
            renders: 0,
            prefetches: 0,
            cached_draws: Cell::new(0),
            stale_draws: Cell::new(0),
            direct_draws: Cell::new(0),
            mesh_draws: Cell::new(0),
            painted_last: Cell::new(0),
            painted_max: Cell::new(0),
            painted: RefCell::new(Vec::new()),
            laid_out: RefCell::new(Vec::new()),
            pinch_until: None,
            annotations: 0,
            turns_completed: 0,
            turns_cancelled: 0,
            sparks_started: 0,
            purges: 0,
            device_scale: 1.,
            now: Duration::ZERO,
        };
        d.fit_width(0., Duration::ZERO);
        d
    }

    pub fn pages(&self) -> &[PageData] {
        &self.pages
    }

    pub fn view(&self) -> Rect {
        self.view
    }

    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    pub fn spread(&self) -> bool {
        self.spread
    }

    /// The right-hand page of the spread.
    pub fn current(&self) -> usize {
        self.current
    }

    pub fn turning(&self) -> bool {
        self.turn.is_some()
    }

    pub fn stats(&self) -> DocStats {
        DocStats {
            pages: self.pages.len(),
            chars: self.pages.iter().map(PageData::chars).sum(),
            vector_objects: self.pages.iter().map(|p| p.shapes.len()).sum(),
            seeded_strokes: self.seeded,
            strokes: self.pages.iter().map(|p| p.ink.strokes().len()).sum(),
            images: self.pages.iter().filter(|p| p.photo.is_some()).count(),
            layouts: self.layout_runs.get(),
            layout_cache: self.layouts.borrow().stats(),
            page_cache: self.cache.stats(),
            renders: self.renders,
            prefetches: self.prefetches,
            cached_draws: self.cached_draws.get(),
            stale_draws: self.stale_draws.get(),
            direct_draws: self.direct_draws.get(),
            mesh_draws: self.mesh_draws.get(),
            painted_last: self.painted_last.get(),
            painted_max: self.painted_max.get(),
            annotations: self.annotations,
            turns_completed: self.turns_completed,
            turns_cancelled: self.turns_cancelled,
            sparks_started: self.sparks_started,
            purges: self.purges,
            layout_errors: self.layout_errors.get(),
        }
    }

    /// Page renders and mesh draws so far (cheap: no document walk), for
    /// attributing a slow frame.
    pub fn work_counts(&self) -> (u64, u64) {
        (self.renders, self.mesh_draws.get())
    }

    /// The scroll's page-to-view transform now.
    pub fn transform(&self) -> Transform {
        self.viewport.transform()
    }

    /// The spread's page-to-view transform (spine at page x = 0).
    pub fn spread_transform(&self) -> Transform {
        let Rect(x, y, w, h) = self.view;
        let k = ((w - 48.) / (2. * PAGE.0))
            .min((h - 48.) / PAGE.1)
            .max(0.05);
        Transform {
            offset: Point(x + w / 2., y + (h - PAGE.1 * k) / 2.),
            scale: k,
        }
    }

    fn page_transform(&self, i: usize) -> Transform {
        let t = self.transform();
        Transform {
            offset: Point(t.offset.0, t.offset.1 + page_top(i) * t.scale),
            scale: t.scale,
        }
    }

    /// Pages meeting the visible region, in order.
    pub fn visible_pages(&self) -> std::ops::Range<usize> {
        if self.spread {
            let (a, b) = self.spread_pages();
            return a..b;
        }
        let r = self.viewport.visible(self.view);
        let step = PAGE.1 + GAP;
        let first = ((r.1 / step).floor().max(0.) as usize).min(PAGES);
        let mut last = first;
        while last < PAGES && page_top(last) < r.1 + r.3 {
            last += 1;
        }
        let first = (first..last)
            .find(|&i| page_top(i) + PAGE.1 > r.1)
            .unwrap_or(last);
        if r.0 + r.2 <= 0. || r.0 >= PAGE.0 {
            return first..first;
        }
        first..last
    }

    /// Pages the spread shows or may show during the current turn.
    fn spread_pages(&self) -> (usize, usize) {
        let c = self.current;
        let lo = match &self.turn {
            Some(t) if t.page < c => t.page.saturating_sub(1),
            _ => c.saturating_sub(1),
        };
        let hi = match &self.turn {
            Some(t) if t.page == c => (c + 2).min(PAGES),
            _ => (c + 1).min(PAGES),
        };
        (lo, hi)
    }

    /// Pages laid out since the last call (drains the log).
    pub fn take_laid_out(&self) -> Vec<usize> {
        std::mem::take(&mut self.laid_out.borrow_mut())
    }

    /// Pages the last render painted, in paint order.
    pub fn painted_pages(&self) -> Vec<usize> {
        self.painted.borrow().clone()
    }

    /// True when the view is at rest for caching: no viewport animation
    /// and no pinch in progress.
    pub fn at_rest(&self) -> bool {
        self.viewport.is_settled() && self.pinch_until.is_none()
    }

    /// True when only images at the wanted scale will do. The spread's
    /// scale does not follow the viewport, so a scroll or zoom still
    /// running under it is no reason to keep images of another scale.
    fn scale_settled(&self) -> bool {
        self.spread || self.at_rest()
    }

    /// The page nearest the top of the view (the scroll's position).
    pub fn top_page(&self) -> usize {
        let r = self.viewport.visible(self.view);
        (((r.1 + PAGE.1 / 2.) / (PAGE.1 + GAP)).floor().max(0.) as usize).min(PAGES - 1)
    }

    fn layout(&self, i: usize) -> Option<Rc<PageLayout>> {
        if let Some(l) = self.layouts.borrow_mut().get(&i) {
            return Some(l.clone());
        }
        self.layout_runs.set(self.layout_runs.get() + 1);
        self.laid_out.borrow_mut().push(i);
        match lay_out(&self.pages[i], self.measure.as_ref()) {
            Ok(l) => {
                let l = Rc::new(l);
                let bytes = l.bytes;
                let _ = self.layouts.borrow_mut().insert(i, l.clone(), bytes);
                Some(l)
            }
            Err(_) => {
                self.layout_errors.set(self.layout_errors.get() + 1);
                None
            }
        }
    }

    fn render_page(&self, p: &mut dyn Painter, i: usize, open_stroke: bool) {
        let layout = self.layout(i);
        PageView {
            page: &self.pages[i],
            layout: layout.as_deref(),
            photo: &self.photo,
            open_stroke,
        }
        .render(p);
    }

    /// A page as a View owning what it needs, for offscreen rendering.
    fn page_view(&self, i: usize) -> OwnedPage<'_> {
        OwnedPage {
            doc: self,
            index: i,
        }
    }

    /// Pixels per page unit the visible pages want at `device_scale`.
    fn wanted_scale(&self, device_scale: f64) -> f64 {
        let s = if self.spread {
            self.spread_transform().scale
        } else {
            self.viewport.transform().scale
        };
        s * device_scale
    }

    /// Bring the visible pages' caches up to date for a draw at
    /// `device_scale` pixels per view unit (see the module notes).
    pub fn refresh(
        &mut self,
        offscreen: &mut dyn Offscreen,
        device_scale: f64,
    ) -> Result<(), OffscreenError> {
        self.device_scale = device_scale;
        let scale = self.wanted_scale(device_scale);
        if page_bytes(scale) > PAGE_CAP {
            return Ok(());
        }
        let settled = self.scale_settled();
        let visible = self.visible_pages();
        if settled {
            self.drop_other_scales(scale);
        }
        // Mark every visible image as used before rendering any, or a page
        // scrolling in could push out one that is still visible.
        for i in visible.clone() {
            let current = match self.cache.peek(&i) {
                Some(c) => c.version == self.versions[i] && (c.scale == scale || !settled),
                None => false,
            };
            if !current {
                if let Some(old) = self.cache.remove(&i) {
                    self.spare.push(old.image);
                }
            }
            self.cache.get(&i);
        }
        let mut missed = false;
        for i in visible.clone() {
            if !self.cache.contains(&i) {
                self.render_into_cache(offscreen, i, scale)?;
                missed = true;
            }
        }
        if !missed && settled {
            // Prefetch one neighbour: below the view, else above. Each is
            // wanted only if it fits beside the visible pages and the
            // neighbours before it: one that does not would push out an
            // image the next refresh has to render again.
            let next = [visible.end, visible.start.wrapping_sub(1)]
                .into_iter()
                .filter(|&i| i < PAGES)
                .zip(visible.len() + 1..)
                .filter(|&(_, images)| images * page_bytes(scale) <= PAGE_BUDGET)
                .map(|(i, _)| i)
                .find(|&i| {
                    !self
                        .cache
                        .peek(&i)
                        .is_some_and(|c| c.version == self.versions[i] && c.scale == scale)
                });
            if let Some(i) = next {
                if let Some(old) = self.cache.remove(&i) {
                    self.spare.push(old.image);
                }
                self.render_into_cache(offscreen, i, scale)?;
                self.prefetches += 1;
            }
        }
        Ok(())
    }

    /// At rest, a page image at another scale is not drawn: its page is
    /// rendered anew before it is shown. Free them all before the first
    /// image of the new size is made, so that image can use the memory they
    /// held instead of growing the heap beside them. The price: if their
    /// scale comes back (leaving the spread, undoing a resize) or a pinch
    /// out could have drawn them scaled, their pages are rendered again.
    /// One of the new pixel size stays, to be recycled.
    fn drop_other_scales(&mut self, scale: f64) {
        for i in self.cache.keys_by_age() {
            if self.cache.peek(&i).is_some_and(|c| c.scale != scale) {
                self.spare.extend(self.cache.remove(&i).map(|c| c.image));
            }
        }
        self.spare.retain(|im| image_bytes(im) == page_bytes(scale));
        self.spare.truncate(1);
    }

    fn render_into_cache(
        &mut self,
        offscreen: &mut dyn Offscreen,
        i: usize,
        scale: f64,
    ) -> Result<(), OffscreenError> {
        let bytes = page_bytes(scale);
        // Make room first: the images this page pushes out go before its
        // own is made, so the budget also bounds the render in progress.
        let out = self.cache.set_budget(PAGE_BUDGET.saturating_sub(bytes));
        self.cache.set_budget(PAGE_BUDGET);
        self.spare.extend(out.into_iter().map(|c| c.image));
        // An evicted or replaced image is recycled as this render's surface
        // when the pixel size matches; the others are freed now.
        let recycle = self
            .spare
            .iter()
            .position(|im| image_bytes(im) == bytes)
            .map(|k| self.spare.swap_remove(k));
        self.spare.clear();
        let image = offscreen.render(&self.page_view(i), PAGE.0, PAGE.1, scale, recycle)?;
        self.renders += 1;
        let version = self.versions[i];
        match self.cache.insert(
            i,
            Cached {
                image,
                scale,
                version,
            },
            bytes,
        ) {
            Ok(out) => drop(out),
            Err(c) => drop(c),
        }
        Ok(())
    }

    /// Drop every cached page image (resource loss, memory warning). The
    /// document and its annotations are untouched; the next refresh
    /// rebuilds what is visible. Returns the number of images dropped.
    pub fn purge(&mut self) -> usize {
        self.spare.clear();
        self.purges += 1;
        self.cache.clear().len()
    }

    /// Drop the cached layouts too (a memory warning).
    pub fn purge_layouts(&mut self) -> usize {
        self.layouts.borrow_mut().clear().len()
    }

    /// Draw, once, every kind of operation the document's frames use that
    /// a page-cache draw at rest does not: cached pages scaled up and down
    /// (a zoom in progress), a turned page's back, a lifted curl with its
    /// cast shadow and sheet. Nothing here changes the document; the host
    /// clears and draws a real frame over it. A GPU host calls this after
    /// creating a context, so the first use of these draws (shader
    /// programs, textures) lands in that frame and not in the first frame
    /// of a pinch or a page drag. The web suite counts the cost in its
    /// recovery frame, which is reported but not budgeted.
    pub fn warm_up(&self, p: &mut dyn Painter) {
        // A cached page image if one is visible: programs are keyed by the
        // image's format, so the photo alone compiles the wrong ones.
        let im = self
            .visible_pages()
            .find_map(|i| self.cache.peek(&i))
            .map_or(&self.photo, |c| &c.image);
        // The scroll's own frame as a pinch or a zoom out draws it: page
        // shadows, cached pages and the thumb at a fractional scale.
        let counters = [
            &self.cached_draws,
            &self.stale_draws,
            &self.direct_draws,
            &self.mesh_draws,
        ];
        let saved = counters.map(Cell::get);
        let painted = (self.painted_last.get(), self.painted_max.get());
        for k in [1.06, 0.5] {
            p.save();
            p.transform(Transform {
                offset: Point(0., 0.),
                scale: k,
            });
            self.render_scroll(p);
            p.restore();
        }
        self.render_spread(p);
        for (c, v) in counters.into_iter().zip(saved) {
            c.set(v);
        }
        self.painted_last.set(painted.0);
        self.painted_max.set(painted.1);
        p.save();
        p.transform(self.spread_transform());
        draw_back(p, im);
        let grab = Point(PAGE.0 - 20., PAGE.1 * 0.6);
        for to in [
            Point(PAGE.0 * 0.3, PAGE.1 * 0.55),
            Point(-PAGE.0 * 0.4, PAGE.1 * 0.5),
            // An upright fold, as the keys turn a page.
            Point(-PAGE.0 * 0.4, grab.1),
        ] {
            if let Some(c) = curl_for(grab, to) {
                self.draw_cast_shadow(p, &c, 0.5);
                let inner = |r| self.inner_pixels(r);
                draw_sheet(p, im, &sheet_of(im, &c), &c, 0.5, &inner);
            }
        }
        p.restore();
    }

    /// The host's drawing area changed (resize). A fitted document keeps
    /// the page width filling the view and the page at the top in place.
    pub fn set_view(&mut self, view: Rect) {
        if view == self.view {
            return;
        }
        let top = self.viewport.visible(self.view).1;
        self.view = view;
        if self.fit {
            self.fit_width(top, self.now);
        } else {
            self.clamp(self.now, true);
        }
    }

    fn fit_width(&mut self, top: f64, now: Duration) {
        let s = ((self.view.2 - 32.) / PAGE.0).clamp(MIN_SCALE, MAX_SCALE);
        let t = Transform {
            offset: Point(
                self.view.0 + (self.view.2 - PAGE.0 * s) / 2.,
                self.view.1 - top * s,
            ),
            scale: s,
        };
        self.viewport.stop(now);
        self.viewport.set(t, now);
        self.clamp(now, true);
    }

    /// The transform kept inside the document's bounds.
    fn clamped(&self, t: Transform) -> Transform {
        let Rect(vx, vy, vw, vh) = self.view;
        let m = 16.;
        let w = PAGE.0 * t.scale;
        let x = if w + 2. * m <= vw {
            vx + (vw - w) / 2.
        } else {
            t.offset.0.min(vx + m).max(vx + vw - m - w)
        };
        let h = doc_height() * t.scale;
        let y = if h + 2. * m <= vh {
            vy + m
        } else {
            t.offset.1.min(vy + m).max(vy + vh - m - h)
        };
        Transform {
            offset: Point(x, y),
            scale: t.scale,
        }
    }

    /// Clamp when at rest (or `now_too`, immediately).
    fn clamp(&mut self, now: Duration, now_too: bool) {
        if !(now_too || self.viewport.is_settled()) {
            return;
        }
        let t = self.viewport.transform();
        let c = self.clamped(t);
        if c != t {
            self.viewport.stop(now);
            self.viewport.set(c, now);
        }
    }

    fn zoom(&mut self, anchor: Point, factor: f64, now: Duration, eased: bool) -> Reply {
        let s = self.viewport.target().scale;
        let f = (s * factor).clamp(MIN_SCALE, MAX_SCALE) / s;
        if (f - 1.).abs() < 1e-12 {
            return handled();
        }
        self.fit = false;
        if eased {
            self.viewport
                .zoom_easy(f, anchor, now, EASE, Easing::EaseOut);
            moving()
        } else {
            self.viewport.zoom_by(f, anchor, now);
            self.clamp(now, false);
            self.pinch_until = Some(now + PINCH_REST);
            moving()
        }
    }

    fn scroll(&mut self, delta: Point, now: Duration, eased: bool) -> Reply {
        if eased {
            self.viewport.scroll_easy(delta, now, EASE, Easing::EaseOut);
            moving()
        } else {
            self.viewport.scroll_by(delta, now);
            self.clamp(now, true);
            handled()
        }
    }

    fn center(&self) -> Point {
        Point(
            self.view.0 + self.view.2 / 2.,
            self.view.1 + self.view.3 / 2.,
        )
    }

    /// Scroll to put page `i` at the top.
    pub fn go_to(&mut self, i: usize, now: Duration) -> Reply {
        let t = self.viewport.transform();
        let target = self.clamped(Transform {
            offset: Point(
                t.offset.0,
                self.view.1 + 16. - page_top(i.min(PAGES - 1)) * t.scale,
            ),
            scale: t.scale,
        });
        self.viewport.animate_to(target, now, EASE, Easing::EaseOut);
        moving()
    }

    /// Switch between the scroll and the spread.
    pub fn toggle_spread(&mut self, now: Duration) -> Reply {
        self.cancel_contacts(now);
        if self.spread {
            self.spread = false;
            self.turn = None;
            let c = self.current;
            self.viewport.stop(now);
            let t = self.viewport.transform();
            let target = self.clamped(Transform {
                offset: Point(t.offset.0, self.view.1 + 16. - page_top(c) * t.scale),
                scale: t.scale,
            });
            self.viewport.set(target, now);
        } else {
            self.spread = true;
            self.current = self.top_page();
        }
        handled()
    }

    fn cancel_contacts(&mut self, now: Duration) {
        if let Some((id, i)) = self.inking.take() {
            let at = Point(0., 0.);
            let s = PointerSample::new(id, PointerKind::Mouse, PointerPhase::Cancel, at);
            self.pages[i].ink.pointer(s, Transform::IDENTITY, now);
        }
        self.drag = None;
    }

    /// Start an M2 burst: [SPARKS] markers on their own tracks with
    /// different durations and easings, finite, so the view goes idle.
    pub fn sparks(&mut self, now: Duration) -> Reply {
        let mut rng = Rng::new(SEED ^ self.sparks_started);
        let Rect(x, y, w, h) = self.view;
        let easings = [
            Easing::Ease,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseInOut,
            Easing::Linear,
            Easing::CubicBezier(0.3, 1.4, 0.6, 1.),
        ];
        for k in 0..SPARKS {
            let from = Point(x + w * (k as f64 + 0.5) / SPARKS as f64, y + h - 24.);
            let to = Point(
                x + w * (rng.below(1000) as f64 / 1000.),
                y + h * (0.1 + 0.6 * rng.below(1000) as f64 / 1000.),
            );
            let dur = Duration::from_millis(500 + rng.below(700));
            let mut at = Track::new(from);
            at.animate_to(to, now, dur, easings[k % easings.len()]);
            let mut alpha = Track::new(1.);
            alpha.animate_to(0., now, dur, Easing::EaseIn);
            self.sparks.push(Spark {
                at,
                alpha,
                color: color(&mut rng, 255),
                radius: 4. + rng.below(6) as f64,
            });
        }
        self.sparks_started += 1;
        moving()
    }

    /// Turn forward or back, as a flick from the edge's middle.
    pub fn flip(&mut self, forward: bool, now: Duration) -> Reply {
        if !self.spread || self.turn.is_some() {
            return handled();
        }
        let grab = Point(PAGE.0, PAGE.1 * 0.62);
        let c = self.current;
        let (page, from, to) = if forward && c + 1 < PAGES {
            (c, Rest::Flat, Rest::Turned)
        } else if !forward && c > 0 {
            (c - 1, Rest::Turned, Rest::Flat)
        } else {
            return handled();
        };
        let mut t = Turn {
            page,
            grab,
            from,
            pointer: Track::new(match from {
                Rest::Flat => grab,
                Rest::Turned => mirror(grab),
            }),
            contact: None,
            to: None,
        };
        settle(&mut t, to, now);
        self.turn = Some(t);
        moving()
    }

    /// True while anything animates and the view wants frames.
    pub fn animating(&self) -> bool {
        !self.viewport.is_settled()
            || self.pinch_until.is_some()
            || self.turn.as_ref().is_some_and(|t| t.contact.is_none())
            || !self.sparks.is_empty()
    }

    fn frame_inner(&mut self, now: Duration) -> Reply {
        self.now = self.now.max(now);
        let was = self.animating();
        self.viewport.advance(now);
        self.clamp(now, false);
        if self.pinch_until.is_some_and(|t| now >= t) {
            // The pinch came to rest: the next refresh renders the final scale.
            self.pinch_until = None;
        }
        if let Some(t) = self.turn.as_mut().filter(|t| t.contact.is_none()) {
            t.pointer.advance(now);
            if t.pointer.is_settled() {
                if let Some(landed) = t.to {
                    let (page, from) = (t.page, t.from);
                    self.turn = None;
                    if landed == from {
                        self.turns_cancelled += 1;
                    } else {
                        self.turns_completed += 1;
                        self.current = match landed {
                            Rest::Turned => page + 1,
                            Rest::Flat => page,
                        };
                    }
                }
            }
        }
        for s in &mut self.sparks {
            s.at.advance(now);
            s.alpha.advance(now);
        }
        self.sparks
            .retain(|s| !(s.at.is_settled() && s.alpha.is_settled()));
        Reply {
            handled: true,
            redraw: was,
            next_frame: self.animating(),
            ..Reply::default()
        }
    }

    fn key_inner(&mut self, key: &str, now: Duration) -> Reply {
        let page_step = self.view.3 - 48.;
        match key {
            "b" | "B" => self.toggle_spread(now),
            "p" | "P" => self.sparks(now),
            _ if self.spread => match key {
                "q" | "Q" | "ArrowRight" | "PageDown" | " " => self.flip(true, now),
                "a" | "A" | "ArrowLeft" | "PageUp" => self.flip(false, now),
                _ => Reply {
                    handled: true,
                    ..Reply::default()
                },
            },
            "ArrowDown" => self.scroll(Point(0., 48.), now, true),
            "ArrowUp" => self.scroll(Point(0., -48.), now, true),
            "PageDown" | " " => self.scroll(Point(0., page_step), now, true),
            "PageUp" => self.scroll(Point(0., -page_step), now, true),
            "Home" => self.go_to(0, now),
            "End" => self.go_to(PAGES - 1, now),
            "+" | "=" => self.zoom(self.center(), 1.25, now, true),
            "-" => self.zoom(self.center(), 0.8, now, true),
            "0" => {
                self.fit = true;
                let top = self.viewport.visible(self.view).1;
                self.fit_width(top, now);
                handled()
            }
            _ => Reply {
                handled: true,
                ..Reply::default()
            },
        }
    }

    fn pointer_inner(&mut self, s: PointerSample, now: Duration) -> Reply {
        if self.spread {
            return self.spread_pointer(s, now);
        }
        match s.phase {
            PointerPhase::Down => {
                if self.inking.is_some() || self.drag.is_some() {
                    return handled();
                }
                // A contact catches a running fling where it is shown.
                self.viewport.stop(now);
                let d = self.transform().to_page(s.at);
                let i = (d.1 / (PAGE.1 + GAP)).floor();
                let on_page = i >= 0.
                    && (i as usize) < PAGES
                    && Rect(0., page_top(i as usize), PAGE.0, PAGE.1).contains(d);
                if on_page {
                    let i = i as usize;
                    let t = self.page_transform(i);
                    let r = self.pages[i].ink.pointer(s, t, now);
                    if r.handled {
                        self.inking = Some((s.id, i));
                        return Reply { capture: true, ..r };
                    }
                }
                // Touch that does not ink (palm rule after a pen) pans.
                self.drag = Some((s.id, s.at));
                self.velocity.reset();
                self.velocity.push(s.at, now);
                Reply {
                    capture: true,
                    ..handled()
                }
            }
            _ => {
                if let Some((_, i)) = self.inking.filter(|(id, _)| *id == s.id) {
                    let t = self.page_transform(i);
                    let r = self.pages[i].ink.pointer(s, t, now);
                    if matches!(s.phase, PointerPhase::Up | PointerPhase::Cancel) {
                        self.inking = None;
                        self.versions[i] += 1;
                        if s.phase == PointerPhase::Up {
                            self.annotations += 1;
                        }
                    }
                    return r;
                }
                let Some((id, last)) = self.drag else {
                    return Reply::default();
                };
                if id != s.id {
                    return Reply::default();
                }
                self.velocity.push(s.at, now);
                let delta = Point(s.at.0 - last.0, s.at.1 - last.1);
                self.viewport.pan_by(delta, now);
                self.clamp(now, true);
                self.drag = Some((id, s.at));
                match s.phase {
                    PointerPhase::Up => {
                        self.drag = None;
                        let v = self.velocity.velocity();
                        if self
                            .viewport
                            .fling(v, FLING_RATE, FLING_REST, now)
                            .is_some()
                        {
                            return moving();
                        }
                        handled()
                    }
                    PointerPhase::Cancel => {
                        self.drag = None;
                        handled()
                    }
                    _ => handled(),
                }
            }
        }
    }

    fn spread_pointer(&mut self, s: PointerSample, now: Duration) -> Reply {
        let st = self.spread_transform();
        let q = st.to_page(s.at);
        let c = self.current;
        let clamp_q = |grab: Point, p: Point| {
            Point(
                p.0.clamp(-grab.0, grab.0),
                p.1.clamp(grab.1 - PAGE.1 / 2., grab.1 + PAGE.1 / 2.),
            )
        };
        match s.phase {
            PointerPhase::Down => {
                if self.turn.is_some() || self.inking.is_some() {
                    return handled();
                }
                let on_right = Rect(0., 0., PAGE.0, PAGE.1).contains(q);
                let on_left = Rect(-PAGE.0, 0., PAGE.0, PAGE.1).contains(q);
                let start = if on_right && q.0 >= PAGE.0 - EDGE && c + 1 < PAGES {
                    Some((c, q, Rest::Flat))
                } else if on_left && q.0 <= -PAGE.0 + EDGE && c > 0 {
                    Some((c - 1, mirror(q), Rest::Turned))
                } else {
                    None
                };
                if let Some((page, grab, from)) = start {
                    self.turn = Some(Turn {
                        page,
                        grab,
                        from,
                        pointer: Track::new(q),
                        contact: Some(s.id),
                        to: None,
                    });
                    self.velocity.reset();
                    self.velocity.push(q, now);
                    return Reply {
                        capture: true,
                        ..handled()
                    };
                }
                if on_right {
                    let r = self.pages[c].ink.pointer(s, st, now);
                    if r.handled {
                        self.inking = Some((s.id, c));
                        return Reply { capture: true, ..r };
                    }
                }
                Reply::default()
            }
            phase => {
                if let Some((_, i)) = self.inking.filter(|(id, _)| *id == s.id) {
                    let r = self.pages[i].ink.pointer(s, st, now);
                    if matches!(phase, PointerPhase::Up | PointerPhase::Cancel) {
                        self.inking = None;
                        self.versions[i] += 1;
                        if phase == PointerPhase::Up {
                            self.annotations += 1;
                        }
                    }
                    return r;
                }
                let Some(t) = self.turn.as_mut().filter(|t| t.contact == Some(s.id)) else {
                    return Reply::default();
                };
                self.velocity.push(q, now);
                t.pointer.set(clamp_q(t.grab, q), now);
                match phase {
                    PointerPhase::Up | PointerPhase::Cancel => {
                        t.contact = None;
                        let v = self.velocity.velocity();
                        let p = t.pointer.value();
                        let to = if phase == PointerPhase::Cancel {
                            t.from
                        } else if v.0 < -FLICK {
                            Rest::Turned
                        } else if v.0 > FLICK {
                            Rest::Flat
                        } else if p.0 < 0. {
                            Rest::Turned
                        } else {
                            Rest::Flat
                        };
                        settle(t, to, now);
                        moving()
                    }
                    _ => handled(),
                }
            }
        }
    }

    fn cached(&self, i: usize) -> Option<&Cached> {
        let settled = self.scale_settled();
        let want = self.wanted_scale(self.device_scale);
        self.cache
            .peek(&i)
            .filter(|c| c.version == self.versions[i] && (c.scale == want || !settled))
    }

    /// One page at page origin, from its cache (only outside `hidden`) or
    /// directly.
    fn draw_page(&self, p: &mut dyn Painter, i: usize, hidden: Option<Rect>) {
        let r = Rect(0., 0., PAGE.0, PAGE.1);
        let live = self.inking.is_some_and(|(_, k)| k == i);
        match self.cached(i) {
            Some(c) => {
                draw_outside(p, grown(r, 8.), hidden, &|p| {
                    p.draw_image(&c.image, c.image.bounds(), r, 1.);
                });
                if c.scale != self.wanted_scale(self.device_scale) {
                    self.stale_draws.set(self.stale_draws.get() + 1);
                } else {
                    self.cached_draws.set(self.cached_draws.get() + 1);
                }
                if live {
                    if let Some(s) = self.pages[i].ink.open_stroke() {
                        draw_stroke(p, s);
                    }
                }
            }
            None => {
                p.save();
                p.clip(r);
                self.render_page(p, i, true);
                p.restore();
                self.direct_draws.set(self.direct_draws.get() + 1);
            }
        }
    }

    fn render_scroll(&self, p: &mut dyn Painter) {
        let t = self.transform();
        p.save();
        p.transform(t);
        let mut painted = 0;
        self.painted.borrow_mut().clear();
        for i in self.visible_pages() {
            self.painted.borrow_mut().push(i);
            let y = page_top(i);
            // The page is opaque, so only the shadow's right and bottom
            // edges show: fill those, not a translucent page-sized rect
            // under it (a whole blended page of fill on a GPU, M10).
            p.fill(Rect(PAGE.0, y + 4., 3., PAGE.1), SHADOW);
            p.fill(Rect(3., y + PAGE.1, PAGE.0 - 3., 4.), SHADOW);
            p.save();
            p.transform(Transform {
                offset: Point(0., y),
                scale: 1.,
            });
            self.draw_page(p, i, None);
            p.restore();
            painted += 1;
        }
        p.restore();
        self.count_painted(painted);
        // Scroll thumb.
        let Rect(vx, vy, vw, vh) = self.view;
        let h = doc_height() * t.scale;
        if h > vh {
            let frac = vh / h;
            let pos = ((vy - t.offset.1) / h).clamp(0., 1. - frac);
            p.fill(
                Rect(vx + vw - 8., vy + pos * vh, 5., (frac * vh).max(12.)),
                THUMB,
            );
        }
    }

    fn count_painted(&self, n: usize) {
        self.painted_last.set(n);
        self.painted_max.set(self.painted_max.get().max(n));
    }

    fn render_spread(&self, p: &mut dyn Painter) {
        let st = self.spread_transform();
        p.save();
        p.transform(st);
        let c = self.current;
        let (left, right) = match &self.turn {
            Some(t) if t.page == c => (c.checked_sub(1), (c + 1 < PAGES).then_some(c + 1)),
            Some(t) => (t.page.checked_sub(1), Some(c)),
            None => (c.checked_sub(1), Some(c)),
        };
        // The spread's backing shows only around opaque pages: fill its
        // 8-unit margin and any half with no page, not a spread-sized rect
        // under both pages (a layer of GPU fill per turn frame, M10).
        let (x0, w) = (-PAGE.0 - 8., 2. * PAGE.0 + 16.);
        p.fill(Rect(x0, -8., w, 8.), SPREAD_BG);
        p.fill(Rect(x0, PAGE.1, w, 8.), SPREAD_BG);
        p.fill(Rect(x0, 0., 8., PAGE.1), SPREAD_BG);
        p.fill(Rect(PAGE.0, 0., 8., PAGE.1), SPREAD_BG);
        if left.is_none() {
            p.fill(Rect(-PAGE.0, 0., PAGE.0, PAGE.1), SPREAD_BG);
        }
        if right.is_none() {
            p.fill(Rect(0., 0., PAGE.0, PAGE.1), SPREAD_BG);
        }
        // The curled sheet, and the whole pixels it covers: the pages under
        // it are not drawn there.
        let curled = self.turn.as_ref().and_then(|t| {
            let c = t.curl()?;
            let sheet = self.cached(t.page).map(|i| sheet_of(&i.image, &c));
            Some((c, t.lift(), sheet))
        });
        let hidden = curled
            .as_ref()
            .and_then(|(c, _, sheet)| covered(sheet.as_ref()?, c))
            .and_then(|r| self.inner_pixels(r));
        let mut painted = 0;
        let mut list = self.painted.borrow_mut();
        list.clear();
        if let Some(l) = left {
            self.draw_turned(p, l, hidden);
            list.push(l);
            painted += 1;
        }
        if let Some(r) = right {
            self.draw_page(p, r, hidden);
            list.push(r);
            painted += 1;
        }
        if let Some(t) = &self.turn {
            if let Some((curl, lift, sheet)) = &curled {
                self.draw_cast_shadow(p, curl, *lift);
                self.draw_curled(p, t.page, curl, *lift, sheet.as_ref());
            } else {
                self.draw_page(p, t.page, None);
            }
            list.push(t.page);
            painted += 1;
        }
        drop(list);
        p.fill(Rect(-1., 0., 2., PAGE.1), [0, 0, 0, 38]);
        p.restore();
        self.count_painted(painted);
    }

    fn inner_pixels(&self, r: Rect) -> Option<Rect> {
        inner_pixels(r, self.spread_transform(), self.device_scale)
    }

    fn draw_turned(&self, p: &mut dyn Painter, page: usize, hidden: Option<Rect>) {
        // A page lying turned shows its back: paper with the page showing
        // through, mirrored. One image draw, not a page-sized mesh.
        if let Some(cached) = self.cached(page) {
            let all = grown(Rect(-PAGE.0, 0., PAGE.0, PAGE.1), 8.);
            draw_outside(p, all, hidden, &|p| draw_back(p, &cached.image));
            self.cached_draws.set(self.cached_draws.get() + 1);
            return;
        }
        let c = Curl::solve(Point(PAGE.0, 0.), Point(-PAGE.0, 0.), 0.).expect("a fold");
        self.draw_curled(p, page, &c, 0., None);
    }

    /// `sheet` is the page's meshes, `None` when it has no cached image.
    fn draw_curled(
        &self,
        p: &mut dyn Painter,
        page: usize,
        c: &Curl,
        lift: f64,
        sheet: Option<&Sheet>,
    ) {
        let Some((cached, sheet)) = self.cached(page).zip(sheet) else {
            // No cache: drawn flat on the nearer side, visibly without a curl.
            let turned = c.s(Point(PAGE.0 / 2., PAGE.1 / 2.)) > 0.;
            p.save();
            if turned {
                p.fill(Rect(-PAGE.0, 0., PAGE.0, PAGE.1), PAPER);
                p.save_layer(&Layer::opacity(BACK_SHOW));
                p.concat(Affine::scale(-1., 1.));
                self.render_page(p, page, true);
                p.restore();
            } else {
                self.render_page(p, page, true);
            }
            p.restore();
            self.direct_draws.set(self.direct_draws.get() + 1);
            return;
        };
        let inner = |r| self.inner_pixels(r);
        let meshes = draw_sheet(p, &cached.image, sheet, c, lift, &inner);
        self.mesh_draws.set(self.mesh_draws.get() + meshes);
    }

    fn draw_cast_shadow(&self, p: &mut dyn Painter, c: &Curl, lift: f64) {
        if lift <= 0. {
            return;
        }
        let n = c.normal;
        let start = c.silhouette();
        let w = 14. + 40. * lift;
        let end = Point(start.0 + n.0 * w, start.1 + n.1 * w);
        let along = Point(-n.1, n.0);
        let l = 2. * (PAGE.0 + PAGE.1);
        let side = |q: Point, k: f64| Point(q.0 + along.0 * k, q.1 + along.1 * k);
        let mut band = Path::new();
        band.add_polygon(&[side(start, -l), side(start, l), side(end, l), side(end, -l)]);
        p.save();
        p.clip(Rect(-PAGE.0, 0., 2. * PAGE.0, PAGE.1));
        p.fill_path(
            &band,
            &Paint::Linear {
                start,
                end,
                stops: vec![
                    GradientStop::new(0., [0, 0, 0, (90. * lift).round() as u8]),
                    GradientStop::new(1., [0, 0, 0, 0]),
                ],
            },
        );
        p.restore();
    }

    fn render_sparks(&self, p: &mut dyn Painter) {
        for s in &self.sparks {
            let a = s.alpha.value().clamp(0., 1.);
            let [r, g, b, _] = s.color;
            p.fill_path(
                &Path::circle(s.at.value(), s.radius),
                &[r, g, b, (230. * a).round() as u8].into(),
            );
        }
    }
}

/// A page view borrowing the document, for [Offscreen::render].
struct OwnedPage<'a> {
    doc: &'a DocView,
    index: usize,
}

impl View for OwnedPage<'_> {
    fn render(&self, p: &mut dyn Painter) {
        // The cache never holds a stroke in progress (it is drawn live).
        self.doc.render_page(p, self.index, false);
    }
}

impl View for DocView {
    fn render(&self, p: &mut dyn Painter) {
        p.save();
        p.clip(self.view);
        p.fill(self.view, BG);
        if self.spread {
            self.render_spread(p);
        } else {
            self.render_scroll(p);
        }
        self.render_sparks(p);
        p.restore();
    }

    fn on_key(&mut self, key: &str, now: Duration) -> Reply {
        self.now = self.now.max(now);
        self.key_inner(key, now)
    }

    fn on_zoom(&mut self, anchor: Point, factor: f64, now: Duration) -> Reply {
        self.now = self.now.max(now);
        if self.spread {
            return handled();
        }
        self.zoom(anchor, factor, now, false)
    }

    fn on_pan(&mut self, delta: Point, now: Duration) -> Reply {
        self.now = self.now.max(now);
        if self.spread {
            return handled();
        }
        self.viewport.pan_by(delta, now);
        self.clamp(now, true);
        handled()
    }

    fn on_scroll(&mut self, delta: Point, now: Duration) -> Reply {
        self.now = self.now.max(now);
        if self.spread {
            if delta.1.abs() > 0. {
                return self.flip(delta.1 > 0., now);
            }
            return handled();
        }
        self.scroll(delta, now, true)
    }

    fn on_pan_end(&mut self, velocity: Point, now: Duration) -> Reply {
        self.now = self.now.max(now);
        if self.spread {
            return handled();
        }
        if self
            .viewport
            .fling(velocity, FLING_RATE, FLING_REST, now)
            .is_some()
        {
            return moving();
        }
        handled()
    }

    fn on_pointer(&mut self, s: PointerSample, now: Duration) -> Reply {
        self.now = self.now.max(now);
        self.pointer_inner(s, now)
    }

    fn on_frame(&mut self, now: Duration) -> Reply {
        self.frame_inner(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics::recording::Surface;
    use stavro_graphics_skia::{load_image, FontBook, OffscreenPool};

    const VIEW: Rect = Rect(0., 0., 800., 600.);

    fn doc() -> (DocView, FontBook) {
        let book = bundled::book().unwrap();
        let photo = load_image(crate::board::PHOTO_PNG, 1.).unwrap();
        (DocView::new(Rc::new(book.clone()), photo, VIEW), book)
    }

    fn frame(d: &mut DocView, pool: &mut OffscreenPool, book: &FontBook) {
        d.refresh(&mut pool.raster(book), 1.).unwrap();
        let mut s = Surface::default();
        d.render(&mut s.painter());
    }

    #[test]
    fn the_document_is_as_large_as_m10_asks_and_deterministic() {
        let pages = generate(SEED);
        let chars: usize = pages.iter().map(PageData::chars).sum();
        let shapes: usize = pages.iter().map(|p| p.shapes.len()).sum();
        let strokes: usize = pages.iter().map(|p| p.ink.strokes().len()).sum();
        assert_eq!(pages.len(), 100);
        assert!(chars >= 100_000, "{chars}");
        assert!(shapes >= 3000, "{shapes}");
        assert!(strokes >= 300, "{strokes}");
        assert_eq!(pages.iter().filter(|p| p.photo.is_some()).count(), 34);
        let again = generate(SEED);
        assert!(pages
            .iter()
            .zip(&again)
            .all(|(a, b)| a.title == b.title && a.paragraphs.len() == b.paragraphs.len()));
    }

    #[test]
    fn every_page_lays_out_with_the_bundled_fonts() {
        let (d, _) = doc();
        for i in 0..PAGES {
            let l = d.layout(i).unwrap_or_else(|| panic!("page {i}"));
            let bottom = l.paragraphs.last().map(|(p, y)| y + p.height).unwrap();
            assert!(
                bottom < 470.,
                "page {i} text runs into the figures: {bottom}"
            );
        }
        assert_eq!(d.stats().layout_errors, 0);
        assert!(d.stats().layout_cache.bytes <= LAYOUT_BUDGET);
    }

    #[test]
    fn only_visible_pages_are_painted_and_the_cache_plateaus() {
        let (mut d, book) = doc();
        let mut pool = OffscreenPool::new();
        let mut t = Duration::ZERO;
        let mut plateau = Vec::new();
        for _run in 0..3 {
            d.go_to(0, t);
            for _ in 0..30 {
                t += Duration::from_millis(17);
                d.on_frame(t);
            }
            for _ in 0..(PAGES * 3) {
                t += Duration::from_millis(17);
                d.on_pan(Point(0., -420.), t);
                d.on_frame(t);
                frame(&mut d, &mut pool, &book);
                assert!(d.stats().painted_last <= 2, "{:?}", d.visible_pages());
            }
            assert_eq!(d.top_page(), PAGES - 1);
            let s = d.stats().page_cache;
            plateau.push((s.entries, s.bytes, pool.stats().live_surfaces));
        }
        let s = d.stats();
        assert!(s.page_cache.evictions > 0);
        assert!(s.page_cache.peak_bytes <= PAGE_BUDGET);
        assert_eq!(plateau[1], plateau[2], "{plateau:?}");
        assert_eq!(s.direct_draws, 0);
    }

    #[test]
    fn an_annotation_changes_only_its_page_and_survives_a_purge() {
        let (mut d, book) = doc();
        let mut pool = OffscreenPool::new();
        frame(&mut d, &mut pool, &book);
        let before = d.stats().renders;
        let t = d.transform();
        let at = |x: f64, y: f64| t.to_view(Point(x, y));
        let id = PointerId(77);
        let mut now = Duration::from_secs(1);
        for (k, phase) in [PointerPhase::Down, PointerPhase::Move, PointerPhase::Up]
            .into_iter()
            .enumerate()
        {
            now += Duration::from_millis(8);
            let s = PointerSample::new(
                id,
                PointerKind::Mouse,
                phase,
                at(100. + 40. * k as f64, 300.),
            );
            assert!(d.on_pointer(s, now).handled);
        }
        assert_eq!(d.pages()[0].ink.strokes().len(), STROKES_PER_PAGE + 1);
        frame(&mut d, &mut pool, &book);
        assert_eq!(d.stats().renders, before + 1, "only page 1 re-renders");
        let mut a = Surface::default();
        d.render(&mut a.painter());
        assert!(d.purge() > 0);
        frame(&mut d, &mut pool, &book);
        let mut b = Surface::default();
        d.render(&mut b.painter());
        assert_eq!(a.ops.len(), b.ops.len());
        assert_eq!(d.pages()[0].ink.strokes().len(), STROKES_PER_PAGE + 1);
    }

    #[test]
    fn the_spread_turns_and_the_sparks_finish() {
        let (mut d, book) = doc();
        let mut pool = OffscreenPool::new();
        d.on_key("b", Duration::ZERO);
        assert!(d.spread());
        let mut t = Duration::ZERO;
        for _ in 0..3 {
            d.on_key("q", t);
            d.on_key("p", t);
            for _ in 0..120 {
                t += Duration::from_millis(17);
                d.on_frame(t);
                frame(&mut d, &mut pool, &book);
            }
        }
        assert_eq!(d.current(), 3);
        assert_eq!(d.stats().turns_completed, 3);
        assert!(d.stats().mesh_draws > 0);
        assert!(!d.animating());
        t += Duration::from_millis(17);
        let r = d.on_frame(t);
        assert!(!r.next_frame && !r.redraw);
    }

    #[test]
    fn resizing_keeps_the_page_width_fitted() {
        let (mut d, _) = doc();
        d.set_view(Rect(0., 0., 400., 700.));
        let w = PAGE.0 * d.transform().scale;
        assert!((w - 368.).abs() < 1e-9, "{w}");
        d.on_zoom(Point(200., 300.), 2., Duration::ZERO);
        d.set_view(Rect(0., 0., 900., 700.));
        assert!((d.transform().scale - 2. * 368. / 612.).abs() < 1e-9);
    }

    /// An [Offscreen] that only counts pixel memory: every live image's
    /// bytes, their most at once (an image counts from the moment its
    /// surface is allocated, as in the wasm heap), and per new surface the
    /// bytes that images of another pixel size held beside it.
    #[derive(Debug, Default)]
    struct Meter {
        live: Rc<RefCell<Vec<usize>>>,
        peak: usize,
        beside: Vec<usize>,
        reused: usize,
    }

    struct Held(usize, Rc<RefCell<Vec<usize>>>);

    impl Drop for Held {
        fn drop(&mut self) {
            let mut live = self.1.borrow_mut();
            let k = live.iter().position(|b| *b == self.0).unwrap();
            live.swap_remove(k);
        }
    }

    impl Offscreen for Meter {
        fn render(
            &mut self,
            _view: &dyn View,
            width: f64,
            height: f64,
            scale: f64,
            recycle: Option<Image>,
        ) -> Result<Image, OffscreenError> {
            let (w, h) = stavro_graphics::image::pixel_size(width, height, scale)?;
            let bytes = w as usize * h as usize * 4;
            let held = match recycle.and_then(|i| i.into_backend::<Held>().ok()) {
                Some(held) if held.0 == bytes => {
                    self.reused += 1;
                    held
                }
                other => {
                    drop(other);
                    let mut live = self.live.borrow_mut();
                    self.beside.push(live.iter().filter(|b| **b != bytes).sum());
                    live.push(bytes);
                    self.peak = self.peak.max(live.iter().sum());
                    Held(bytes, self.live.clone())
                }
            };
            Ok(Image::new(w, h, scale, held))
        }
    }

    /// Scroll from the top until the page cache has been full for a while.
    fn fill(d: &mut DocView, meter: &mut Meter, t: &mut Duration) {
        d.go_to(0, *t);
        for _ in 0..60 {
            *t += Duration::from_millis(17);
            d.on_frame(*t);
        }
        let before = d.stats().page_cache.evictions;
        for _ in 0..200 {
            *t += Duration::from_millis(17);
            d.on_pan(Point(0., -420.), *t);
            d.on_frame(*t);
            d.refresh(meter, 1.).unwrap();
        }
        assert!(d.stats().page_cache.evictions > before + 10);
    }

    #[test]
    fn the_page_budget_also_bounds_the_image_being_rendered() {
        let (mut d, _) = doc();
        let mut meter = Meter::default();
        let mut t = Duration::ZERO;
        fill(&mut d, &mut meter, &mut t);
        let page = page_bytes(d.wanted_scale(1.));
        // The cache was full: one more page would not have fitted.
        assert!(meter.peak + page > PAGE_BUDGET, "{}", meter.peak);
        assert!(meter.peak <= PAGE_BUDGET, "{} live bytes", meter.peak);
        // A full cache scrolls in the surfaces it has.
        assert!(meter.reused > 10, "{}", meter.reused);
        let live = meter.live.borrow().iter().sum::<usize>();
        assert_eq!(live, d.stats().page_cache.bytes, "nothing held aside");
    }

    #[test]
    fn a_new_scale_frees_the_old_page_images_before_it_makes_its_own() {
        let (mut d, _) = doc();
        let mut meter = Meter::default();
        let mut t = Duration::ZERO;
        fill(&mut d, &mut meter, &mut t);
        // At rest each page is rendered at the new size, and no image of
        // the old size may be alive beside the first one. A resize:
        meter.beside.clear();
        d.set_view(Rect(0., 0., 900., 700.));
        assert!(d.at_rest());
        d.refresh(&mut meter, 1.).unwrap();
        assert!(!meter.beside.is_empty());
        assert!(meter.beside.iter().all(|b| *b == 0), "{:?}", meter.beside);
        // A pinch still draws the old images, so they stay until it rests.
        fill(&mut d, &mut meter, &mut t);
        let full = d.stats().page_cache.entries;
        d.on_zoom(Point(400., 300.), 1.2, t);
        assert!(!d.at_rest());
        d.refresh(&mut meter, 1.).unwrap();
        assert_eq!(d.stats().page_cache.entries, full);
        meter.beside.clear();
        t += PINCH_REST + Duration::from_millis(17);
        d.on_frame(t);
        assert!(d.at_rest());
        d.refresh(&mut meter, 1.).unwrap();
        assert!(!meter.beside.is_empty());
        assert!(meter.beside.iter().all(|b| *b == 0), "{:?}", meter.beside);
    }

    #[test]
    fn a_new_scale_keeps_the_page_images_already_made_at_it() {
        let (mut d, _) = doc();
        let mut meter = Meter::default();
        let mut t = Duration::ZERO;
        fill(&mut d, &mut meter, &mut t);
        d.on_key("+", t);
        let mut rest = |d: &mut DocView, meter: &mut Meter| {
            for _ in 0..40 {
                t += Duration::from_millis(17);
                d.on_frame(t);
                d.refresh(meter, 1.).unwrap();
            }
            assert!(!d.animating(), "idle asks for no frame");
        };
        rest(&mut d, &mut meter);
        // The visible pages and a neighbour are ready at the new scale, and
        // further refreshes at rest neither free nor render anything.
        let (n, held) = (d.stats().renders, d.stats().page_cache.entries);
        assert!(held > d.visible_pages().len(), "{held}");
        rest(&mut d, &mut meter);
        assert_eq!(d.stats().renders, n);
        assert_eq!(d.stats().page_cache.entries, held);
        // Away and back at this scale: no page is rendered a second time.
        for dy in [900., 900., 900.] {
            d.on_pan(Point(0., dy), Duration::from_secs(60));
            rest(&mut d, &mut meter);
        }
        let n = d.stats().renders;
        for dy in [-900., -900.] {
            d.on_pan(Point(0., dy), Duration::from_secs(60));
            rest(&mut d, &mut meter);
        }
        assert_eq!(d.stats().renders, n);
    }

    type Start = fn(&mut DocView, Duration);

    /// What can leave the scroll in motion when the spread is entered.
    fn motions() -> [(&'static str, Start); 4] {
        [
            ("pinch", |d, t| {
                d.on_zoom(Point(400., 300.), 1.2, t);
            }),
            ("eased zoom", |d, t| {
                d.on_key("+", t);
            }),
            ("eased scroll", |d, t| {
                d.on_key("PageDown", t);
            }),
            ("fling", |d, t| {
                d.on_pan_end(Point(0., -2000.), t);
            }),
        ]
    }

    /// (page renders, cached, scaled, direct) draws so far.
    fn work(d: &DocView) -> (u64, u64, u64, u64) {
        let s = d.stats();
        (s.renders, s.cached_draws, s.stale_draws, s.direct_draws)
    }

    #[test]
    fn the_spread_draws_from_images_while_the_scroll_under_it_comes_to_rest() {
        for (name, start) in motions() {
            let (mut d, _) = doc();
            let mut meter = Meter::default();
            let mut t = Duration::ZERO;
            fill(&mut d, &mut meter, &mut t);
            // Into the middle, so the spread's two pages are ones the
            // scroll holds images of.
            d.on_pan(Point(0., 2000.), t);
            d.refresh(&mut meter, 1.).unwrap();
            start(&mut d, t);
            d.on_key("b", t);
            assert!(d.spread() && !d.at_rest(), "{name}");
            meter.beside.clear();
            let before = work(&d);
            let mut moving = 0;
            while !d.at_rest() {
                d.refresh(&mut meter, 1.).unwrap();
                d.render(&mut Surface::default().painter());
                moving += 1;
                t += Duration::from_millis(17);
                d.on_frame(t);
            }
            assert!(moving > 5, "{name}: {moving} frames");
            let after = work(&d);
            // Two pages a frame, each from an image at the spread's scale.
            assert_eq!(after.3 - before.3, 0, "{name}: pages drawn directly");
            assert_eq!(after.2 - before.2, 0, "{name}: pages drawn scaled");
            assert_eq!(after.1 - before.1, 2 * moving, "{name}");
            // Each page was rendered once, and one neighbour on each side.
            assert_eq!(after.0 - before.0, 4, "{name}: page renders");
            // The scroll's images went before the spread's were made.
            assert!(!meter.beside.is_empty(), "{name}");
            assert!(meter.beside.iter().all(|b| *b == 0), "{name}: {meter:?}");
            // At rest nothing is left to do, and the view goes idle.
            for _ in 0..3 {
                d.refresh(&mut meter, 1.).unwrap();
                t += Duration::from_millis(17);
                let r = d.on_frame(t);
                assert!(!r.next_frame && !r.redraw, "{name}");
            }
            assert_eq!(d.stats().renders, after.0, "{name}");
            // Control: a page over the cap has no image, and is counted.
            d.refresh(&mut meter, 6.).unwrap();
            d.render(&mut Surface::default().painter());
            assert_eq!(work(&d).3, after.3 + 2, "{name}");
        }
    }

    #[test]
    fn leaving_the_spread_in_motion_draws_from_images_too() {
        for (name, start) in motions() {
            let (mut d, _) = doc();
            let mut meter = Meter::default();
            let mut t = Duration::ZERO;
            fill(&mut d, &mut meter, &mut t);
            d.on_pan(Point(0., 2000.), t);
            d.refresh(&mut meter, 1.).unwrap();
            start(&mut d, t);
            for _ in 0..2 {
                // In, one frame, and out again, before a pinch rests.
                d.on_key("b", t);
                d.refresh(&mut meter, 1.).unwrap();
                d.render(&mut Surface::default().painter());
                t += Duration::from_millis(17);
                d.on_frame(t);
            }
            assert!(!d.spread(), "{name}");
            // Leaving stops the viewport; only a pinch still has to rest.
            assert_eq!(d.at_rest(), name != "pinch", "{name}");
            let before = work(&d);
            for _ in 0..12 {
                d.refresh(&mut meter, 1.).unwrap();
                d.render(&mut Surface::default().painter());
                t += Duration::from_millis(17);
                d.on_frame(t);
            }
            assert_eq!(work(&d).3, before.3, "{name}: pages drawn directly");
            assert!(d.at_rest() && !d.animating(), "{name}");
            let want = d.wanted_scale(1.);
            for i in d.visible_pages() {
                assert_eq!(d.cached(i).unwrap().scale, want, "{name}");
            }
        }
    }

    #[test]
    fn a_spread_entered_in_motion_rests_on_the_same_pixels() {
        let rest = |start: Option<Start>| {
            let (mut d, book) = doc();
            let mut pool = OffscreenPool::new();
            let mut t = Duration::ZERO;
            d.on_pan(Point(0., -1500.), t);
            frame(&mut d, &mut pool, &book);
            if let Some(start) = start {
                start(&mut d, t);
            }
            d.on_key("b", t);
            for _ in 0..200 {
                frame(&mut d, &mut pool, &book);
                t += Duration::from_millis(17);
                d.on_frame(t);
            }
            assert!(!d.animating());
            d.refresh(&mut pool.raster(&book), 1.).unwrap();
            let mut s = RasterSurface::new(VIEW.2 as u32, VIEW.3 as u32, 1.).unwrap();
            d.render(&mut s.painter(&book));
            let mut rgba = Vec::new();
            s.read_rgba_into(&mut rgba);
            (d.current(), rgba)
        };
        let still = rest(None);
        for (name, start) in motions() {
            assert!(rest(Some(start)) == still, "{name}");
        }
    }

    /// The document on a portrait 5K display at two pixels per view unit
    /// (1440 × 2560, less the system's bars), pinched to `scale` view units
    /// per page unit, with `dy` scrolled from the top.
    fn tall(scale: f64, dy: f64, t: &mut Duration) -> (DocView, Meter) {
        pinched(Rect(0., 0., 1440., 2480.), scale, dy, t)
    }

    /// The same for any view.
    fn pinched(view: Rect, scale: f64, dy: f64, t: &mut Duration) -> (DocView, Meter) {
        let (mut d, _) = doc();
        d.set_view(view);
        let f = scale / d.transform().scale;
        d.on_zoom(Point(view.2 / 2., 0.), f, *t);
        *t += PINCH_REST;
        d.on_frame(*t);
        d.on_pan(Point(0., -dy), *t);
        assert!(d.at_rest());
        (d, Meter::default())
    }

    #[test]
    fn a_prefetch_never_pushes_out_a_visible_page() {
        let mut t = Duration::ZERO;
        let (mut d, mut meter) = tall(1.4, 780. * 1.4, &mut t);
        let page = page_bytes(d.wanted_scale(2.));
        assert!(page <= PAGE_CAP && 5 * page > PAGE_BUDGET, "{page}");
        assert_eq!(d.visible_pages().len(), 4);
        let mut renders = Vec::new();
        for _ in 0..12 {
            let before = d.stats().renders;
            d.refresh(&mut meter, 2.).unwrap();
            renders.push(d.stats().renders - before);
            d.render(&mut Surface::default().painter());
            t += Duration::from_millis(17);
            let r = d.on_frame(t);
            assert!(!r.next_frame && !r.redraw, "idle asks for no frame");
        }
        // The four pages once, and then nothing: no room for a neighbour.
        assert_eq!(renders, [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let s = d.stats();
        assert_eq!((s.prefetches, s.direct_draws), (0, 0));
        assert_eq!(s.cached_draws, 4 * 12);
        assert_eq!(s.page_cache.evictions, 0);
        assert_eq!(meter.live.borrow().iter().sum::<usize>(), 4 * page);
        assert!(meter.peak <= PAGE_BUDGET, "{}", meter.peak);
    }

    #[test]
    fn a_neighbour_is_still_prefetched_while_there_is_room() {
        // Control: the same view a little smaller, where five images fit.
        let mut t = Duration::ZERO;
        let (mut d, mut meter) = tall(1.31, 780. * 1.31, &mut t);
        let page = page_bytes(d.wanted_scale(2.));
        assert!(5 * page <= PAGE_BUDGET && 5 * page > PAGE_BUDGET * 9 / 10);
        assert_eq!(d.visible_pages().len(), 4);
        for _ in 0..2 {
            d.refresh(&mut meter, 2.).unwrap();
            d.render(&mut Surface::default().painter());
        }
        let s = d.stats();
        assert_eq!((s.renders, s.prefetches, s.direct_draws), (5, 1, 0));
        assert!(d.visible_pages().all(|i| d.cached(i).is_some()));
    }

    /// Page renders in each of `n` frames, checking that no page visible
    /// after a refresh lacks its image.
    fn renders(
        d: &mut DocView,
        meter: &mut Meter,
        device: f64,
        t: &mut Duration,
        n: usize,
    ) -> Vec<u64> {
        (0..n)
            .map(|_| {
                let before = d.stats().renders;
                d.refresh(meter, device).unwrap();
                d.render(&mut Surface::default().painter());
                assert!(d.visible_pages().all(|i| d.cached(i).is_some()));
                *t += Duration::from_millis(17);
                d.on_frame(*t);
                d.stats().renders - before
            })
            .collect()
    }

    #[test]
    fn two_neighbours_do_not_push_each_other_out_during_a_turn() {
        // A full 3840 × 2160 view: four images fit, and a turn shows three.
        let (mut d, _) = doc();
        let mut meter = Meter::default();
        let mut t = Duration::ZERO;
        d.set_view(Rect(0., 0., 3840., 2160.));
        d.go_to(10, t);
        t += Duration::from_secs(1);
        d.on_frame(t);
        d.on_key("b", t);
        assert_eq!(d.visible_pages(), 9..11);
        let page = page_bytes(d.wanted_scale(1.));
        assert!(4 * page <= PAGE_BUDGET && 5 * page > PAGE_BUDGET, "{page}");
        // Control: two pages leave room for both neighbours.
        assert_eq!(
            renders(&mut d, &mut meter, 1., &mut t, 6),
            [2, 1, 1, 0, 0, 0]
        );
        assert!((8..12).all(|i| d.cached(i).is_some()));
        for (key, landed) in [("q", 11), ("q", 12), ("a", 11), ("a", 10)] {
            d.on_key(key, t);
            assert_eq!(d.visible_pages().len(), 3);
            let mut turn = Vec::new();
            while d.turning() {
                turn.extend(renders(&mut d, &mut meter, 1., &mut t, 1));
            }
            assert_eq!(d.current(), landed);
            assert!(turn.len() > 10, "{key}: {turn:?}");
            // At most the page below is made, in the first frame.
            assert!(turn[0] <= 1, "{key}: {turn:?}");
            assert!(turn[1..].iter().all(|n| *n == 0), "{key}: {turn:?}");
            let rest = renders(&mut d, &mut meter, 1., &mut t, 6);
            assert!(rest[2..].iter().all(|n| *n == 0), "{key}: {rest:?}");
            let c = d.current();
            assert!((c - 2..c + 2).all(|i| d.cached(i).is_some()), "{key}");
        }
        assert!(meter.peak <= PAGE_BUDGET, "{}", meter.peak);
        assert_eq!(d.stats().direct_draws, 0);
    }

    #[test]
    fn two_neighbours_do_not_push_each_other_out_in_a_scroll() {
        // A landscape 5K display at two pixels per view unit.
        let view = Rect(0., 0., 2560., 1440.);
        let mut t = Duration::ZERO;
        let s = 1.35;
        let (mut d, mut meter) = pinched(view, s, (5. * (PAGE.1 + GAP) + 780.) * s, &mut t);
        let page = page_bytes(d.wanted_scale(2.));
        assert!(4 * page <= PAGE_BUDGET && 5 * page > PAGE_BUDGET, "{page}");
        assert_eq!(d.visible_pages(), 5..8);
        // The one place left goes to the page below, and stays its own.
        assert_eq!(
            renders(&mut d, &mut meter, 2., &mut t, 6),
            [3, 1, 0, 0, 0, 0]
        );
        assert!(d.cached(8).is_some() && d.cached(4).is_none());
        assert_eq!(d.stats().page_cache.evictions, 0);
        // At the document's end there is none below: it goes to the one above.
        let (mut d, mut meter) = pinched(Rect(0., 0., 2560., 2280.), s, 1e9, &mut t);
        assert_eq!(d.visible_pages(), PAGES - 3..PAGES);
        assert_eq!(renders(&mut d, &mut meter, 2., &mut t, 4), [3, 1, 0, 0]);
        assert!(d.cached(PAGES - 4).is_some());
    }

    #[test]
    fn both_neighbours_are_prefetched_where_they_fit() {
        // Control: the same scroll a little smaller, where five images fit.
        let view = Rect(0., 0., 2560., 1440.);
        let mut t = Duration::ZERO;
        let s = 1.31;
        let (mut d, mut meter) = pinched(view, s, (5. * (PAGE.1 + GAP) + 780.) * s, &mut t);
        assert!(5 * page_bytes(d.wanted_scale(2.)) <= PAGE_BUDGET);
        assert_eq!(d.visible_pages(), 5..8);
        assert_eq!(
            renders(&mut d, &mut meter, 2., &mut t, 6),
            [3, 1, 1, 0, 0, 0]
        );
        assert!((4..9).all(|i| d.cached(i).is_some()));
        assert_eq!(d.stats().prefetches, 2);
    }

    #[test]
    fn a_page_scrolling_in_does_not_push_out_a_visible_one() {
        let mut t = Duration::ZERO;
        let s = 1.4;
        let (mut d, mut meter) = tall(s, (5. * (PAGE.1 + GAP) + 780.) * s, &mut t);
        assert!(5 * page_bytes(d.wanted_scale(2.)) > PAGE_BUDGET);
        assert_eq!(d.visible_pages(), 5..9);
        assert_eq!(renders(&mut d, &mut meter, 2., &mut t, 3), [4, 0, 0]);
        // One page leaves below and one comes in above: only that one is
        // rendered, in the image of the one that left.
        for first in [4, 3] {
            d.on_pan(Point(0., (PAGE.1 + GAP) * s), t);
            assert_eq!(d.visible_pages(), first..first + 4);
            assert_eq!(renders(&mut d, &mut meter, 2., &mut t, 3), [1, 0, 0]);
        }
        // And the other way.
        for first in [4, 5] {
            d.on_pan(Point(0., -(PAGE.1 + GAP) * s), t);
            assert_eq!(d.visible_pages(), first..first + 4);
            assert_eq!(renders(&mut d, &mut meter, 2., &mut t, 3), [1, 0, 0]);
        }
        assert!(meter.peak <= PAGE_BUDGET, "{}", meter.peak);
    }

    #[test]
    fn a_failed_page_render_after_a_resize_leaves_no_blank_page() {
        struct Broken;
        impl Offscreen for Broken {
            fn render(
                &mut self,
                _view: &dyn View,
                _width: f64,
                _height: f64,
                _scale: f64,
                _recycle: Option<Image>,
            ) -> Result<Image, OffscreenError> {
                // Any error will do: this one is a size no surface can have.
                stavro_graphics::image::pixel_size(0., 0., 0.)?;
                unreachable!()
            }
        }
        let (mut d, book) = doc();
        let mut pool = OffscreenPool::new();
        frame(&mut d, &mut pool, &book);
        // The old images are freed before the new one is made, so a failure
        // leaves neither: the pages must then be drawn directly.
        d.set_view(Rect(0., 0., 900., 700.));
        assert!(d.refresh(&mut Broken, 1.).is_err());
        assert_eq!(d.stats().page_cache.entries, 0);
        let direct = d.stats().direct_draws;
        d.render(&mut Surface::default().painter());
        let painted = d.stats().painted_last as u64;
        assert!(painted > 0);
        assert_eq!(d.stats().direct_draws, direct + painted);
        // The next refresh that works brings the images back.
        frame(&mut d, &mut pool, &book);
        assert_eq!(d.stats().direct_draws, direct + painted);
    }

    use stavro_graphics_skia::RasterSurface;

    /// The slanted back's shadow and paper as they were drawn before: a
    /// contour per strip, filled, and stroked for the rim.
    fn strips(p: &mut dyn Painter, sheet: &Sheet, lift: f64) {
        let a = 70. * lift;
        p.save();
        p.transform(Transform {
            offset: Point(0., 3. * lift),
            scale: 1.,
        });
        p.fill_path(
            &sheet.back_outline,
            &[0, 0, 0, (0.6 * a).round() as u8].into(),
        );
        p.stroke_path(
            &sheet.back_outline,
            &Stroke::new(10. * lift).join(Join::Round),
            &[0, 0, 0, (0.3 * a).round() as u8].into(),
        );
        p.restore();
        p.fill_path(&sheet.back_outline, &PAPER.into());
    }

    #[test]
    fn a_slanted_fold_looks_as_its_strips_did() {
        let book = bundled::book().unwrap();
        let grab = Point(PAGE.0 - 20., PAGE.1 * 0.6);
        // The M10 drag's own folds, then steeper ones by hand.
        let end = Point(-PAGE.0 * 0.6, PAGE.1 * 0.5);
        let mut to: Vec<_> = (2..=20)
            .map(|i| i as f64 / 20.)
            .map(|t| Point(grab.0 + (end.0 - grab.0) * t, grab.1 + (end.1 - grab.1) * t))
            .collect();
        let drag = to.len();
        to.extend([Point(100., 200.), Point(-200., 700.), Point(300., 100.)]);
        for (i, to) in to.into_iter().enumerate() {
            let c = curl_for(grab, to).unwrap();
            let sheet = curl::sheet(&c, PAGE, 1.);
            let shot = |draw: &dyn Fn(&mut dyn Painter)| {
                let mut s = RasterSurface::new(1300, 900, 1.).unwrap();
                s.clear(SPREAD_BG);
                let mut p = s.painter(&book);
                p.save();
                p.transform(Transform {
                    offset: Point(640., 50.),
                    scale: 1.,
                });
                draw(&mut p);
                p.restore();
                drop(p);
                assert!(s.take_errors().is_empty());
                s.pixels()
            };
            let old = shot(&|p| strips(p, &sheet, 1.));
            let new = shot(&|p| draw_back_paper(p, &c, &sheet.back, 1.));
            let (mut worst, mut off, mut sum) = (0, 0, 0u64);
            for (a, b) in old.data.iter().zip(&new.data) {
                let d = a.abs_diff(*b);
                worst = worst.max(d);
                off += usize::from(d > 8);
                sum += u64::from(d);
            }
            println!("{i} {to:?}: worst {worst}, over 8: {off}, sum {sum}");
            if i < drag {
                assert!(worst <= 40 && off < 900, "{to:?}: {worst}, {off}");
            }
        }
    }
}
