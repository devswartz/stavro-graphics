//! The M7 book: a three-page document turned with a finger, stylus or
//! mouse, as a card below the M6 desk.
//!
//! The card shows an open spread. The right side is the current page; the
//! left side is the back of the page turned before it (its paper, with the
//! front showing through mirrored). Pages are drawn from M5 offscreen
//! caches; each carries M1 [Ink], written before the demo starts and added
//! with the pointer.
//!
//! - A press in the band along the right page's free edge ([EDGE]) grabs
//!   that page; a press along the left page's edge grabs the page lying
//!   there to turn it back. Anywhere else on the right page writes ink.
//! - While grabbed, the page point under the pointer follows the pointer
//!   exactly ([crate::curl]): the page bends over a cylinder, the back and
//!   the page beneath show, the front shades and the page casts a shadow.
//! - On release the app decides: a flick left or right wins
//!   ([FLICK], page units per second); otherwise the side of the spine the
//!   grabbed point is on. The page then eases to rest from where it is,
//!   starting at the release speed. A press on the moving page grabs it
//!   again without a jump. A cancelled contact (focus loss, palm
//!   rejection) sends the page back where its turn started.
//! - `Q` turns forward, `A` back, as if flicked.
//!
//! The book owns all policy: page order, which page turns, whether the
//! turn completes. The library supplies [Mesh] drawing, layers, shadows
//! and caches; [crate::curl] supplies the shape. A turn re-renders no page:
//! the counters show every page drawn from its cache.
//!
//! Units: the book view's own (page units, the spine at x = 0, the right
//! page at `[0, PAGE.0] × [0, PAGE.1]`). The card places it at [SPINE] with
//! [SPREAD_SCALE].

use crate::board::{NotePage, Placer, PAGE};
use crate::chart::Staff;
use crate::curl::{self, Curl, Sheet};
use crate::ink::{Ink, Tool, PALETTE};
use stavro_application::nest::{render_child, Router};
use stavro_application::{
    dispatch, Event, PointerId, PointerKind, PointerPhase, PointerSample, Reply, VelocityTracker,
    View,
};
use stavro_graphics::anim::{Easing, Track};
use stavro_graphics::nest::Placement;
use stavro_graphics::{
    Affine, FontId, GradientStop, Image, Layer, Offscreen, OffscreenError, Paint, Painter, Path,
    PlacedRun, Point, Rect, Rgba, Shadow, Stroke, TextError, TextMeasure, Transform,
};
use std::cell::Cell;
use std::time::Duration;

/// Card size in card units.
pub const BOOK: (f64, f64) = (576., 432.);
/// Where the spine's top sits on the card, and the spread's scale. On the
/// iPad page (4/3 view units per card unit) both put the pages on whole
/// pixels at device scales 1, 1.25 and 2, so a cached page is drawn 1:1.
pub const SPINE: Point = Point(288., 45.);
pub const SPREAD_SCALE: f64 = 1.;
pub const PAGES: usize = 3;
/// The curl's radius in page units, mid-turn.
pub const RADIUS: f64 = 22.;
/// Within this distance (page units) of lying turned, the radius shrinks
/// linearly to 0, so a turned page lands exactly flat and mirrored.
pub const FLATTEN: f64 = 48.;
/// The grab band along a page's free edge (page units).
pub const EDGE: f64 = 40.;
/// A release faster than this (page units per second) decides the turn by
/// its direction.
pub const FLICK: f64 = 400.;
/// Settling speed bounds: a turn eases to rest in this time range.
pub const SETTLE_MIN: Duration = Duration::from_millis(220);
pub const SETTLE_MAX: Duration = Duration::from_millis(520);
/// Page units per second the settle covers when released at rest.
const SETTLE_SPEED: f64 = 900.;
/// Re-grabbing may change the curl by at most this much (page units) at
/// any page corner; beyond it the grab keeps the page's own grab point
/// and moves it with the pointer instead (no jump either way).
pub const REGRAB_TOLERANCE: f64 = 0.5;

const PAPER: Rgba = [255, 253, 248, 255];
const DESK_BG: Rgba = [214, 206, 192, 255];
const INK_TEXT: Rgba = [32, 39, 47, 255];
const MUTED: Rgba = [120, 104, 80, 255];
const SPINE_SHADE: Rgba = [0, 0, 0, 38];
const BACK_SHOW: f64 = 0.16;

fn sub(a: Point, b: Point) -> Point {
    Point(a.0 - b.0, a.1 - b.1)
}
fn plus(a: Point, b: Point) -> Point {
    Point(a.0 + b.0, a.1 + b.1)
}
fn len(a: Point) -> f64 {
    a.0.hypot(a.1)
}
/// `p` on the 1/1024 grid the mesh vertices use: the shading and shadow
/// geometry comes from trigonometry, whose last bits differ between maths
/// libraries; snapped, every target draws the same numbers.
fn snap_point(p: Point) -> Point {
    Point(curl::snap(p.0), curl::snap(p.1))
}

/// A right-page point's place when its page lies turned on the left.
pub fn mirror(p: Point) -> Point {
    Point(-p.0, p.1)
}

fn handled() -> Reply {
    Reply {
        handled: true,
        ..Reply::default()
    }
}

fn moving(animating: bool) -> Reply {
    Reply {
        handled: true,
        redraw: true,
        next_frame: animating,
        ..Reply::default()
    }
}

/// One page: an M5 note page with its M1 ink on top, in page units.
pub struct BookPage {
    page: NotePage,
    number: Vec<PlacedRun>,
    pub ink: Ink,
    renders: Cell<u64>,
}

impl BookPage {
    pub fn renders(&self) -> u64 {
        self.renders.get()
    }
}

impl View for BookPage {
    fn render(&self, p: &mut dyn Painter) {
        self.renders.set(self.renders.get() + 1);
        self.page.render(p);
        for r in &self.number {
            r.draw(p, MUTED);
        }
        self.ink.render_under(p);
        self.ink.render_over(p);
    }
}

/// Which way up a turning page rests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    /// Flat on the right, front up.
    Flat,
    /// Turned onto the left, back up.
    Turned,
}

/// A page in motion. `pointer` is where the grabbed page point `grab` is
/// seen; it rests at `grab` (flat) or at `mirror(grab)` (turned).
pub struct Turn {
    pub page: usize,
    pub grab: Point,
    pub from: Rest,
    pub pointer: Track<Point>,
    /// The contact holding the page, and the offset from the contact to
    /// the grabbed point (zero unless a re-grab fell back to relative).
    contact: Option<(PointerId, Point)>,
    /// Where the released page is easing to. Kept as a decision, not
    /// inferred from the track's coordinates, which may end an ulp off.
    to: Option<Rest>,
}

impl Turn {
    fn rest(&self, r: Rest) -> Point {
        match r {
            Rest::Flat => self.grab,
            Rest::Turned => mirror(self.grab),
        }
    }
    /// The curl now, or `None` while the page lies flat on the right.
    pub fn curl(&self) -> Option<Curl> {
        curl_for(self.grab, self.pointer.value())
    }
    /// How lifted the page is: 0 at either rest, 1 mid-turn.
    pub fn lift(&self) -> f64 {
        let p = self.pointer.value();
        let near = len(sub(p, self.grab)).min(len(sub(p, mirror(self.grab))));
        (near / FLATTEN).clamp(0., 1.)
    }
    /// Where it is heading, if released.
    pub fn heading(&self) -> Option<Rest> {
        if self.contact.is_some() {
            return None;
        }
        self.to
    }
}

/// The curl for a grab seen at `pointer`: [RADIUS], shrinking to 0 within
/// [FLATTEN] of the turned rest.
pub fn curl_for(grab: Point, pointer: Point) -> Option<Curl> {
    let r = RADIUS * (len(sub(pointer, mirror(grab))) / FLATTEN).clamp(0., 1.);
    Curl::solve(grab, pointer, r)
}

/// Keep a dragged point where the page can go: between its two rests
/// horizontally, and within half a page of the grab vertically.
fn clamp_pointer(grab: Point, p: Point) -> Point {
    Point(
        p.0.clamp(-grab.0, grab.0),
        p.1.clamp(grab.1 - PAGE.1 / 2., grab.1 + PAGE.1 / 2.),
    )
}

#[derive(Default)]
struct Cache {
    image: Option<Image>,
    scale: f64,
    version: u64,
}

/// What the book has cost and done so far.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BookCounters {
    /// Renders of each page (into its cache or directly).
    pub renders: [u64; PAGES],
    /// Cache refreshes and content versions of each page.
    pub refreshes: [u64; PAGES],
    pub versions: [u64; PAGES],
    /// Pages drawn flat from a cache, curled or turned through a mesh, and
    /// directly (no cache), over all frames.
    pub cached_draws: u64,
    pub mesh_draws: u64,
    pub direct_draws: u64,
    pub grabs: u64,
    pub regrabs: u64,
    pub completed: u64,
    pub cancelled: u64,
    pub layouts: u64,
}

/// The book view (page units, spine at x = 0).
pub struct Book {
    pub pages: Vec<BookPage>,
    current: usize,
    turn: Option<Turn>,
    velocity: VelocityTracker,
    inking: Option<PointerId>,
    caches: [Cache; PAGES],
    versions: [u64; PAGES],
    refreshes: [u64; PAGES],
    caching: bool,
    grabs: u64,
    regrabs: u64,
    completed: u64,
    cancelled: u64,
    cached_draws: Cell<u64>,
    mesh_draws: Cell<u64>,
    direct_draws: Cell<u64>,
}

/// The ink each page starts with: written through the M1 pen as real
/// pointer samples, so it is ordinary ink in page units.
fn seed_ink(ink: &mut Ink, page: usize) {
    ink.tool = Tool::Pen;
    let strokes: Vec<Vec<Point>> = match page {
        // A circled "1" near the top right corner and a tick.
        0 => vec![
            (0..=24)
                .map(|i| {
                    let a = i as f64 / 24. * 2.2 * std::f64::consts::PI;
                    Point(206. + 14. * a.cos(), 28. + 12. * a.sin())
                })
                .collect(),
            vec![Point(203., 22.), Point(207., 19.), Point(207., 36.)],
            vec![Point(30., 160.), Point(38., 170.), Point(56., 146.)],
        ],
        // An arrow pointing right, toward the free edge.
        1 => vec![
            vec![Point(120., 170.), Point(170., 172.), Point(214., 170.)],
            vec![Point(204., 162.), Point(216., 170.), Point(204., 178.)],
        ],
        // A big "3" in the lower left.
        _ => vec![vec![
            Point(24., 216.),
            Point(36., 210.),
            Point(46., 216.),
            Point(36., 226.),
            Point(46., 236.),
            Point(36., 244.),
            Point(24., 238.),
        ]],
    };
    // Blue and green: the chart's own pen is red (PALETTE[0]).
    ink.color = PALETTE[if page == 1 { 3 } else { 1 }];
    let identity = Transform {
        offset: Point(0., 0.),
        scale: 1.,
    };
    let mut t = Duration::ZERO;
    for (n, s) in strokes.iter().enumerate() {
        let id = PointerId(900 + n as u64);
        for (i, q) in s.iter().enumerate() {
            let phase = match i {
                0 => PointerPhase::Down,
                _ if i + 1 == s.len() => PointerPhase::Up,
                _ => PointerPhase::Move,
            };
            t += Duration::from_millis(8);
            ink.pointer(
                PointerSample::new(id, PointerKind::Pen, phase, *q),
                identity,
                t,
            );
        }
    }
    ink.color = PALETTE[2];
}

impl Book {
    pub fn new(
        fonts: &[FontId],
        measure: &dyn TextMeasure,
        staff: &Staff,
        music: &[PlacedRun],
        layouts: &mut u64,
    ) -> Result<Book, TextError> {
        let titles = [
            ("Morning Song", "page one · grab the right edge"),
            ("Evening Hymn", "page two · turn me either way"),
            ("Night Round", "page three · the last page"),
        ];
        let mut pages = Vec::new();
        for (i, (title, sub)) in titles.into_iter().enumerate() {
            let page = NotePage::titled(title, sub, fonts, measure, staff, music, layouts)?;
            let mut number = Vec::new();
            Placer {
                measure,
                fonts,
                layouts,
            }
            .place(
                &format!("{}", i + 1),
                10.,
                Point(PAGE.0 / 2. - 3., PAGE.1 - 10.),
                f64::INFINITY,
                0.,
                &mut number,
            )?;
            let mut ink = Ink::new();
            seed_ink(&mut ink, i);
            pages.push(BookPage {
                page,
                number,
                ink,
                renders: Cell::new(0),
            });
        }
        Ok(Book {
            pages,
            current: 0,
            turn: None,
            velocity: VelocityTracker::new(),
            inking: None,
            caches: Default::default(),
            versions: [0; PAGES],
            refreshes: [0; PAGES],
            caching: true,
            grabs: 0,
            regrabs: 0,
            completed: 0,
            cancelled: 0,
            cached_draws: Cell::new(0),
            mesh_draws: Cell::new(0),
            direct_draws: Cell::new(0),
        })
    }

    /// The page on the right (front up) when no turn is under way.
    pub fn current(&self) -> usize {
        self.current
    }
    pub fn turn(&self) -> Option<&Turn> {
        self.turn.as_ref()
    }
    pub fn animating(&self) -> bool {
        // A released turn runs until its frame commits it, even on the
        // frame its track settles.
        self.turn.as_ref().is_some_and(|t| t.contact.is_none())
    }
    pub fn caching(&self) -> bool {
        self.caching
    }
    pub fn set_caching(&mut self, on: bool) {
        self.caching = on;
        if !on {
            self.caches = Default::default();
        }
    }
    pub fn cache(&self, page: usize) -> Option<&Image> {
        self.caches.get(page).and_then(|c| c.image.as_ref())
    }

    pub fn counters(&self, layouts: u64) -> BookCounters {
        let mut renders = [0; PAGES];
        for (r, p) in renders.iter_mut().zip(&self.pages) {
            *r = p.renders();
        }
        BookCounters {
            renders,
            refreshes: self.refreshes,
            versions: self.versions,
            cached_draws: self.cached_draws.get(),
            mesh_draws: self.mesh_draws.get(),
            direct_draws: self.direct_draws.get(),
            grabs: self.grabs,
            regrabs: self.regrabs,
            completed: self.completed,
            cancelled: self.cancelled,
            layouts,
        }
    }

    /// The pages lying flat under a turn (or with none): the turned page
    /// on the left and the page on the right.
    pub fn base(&self) -> (Option<usize>, Option<usize>) {
        let c = self.current;
        match &self.turn {
            Some(t) if t.page == c => (c.checked_sub(1), (c + 1 < PAGES).then_some(c + 1)),
            Some(t) => (t.page.checked_sub(1), Some(c)),
            None => (c.checked_sub(1), Some(c)),
        }
    }

    /// Start turning `page` from `from`, grabbed at page point `grab`.
    fn start(&mut self, page: usize, grab: Point, from: Rest, contact: Option<PointerId>) {
        let rest = match from {
            Rest::Flat => grab,
            Rest::Turned => mirror(grab),
        };
        self.turn = Some(Turn {
            page,
            grab,
            from,
            pointer: Track::new(rest),
            contact: contact.map(|id| (id, Point(0., 0.))),
            to: None,
        });
        self.grabs += 1;
    }

    /// A press on the page in motion: grab the page point under it. The
    /// curl stays the same (the same fold carries the new point to the
    /// pointer) unless the radius would change, in which case the old grab
    /// point moves with the pointer from where it is.
    fn regrab(&mut self, id: PointerId, at: Point, now: Duration) -> bool {
        let Some(t) = self.turn.as_mut() else {
            return false;
        };
        t.pointer.cancel_all(now);
        t.to = None;
        let p = t.pointer.value();
        let old = curl_for(t.grab, p);
        let hit = match old {
            Some(c) => c.hit(at, PAGE).map(|m| {
                // `m.at` is `at`; recover the page point.
                let along = Point(-c.normal.1, c.normal.0);
                let v = sub(at, c.origin);
                let tt = v.0 * along.0 + v.1 * along.1;
                Point(
                    c.origin.0 + c.normal.0 * m.s + along.0 * tt,
                    c.origin.1 + c.normal.1 * m.s + along.1 * tt,
                )
            }),
            None => (Rect(0., 0., PAGE.0, PAGE.1).contains(at)).then_some(at),
        };
        let Some(q) = hit else {
            return false;
        };
        let same = match (old, curl_for(q, at)) {
            (Some(a), Some(b)) => [
                Point(0., 0.),
                Point(PAGE.0, 0.),
                Point(0., PAGE.1),
                Point(PAGE.0, PAGE.1),
            ]
            .iter()
            .all(|k| len(sub(a.map(*k).at, b.map(*k).at)) <= REGRAB_TOLERANCE),
            (None, None) => true,
            _ => false,
        };
        if same && q.0 > 0. {
            // Exact: the new grab point is the page point under the pointer.
            t.grab = q;
            t.pointer = Track::new(at);
            t.contact = Some((id, Point(0., 0.)));
        } else {
            t.contact = Some((id, sub(p, at)));
        }
        self.regrabs += 1;
        true
    }

    /// Release: choose where the page goes and ease it there.
    fn release(&mut self, now: Duration, cancel: bool) {
        let v = self.velocity.velocity();
        let Some(t) = self.turn.as_mut() else {
            return;
        };
        t.contact = None;
        let p = t.pointer.value();
        let to = if cancel {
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
        settle(t, to, if cancel { Point(0., 0.) } else { v }, now);
    }

    /// `Q` / `A`: turn forward or back, as a flick from the edge's middle.
    pub fn flip(&mut self, forward: bool, now: Duration) -> Reply {
        if self.turn.is_some() {
            return handled();
        }
        let grab = Point(PAGE.0, PAGE.1 * 0.62);
        if forward && self.current + 1 < PAGES {
            self.start(self.current, grab, Rest::Flat, None);
        } else if !forward && self.current > 0 {
            self.start(self.current - 1, grab, Rest::Turned, None);
        } else {
            return handled();
        }
        let t = self.turn.as_mut().expect("just started");
        let to = if forward { Rest::Turned } else { Rest::Flat };
        settle(t, to, Point(0., 0.), now);
        moving(true)
    }

    /// Advance the turn; when it reaches rest, the app commits or cancels
    /// it and the book goes idle.
    pub fn frame(&mut self, now: Duration) -> Reply {
        let Some(t) = self.turn.as_mut() else {
            return Reply::default();
        };
        if t.contact.is_some() {
            return Reply::default();
        }
        t.pointer.advance(now);
        if !t.pointer.is_settled() {
            return moving(true);
        }
        let Some(landed) = t.to else {
            return Reply::default();
        };
        let page = t.page;
        let from = t.from;
        self.turn = None;
        if landed == from {
            self.cancelled += 1;
        } else {
            self.completed += 1;
            self.current = match landed {
                Rest::Turned => page + 1,
                Rest::Flat => page,
            };
        }
        moving(false)
    }

    /// Forget the cached images (their GPU context was lost). Content and
    /// state stay; the next refresh renders the caches again.
    pub fn drop_caches(&mut self) {
        self.caches = Default::default();
    }

    /// Bring the page caches up to date for `scale` pixels per page unit.
    /// A page whose ink changed is re-rendered at once; a scale change only
    /// when `settled`. Returns which pages were re-rendered.
    pub fn refresh(
        &mut self,
        offscreen: &mut dyn Offscreen,
        scale: f64,
        settled: bool,
    ) -> Result<[bool; PAGES], OffscreenError> {
        let mut done = [false; PAGES];
        if !self.caching {
            return Ok(done);
        }
        for i in 0..PAGES {
            let c = &self.caches[i];
            let current = c.image.is_some() && c.version == self.versions[i];
            if current && (c.scale == scale || !settled) {
                continue;
            }
            let old = self.caches[i].image.take();
            let image =
                offscreen.paint(PAGE.0, PAGE.1, scale, old, &mut |p| self.pages[i].render(p))?;
            self.caches[i] = Cache {
                image: Some(image),
                scale,
                version: self.versions[i],
            };
            self.refreshes[i] += 1;
            done[i] = true;
        }
        Ok(done)
    }

    fn cached(&self, page: usize) -> Option<&Image> {
        let c = &self.caches[page];
        c.image
            .as_ref()
            .filter(|_| self.caching && c.version == self.versions[page])
    }

    /// A page flat on the right.
    fn draw_flat(&self, p: &mut dyn Painter, page: usize) {
        let r = Rect(0., 0., PAGE.0, PAGE.1);
        match self.cached(page) {
            Some(im) => {
                p.draw_image(im, im.bounds(), r, 1.);
                self.cached_draws.set(self.cached_draws.get() + 1);
            }
            None => {
                render_child(p, &Placement::at(Point(0., 0.), PAGE), &self.pages[page]);
                self.direct_draws.set(self.direct_draws.get() + 1);
            }
        }
    }

    /// A page lying turned on the left: its back, the front showing through
    /// mirrored. Drawn through the same sheet as a turning page (a sharp
    /// fold at the spine).
    fn draw_turned(&self, p: &mut dyn Painter, page: usize) {
        let c = Curl::solve(Point(PAGE.0, 0.), Point(-PAGE.0, 0.), 0.).expect("a fold");
        self.draw_curled(p, page, &c, 0.);
    }

    /// A page under `curl`: the front, then the back on top with its
    /// shading and (when lifted) its shadow.
    fn draw_curled(&self, p: &mut dyn Painter, page: usize, c: &Curl, lift: f64) {
        let Some(im) = self.cached(page) else {
            self.draw_uncached(p, page, c);
            return;
        };
        let tex = im.size().0 / PAGE.0;
        let Sheet {
            front,
            back,
            back_outline,
        } = curl::sheet(c, PAGE, tex);
        if !front.is_empty() {
            p.draw_mesh(im, &front, 1.);
            self.mesh_draws.set(self.mesh_draws.get() + 1);
        }
        if back.is_empty() {
            return;
        }
        let mut layer = Layer::opacity(1.);
        if lift > 0. {
            layer = layer.shadow(Shadow {
                offset: Point(0., 2. * lift),
                blur: 8. * lift,
                color: [0, 0, 0, (70. * lift).round() as u8],
            });
        }
        p.save_layer(&layer);
        p.fill_path(&back_outline, &PAPER.into());
        p.draw_mesh(im, &back, BACK_SHOW);
        self.mesh_draws.set(self.mesh_draws.get() + 1);
        // The fold darkens the back where it turns.
        let n = c.normal;
        let edge = c.silhouette();
        let past = snap_point(plus(c.origin, Point(-n.0 * c.radius, -n.1 * c.radius)));
        if c.radius > 0. {
            p.fill_path(
                &back_outline,
                &Paint::Linear {
                    start: edge,
                    end: past,
                    stops: vec![
                        GradientStop::new(0., [60, 48, 30, 70]),
                        GradientStop::new(0.5, [60, 48, 30, 18]),
                        GradientStop::new(1., [60, 48, 30, 0]),
                    ],
                },
            );
        }
        p.restore();
    }

    /// No cache: the page is drawn flat where it rests nearer, visibly
    /// without the curl, and counted.
    fn draw_uncached(&self, p: &mut dyn Painter, page: usize, c: &Curl) {
        let turned = c.s(Point(PAGE.0 / 2., PAGE.1 / 2.)) > 0.;
        p.save();
        if turned {
            p.fill(Rect(-PAGE.0, 0., PAGE.0, PAGE.1), PAPER);
            p.save_layer(&Layer::opacity(BACK_SHOW));
            p.concat(Affine::scale(-1., 1.));
            render_child(p, &Placement::at(Point(0., 0.), PAGE), &self.pages[page]);
            p.restore();
        } else {
            render_child(p, &Placement::at(Point(0., 0.), PAGE), &self.pages[page]);
        }
        p.restore();
        self.direct_draws.set(self.direct_draws.get() + 1);
    }

    /// The shadow the lifted page casts on the page beneath: a band just
    /// past the cylinder's silhouette.
    fn draw_cast_shadow(&self, p: &mut dyn Painter, c: &Curl, lift: f64) {
        if lift <= 0. {
            return;
        }
        let n = c.normal;
        let start = c.silhouette();
        let w = 10. + 26. * lift;
        let end = snap_point(plus(start, Point(n.0 * w, n.1 * w)));
        // Only the band itself: a gradient clamps to its end colours, so a
        // wider fill would darken everything behind the fold too.
        let along = Point(-n.1, n.0);
        let l = 2. * (PAGE.0 + PAGE.1);
        let side = |q: Point, k: f64| snap_point(plus(q, Point(along.0 * k, along.1 * k)));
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

    fn pointer(&mut self, s: PointerSample, now: Duration) -> Reply {
        let at = s.at;
        let grabbed = self
            .turn
            .as_ref()
            .and_then(|t| t.contact)
            .filter(|(id, _)| *id == s.id);
        match s.phase {
            PointerPhase::Down => {
                if self.turn.as_ref().is_some_and(|t| t.contact.is_some()) {
                    return handled();
                }
                if self.turn.is_some() {
                    if self.regrab(s.id, at, now) {
                        self.velocity.reset();
                        self.velocity.push(at, now);
                        return Reply {
                            capture: true,
                            ..moving(false)
                        };
                    }
                    return handled();
                }
                let c = self.current;
                let on_right = Rect(0., 0., PAGE.0, PAGE.1).contains(at);
                let on_left = Rect(-PAGE.0, 0., PAGE.0, PAGE.1).contains(at);
                if on_right && at.0 >= PAGE.0 - EDGE && c + 1 < PAGES {
                    self.start(c, at, Rest::Flat, Some(s.id));
                } else if on_left && at.0 <= -PAGE.0 + EDGE && c > 0 {
                    self.start(c - 1, mirror(at), Rest::Turned, Some(s.id));
                } else if on_right {
                    let id = Transform {
                        offset: Point(0., 0.),
                        scale: 1.,
                    };
                    let r = self.pages[c].ink.pointer(s, id, now);
                    if r.handled {
                        self.inking = Some(s.id);
                        self.versions[c] += 1;
                    }
                    return Reply {
                        capture: r.handled,
                        ..r
                    };
                } else {
                    return Reply::default();
                }
                self.velocity.reset();
                self.velocity.push(at, now);
                Reply {
                    capture: true,
                    ..moving(false)
                }
            }
            PointerPhase::Move | PointerPhase::Up if grabbed.is_some() => {
                let (_, offset) = grabbed.expect("grabbed");
                self.velocity.push(at, now);
                let t = self.turn.as_mut().expect("grabbed");
                let q = clamp_pointer(t.grab, plus(at, offset));
                t.pointer.set(q, now);
                if s.phase == PointerPhase::Up {
                    self.release(now, false);
                    return moving(true);
                }
                moving(false)
            }
            PointerPhase::Cancel if grabbed.is_some() => {
                self.release(now, true);
                moving(true)
            }
            _ if self.inking == Some(s.id) => {
                let c = self.current;
                let id = Transform {
                    offset: Point(0., 0.),
                    scale: 1.,
                };
                let r = self.pages[c].ink.pointer(s, id, now);
                if matches!(s.phase, PointerPhase::Up | PointerPhase::Cancel) {
                    self.inking = None;
                }
                if r.redraw {
                    self.versions[c] += 1;
                }
                r
            }
            _ => Reply::default(),
        }
    }
}

/// Ease `t` to rest `to` from where it is, starting at the release speed
/// along the way (`v`, page units per second) when it points there.
fn settle(t: &mut Turn, to: Rest, v: Point, now: Duration) {
    let target = t.rest(to);
    t.to = Some(to);
    let p = t.pointer.value();
    let d = sub(target, p);
    let dist = len(d);
    if dist <= 0. {
        t.pointer.set(target, now);
        return;
    }
    let toward = (v.0 * d.0 + v.1 * d.1) / dist;
    let secs =
        (dist / SETTLE_SPEED.max(toward)).clamp(SETTLE_MIN.as_secs_f64(), SETTLE_MAX.as_secs_f64());
    // The curve's initial slope matches the release speed (no velocity
    // jump) up to what a bezier can start with.
    let slope = (toward.max(0.) * secs / dist).min(3.);
    let x1 = 0.3;
    let easing = Easing::CubicBezier(x1, (slope * x1).min(1.), 0.4, 1.);
    t.pointer.cancel_all(now);
    t.pointer
        .animate_to(target, now, Duration::from_secs_f64(secs), easing);
}

impl View for Book {
    fn render(&self, p: &mut dyn Painter) {
        p.fill(
            Rect(-PAGE.0 - 6., -6., 2. * PAGE.0 + 12., PAGE.1 + 12.),
            DESK_BG,
        );
        let (left, right) = self.base();
        if let Some(l) = left {
            self.draw_turned(p, l);
        }
        if let Some(r) = right {
            self.draw_flat(p, r);
        }
        if let Some(t) = &self.turn {
            match t.curl() {
                Some(c) => {
                    let lift = t.lift();
                    self.draw_cast_shadow(p, &c, lift);
                    self.draw_curled(p, t.page, &c, lift);
                }
                None => self.draw_flat(p, t.page),
            }
        }
        // The gutter: a soft shade either side of the spine.
        p.fill_path(
            &Path::rect(Rect(-10., 0., 20., PAGE.1)),
            &Paint::Linear {
                start: Point(-10., 0.),
                end: Point(10., 0.),
                stops: vec![
                    GradientStop::new(0., [0, 0, 0, 0]),
                    GradientStop::new(0.5, SPINE_SHADE),
                    GradientStop::new(1., [0, 0, 0, 0]),
                ],
            },
        );
    }
    fn on_pointer(&mut self, s: PointerSample, now: Duration) -> Reply {
        self.pointer(s, now)
    }
    fn on_key(&mut self, key: &str, now: Duration) -> Reply {
        match key {
            "q" | "Q" => self.flip(true, now),
            "a" | "A" => self.flip(false, now),
            _ => Reply::default(),
        }
    }
    fn on_frame(&mut self, now: Duration) -> Reply {
        self.frame(now)
    }
}

/// The single child of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Leaf;

/// The card: a heading, hints and the book, routed through an M6
/// [Router] so a contact that grabbed the page stays with it.
pub struct BookCard {
    heading: Vec<PlacedRun>,
    hints: Vec<PlacedRun>,
    pub book: Book,
    router: Router<Leaf>,
    layouts: u64,
}

impl BookCard {
    pub fn new(
        fonts: &[FontId],
        measure: &dyn TextMeasure,
        staff: &Staff,
        music: &[PlacedRun],
    ) -> Result<Self, TextError> {
        let mut layouts = 0;
        let mut heading = Vec::new();
        let mut hints = Vec::new();
        {
            let mut placer = Placer {
                measure,
                fonts,
                layouts: &mut layouts,
            };
            placer.place(
                "M7 · Page turn",
                15.,
                Point(14., 26.),
                f64::INFINITY,
                0.,
                &mut heading,
            )?;
            let mut y = 334.;
            for line in [
                "K comes here. Grab a page by its outer edge (corner or",
                "anywhere along it) and drag; the page bends under your",
                "pointer. Let go past the spine, or flick, to turn it;",
                "otherwise it falls back. Grab it again while it moves.",
                "Q turns forward, A back. Write on the right page with",
                "the pen; ink stays on its page.",
            ] {
                y = placer.place(line, 10., Point(30., y), f64::INFINITY, 16., &mut hints)?;
            }
        }
        let book = Book::new(fonts, measure, staff, music, &mut layouts)?;
        Ok(BookCard {
            heading,
            hints,
            book,
            router: Router::new(),
            layouts,
        })
    }

    /// The book in card units.
    pub fn placement(&self) -> Placement {
        Placement::new(
            Affine::scale(SPREAD_SCALE, SPREAD_SCALE).then(Affine::translate(SPINE.0, SPINE.1)),
            Rect(-PAGE.0 - 8., -8., 2. * PAGE.0 + 16., PAGE.1 + 16.),
        )
    }

    pub fn counters(&self) -> BookCounters {
        self.book.counters(self.layouts)
    }

    pub fn animating(&self) -> bool {
        self.book.animating()
    }

    pub fn captures(&self) -> &[(PointerId, Leaf)] {
        self.router.captures()
    }

    /// One event in card units.
    pub fn input(&mut self, event: Event<'_>, now: Duration) -> Reply {
        let children = [(Leaf, self.placement())];
        let BookCard { router, book, .. } = self;
        match event {
            Event::Key(k) => dispatch(book, Event::Key(k), now),
            Event::Frame => book.frame(now),
            e => {
                router
                    .route(e, &children, now, |_, e, t| dispatch(book, e, t))
                    .reply
            }
        }
    }

    /// Cancel every contact the book holds (focus loss).
    pub fn cancel_all(&mut self, template: PointerSample, now: Duration) -> Reply {
        let children = [(Leaf, self.placement())];
        let BookCard { router, book, .. } = self;
        router.cancel_all(template, &children, now, |_, e, t| dispatch(book, e, t))
    }

    /// Pixels per page unit for `scale` pixels per card unit.
    pub fn page_scale(scale: f64) -> f64 {
        scale * SPREAD_SCALE
    }

    /// See [Book::drop_caches].
    pub fn drop_caches(&mut self) {
        self.book.drop_caches()
    }

    pub fn refresh(
        &mut self,
        offscreen: &mut dyn Offscreen,
        scale: f64,
        settled: bool,
    ) -> Result<[bool; PAGES], OffscreenError> {
        self.book
            .refresh(offscreen, Self::page_scale(scale), settled)
    }

    /// Draw the card in card units.
    pub fn render(&self, p: &mut dyn Painter) {
        let card = Path::rounded_rect(Rect(0., 0., BOOK.0, BOOK.1), 10.);
        p.fill_path(&card, &PAPER.into());
        for run in &self.heading {
            run.draw(p, MUTED);
        }
        for run in &self.hints {
            run.draw(p, INK_TEXT);
        }
        render_child(p, &self.placement(), &self.book);
        let b = self.placement().bounds();
        p.stroke_path(
            &Path::rect(b),
            &Stroke::new(0.75),
            &[214, 204, 188, 255].into(),
        );
    }
}
