//! The M6 desk: nested views, as a card below the M5 board.
//!
//! The card shows one **page** (the parent) through a frame. The page holds
//! four children, each a [View] with its own coordinates and clip, placed
//! with a [Placement] and routed with a [Router]:
//!
//! - **Chart** ([ChartPane]): a page of text and notes under its own M3
//!   [Viewport], zoomed and panned independently of the document (wheel or
//!   pinch over it, `+` `-` `0` and the arrows while it has focus, a
//!   captured drag pans it).
//! - **Drawing** ([Pad]): a drag draws a stroke. The contact is captured,
//!   so the stroke continues over the chart, under the note and outside the
//!   card; it is clipped to the pad. `Cancel` drops it; `X` clears the pad
//!   while it has focus.
//! - **Preview** ([Preview]): a second page at half size (a non-trivial
//!   child scale).
//! - **Note** ([Note]): a floating note on top of the chart and the
//!   drawing. A drag moves it (the parent moves its placement), a tap
//!   recolours it, a cancelled drag puts it back.
//!
//! `F` slides the page inside its frame: the children move with it and the
//! frame clips them. A click or press on a child gives it focus (a ring).
//!
//! The chart, drawing and preview are each cached in an M5 offscreen image
//! at device × zoom × child scale. A child that asks for a redraw
//! ([Router::take_dirty]) gets a new version and only its cache is
//! re-rendered; moving the page or the note re-renders nothing. The demo
//! owns all of this policy; the library supplies only [Placement],
//! [render_child] and [Router].
//!
//! Geometry is in card units ([DESK]); children use their own units.

use crate::board::{NotePage, Placer, PAGE};
use crate::chart::Staff;
use stavro_application::nest::{render_child, Router};
use stavro_application::scroll::scroll_easy;
use stavro_application::{
    dispatch, render_offscreen, Event, PointerId, PointerPhase, PointerSample, Reply, View,
};
use stavro_graphics::anim::{Easing, Track};
use stavro_graphics::nest::Placement;
use stavro_graphics::viewport::Viewport;
use stavro_graphics::{
    Affine, FontId, Image, Offscreen, OffscreenError, Painter, Path, PlacedRun, Point, Rect, Rgba,
    Stroke, TextError, TextMeasure, Transform,
};
use std::cell::Cell;
use std::time::Duration;

/// Card size in card units.
pub const DESK: (f64, f64) = (576., 560.);
/// The frame the page shows through (card units); it clips the page.
pub const FRAME: Rect = Rect(12., 42., 552., 504.);
/// How far `F` slides the page to the right (card units).
pub const SLIDE: f64 = 48.;
pub const SLIDE_TIME: Duration = Duration::from_millis(400);

/// The chart pane's placement on the page.
pub const CHART_AT: Point = Point(12., 30.);
pub const CHART_SIZE: (f64, f64) = (300., 300.);
/// The drawing pad's placement on the page.
pub const PAD_AT: Point = Point(324., 30.);
pub const PAD_SIZE: (f64, f64) = (216., 300.);
/// The second-page preview: its origin on the page and its scale.
pub const PREVIEW_AT: Point = Point(12., 363.);
pub const PREVIEW_SCALE: f64 = 0.5;
/// The note's initial origin on the page, and its size.
pub const NOTE_AT: Point = Point(236., 236.);
pub const NOTE_SIZE: (f64, f64) = (140., 72.);
/// Zoom step of `+` and `-` in the chart pane, and its limits.
pub const PANE_ZOOM_STEP: f64 = 1.25;
const PANE_MIN: f64 = 0.5;
const PANE_MAX: f64 = 6.;
const EASE: Duration = Duration::from_millis(200);
/// Arrow-key scroll step in the chart pane.
const PANE_SCROLL: f64 = 30.;
/// A note contact that moves less than this is a tap.
const TAP_SLOP: f64 = 4.;

const PAPER: Rgba = [255, 253, 248, 255];
const PAGE_BG: Rgba = [250, 247, 240, 255];
const FRAME_BG: Rgba = [226, 220, 208, 255];
const PANE_BG: Rgba = [236, 232, 224, 255];
const PAD_BG: Rgba = [255, 255, 255, 255];
const PAD_RULE: Rgba = [214, 226, 240, 255];
const INK: Rgba = [32, 39, 47, 255];
const MUTED: Rgba = [120, 104, 80, 255];
const PALE: Rgba = [214, 204, 188, 255];
const FOCUS: Rgba = [28, 110, 220, 255];
const STROKE_DONE: Rgba = [28, 76, 178, 255];
const STROKE_OPEN: Rgba = [196, 40, 52, 255];
const NOTE_COLOURS: [Rgba; 2] = [[255, 234, 140, 255], [255, 204, 214, 255]];

/// Names the desk's children (paint order: chart, pad, preview, note).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kid {
    Chart,
    Pad,
    Preview,
    Note,
}

impl Kid {
    pub const ALL: [Kid; 4] = [Kid::Chart, Kid::Pad, Kid::Preview, Kid::Note];
    /// The cached children.
    pub const CACHED: [Kid; 3] = [Kid::Chart, Kid::Pad, Kid::Preview];
    pub fn name(self) -> &'static str {
        match self {
            Kid::Chart => "chart",
            Kid::Pad => "pad",
            Kid::Preview => "preview",
            Kid::Note => "note",
        }
    }
    fn slot(self) -> usize {
        match self {
            Kid::Chart => 0,
            Kid::Pad => 1,
            Kid::Preview => 2,
            Kid::Note => 3,
        }
    }
}

/// An independently zoomable chart: a page under its own viewport.
pub struct ChartPane {
    page: NotePage,
    viewport: Viewport,
    drag: Option<(PointerId, Point)>,
    renders: Cell<u64>,
}

/// The pane's resting transform: the page centred near the top.
pub const PANE_HOME: Transform = Transform {
    offset: Point(30., 21.),
    scale: 1.,
};

impl ChartPane {
    pub fn transform(&self) -> Transform {
        self.viewport.transform()
    }
    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }
    pub fn renders(&self) -> u64 {
        self.renders.get()
    }
    pub fn animating(&self) -> bool {
        !self.viewport.is_settled()
    }
    fn zoom(&mut self, anchor: Point, factor: f64, now: Duration) -> Reply {
        let target = self.viewport.target().scale;
        let f = (target * factor).clamp(PANE_MIN, PANE_MAX) / target;
        if self
            .viewport
            .zoom_easy(f, anchor, now, EASE, Easing::EaseOut)
            .is_none()
        {
            return handled();
        }
        moving(true)
    }
}

fn handled() -> Reply {
    Reply {
        handled: true,
        ..Reply::default()
    }
}

/// Handled, redraw, and a frame while `animating`.
fn moving(animating: bool) -> Reply {
    Reply {
        handled: true,
        redraw: true,
        next_frame: animating,
        ..Reply::default()
    }
}

impl View for ChartPane {
    fn render(&self, p: &mut dyn Painter) {
        self.renders.set(self.renders.get() + 1);
        p.fill(Rect(0., 0., CHART_SIZE.0, CHART_SIZE.1), PANE_BG);
        p.save();
        p.transform(self.viewport.transform());
        self.page.render(p);
        p.restore();
    }
    fn on_zoom(&mut self, anchor: Point, factor: f64, now: Duration) -> Reply {
        self.zoom(anchor, factor, now)
    }
    fn on_key(&mut self, key: &str, now: Duration) -> Reply {
        let centre = Point(CHART_SIZE.0 / 2., CHART_SIZE.1 / 2.);
        let scroll = |d: Point| Event::Scroll { delta: d };
        match key {
            "+" | "=" => self.zoom(centre, PANE_ZOOM_STEP, now),
            "-" | "_" => self.zoom(centre, 1. / PANE_ZOOM_STEP, now),
            "0" => {
                if self
                    .viewport
                    .animate_to(PANE_HOME, now, EASE, Easing::EaseOut)
                    .is_none()
                {
                    return handled();
                }
                moving(true)
            }
            "ArrowUp" => dispatch(self, scroll(Point(0., -PANE_SCROLL)), now),
            "ArrowDown" => dispatch(self, scroll(Point(0., PANE_SCROLL)), now),
            "ArrowLeft" => dispatch(self, scroll(Point(-PANE_SCROLL, 0.)), now),
            "ArrowRight" => dispatch(self, scroll(Point(PANE_SCROLL, 0.)), now),
            _ => Reply::default(),
        }
    }
    fn on_scroll(&mut self, delta: Point, now: Duration) -> Reply {
        if scroll_easy(&mut self.viewport, delta, now, EASE, Easing::EaseOut).is_none() {
            return handled();
        }
        moving(true)
    }
    fn on_pan(&mut self, delta: Point, now: Duration) -> Reply {
        self.viewport.pan_by(delta, now);
        moving(false)
    }
    fn on_pointer(&mut self, s: PointerSample, now: Duration) -> Reply {
        match (s.phase, self.drag) {
            (PointerPhase::Down, _) => {
                self.drag = Some((s.id, s.at));
                Reply {
                    handled: true,
                    capture: true,
                    ..Reply::default()
                }
            }
            (PointerPhase::Move, Some((id, last))) if id == s.id => {
                self.drag = Some((id, s.at));
                self.viewport
                    .pan_by(Point(s.at.0 - last.0, s.at.1 - last.1), now);
                moving(false)
            }
            (PointerPhase::Up | PointerPhase::Cancel, Some((id, _))) if id == s.id => {
                self.drag = None;
                handled()
            }
            _ => Reply::default(),
        }
    }
    fn on_frame(&mut self, now: Duration) -> Reply {
        let was = self.animating();
        self.viewport.advance(now);
        if !was {
            return Reply::default();
        }
        moving(self.animating())
    }
}

/// A drawing area. Strokes are in pad units.
pub struct Pad {
    strokes: Vec<Vec<Point>>,
    open: Option<(PointerId, Vec<Point>)>,
    renders: Cell<u64>,
    cancelled: u64,
}

impl Pad {
    pub fn strokes(&self) -> &[Vec<Point>] {
        &self.strokes
    }
    /// The stroke being drawn, if any.
    pub fn open(&self) -> Option<&[Point]> {
        self.open.as_ref().map(|(_, s)| s.as_slice())
    }
    pub fn renders(&self) -> u64 {
        self.renders.get()
    }
    /// Strokes dropped by a cancelled contact.
    pub fn cancelled(&self) -> u64 {
        self.cancelled
    }
}

impl View for Pad {
    fn render(&self, p: &mut dyn Painter) {
        self.renders.set(self.renders.get() + 1);
        p.fill(Rect(0., 0., PAD_SIZE.0, PAD_SIZE.1), PAD_BG);
        let mut y = 24.;
        while y < PAD_SIZE.1 {
            p.line(Point(0., y), Point(PAD_SIZE.0, y), 0.75, PAD_RULE);
            y += 24.;
        }
        for s in &self.strokes {
            p.polyline(s, 3., STROKE_DONE);
        }
        if let Some((_, s)) = &self.open {
            p.polyline(s, 3., STROKE_OPEN);
        }
    }
    fn on_key(&mut self, key: &str, _: Duration) -> Reply {
        if key.eq_ignore_ascii_case("x") {
            self.strokes.clear();
            return moving(false);
        }
        Reply::default()
    }
    fn on_pointer(&mut self, s: PointerSample, _: Duration) -> Reply {
        match (s.phase, &mut self.open) {
            (PointerPhase::Down, open) => {
                *open = Some((s.id, vec![s.at]));
                Reply {
                    handled: true,
                    redraw: true,
                    capture: true,
                    ..Reply::default()
                }
            }
            (PointerPhase::Move, Some((id, pts))) if *id == s.id => {
                pts.push(s.at);
                moving(false)
            }
            (PointerPhase::Up, Some((id, _))) if *id == s.id => {
                if let Some((_, mut pts)) = self.open.take() {
                    if pts.last() != Some(&s.at) {
                        pts.push(s.at);
                    }
                    self.strokes.push(pts);
                }
                moving(false)
            }
            (PointerPhase::Cancel, Some((id, _))) if *id == s.id => {
                self.open = None;
                self.cancelled += 1;
                moving(false)
            }
            _ => Reply::default(),
        }
    }
}

/// The second page, shown at [PREVIEW_SCALE].
pub struct Preview {
    page: NotePage,
    renders: Cell<u64>,
}

impl Preview {
    pub fn renders(&self) -> u64 {
        self.renders.get()
    }
}

impl View for Preview {
    fn render(&self, p: &mut dyn Painter) {
        self.renders.set(self.renders.get() + 1);
        self.page.render(p);
    }
}

/// The floating note. Its position is the parent's; the note reports how
/// far a drag wants to move it.
pub struct Note {
    text: Vec<PlacedRun>,
    colour: usize,
    drag: Option<(PointerId, Point)>,
    /// How far the current drag has moved the note so far.
    dragged: Point,
    /// A move the parent has not applied yet.
    pending: Point,
    renders: Cell<u64>,
    taps: u64,
}

impl Note {
    pub fn colour(&self) -> Rgba {
        NOTE_COLOURS[self.colour]
    }
    pub fn renders(&self) -> u64 {
        self.renders.get()
    }
    pub fn taps(&self) -> u64 {
        self.taps
    }
    fn recolour(&mut self) -> Reply {
        self.colour = (self.colour + 1) % NOTE_COLOURS.len();
        self.taps += 1;
        moving(false)
    }
}

impl View for Note {
    fn render(&self, p: &mut dyn Painter) {
        self.renders.set(self.renders.get() + 1);
        let r = Rect(0., 0., NOTE_SIZE.0, NOTE_SIZE.1);
        p.fill(Rect(3., 3., r.2, r.3), [0, 0, 0, 40]);
        p.fill(r, self.colour());
        p.fill(Rect(0., 0., r.2, 10.), [0, 0, 0, 24]);
        for run in &self.text {
            run.draw(p, INK);
        }
    }
    fn on_click(&mut self, _: Point, _: Duration) -> Reply {
        self.recolour()
    }
    fn on_pointer(&mut self, s: PointerSample, _: Duration) -> Reply {
        match (s.phase, self.drag) {
            (PointerPhase::Down, _) => {
                self.drag = Some((s.id, s.at));
                self.dragged = Point(0., 0.);
                Reply {
                    handled: true,
                    capture: true,
                    ..Reply::default()
                }
            }
            (PointerPhase::Move, Some((id, grab))) if id == s.id => {
                let d = Point(s.at.0 - grab.0, s.at.1 - grab.1);
                self.pending = Point(self.pending.0 + d.0, self.pending.1 + d.1);
                self.dragged = Point(self.dragged.0 + d.0, self.dragged.1 + d.1);
                moving(false)
            }
            (PointerPhase::Up, Some((id, _))) if id == s.id => {
                self.drag = None;
                if self.dragged.0.hypot(self.dragged.1) < TAP_SLOP {
                    // A tap: put back any wobble and recolour.
                    self.pending = Point(
                        self.pending.0 - self.dragged.0,
                        self.pending.1 - self.dragged.1,
                    );
                    return self.recolour();
                }
                handled()
            }
            (PointerPhase::Cancel, Some((id, _))) if id == s.id => {
                // A cancelled drag puts the note back where it started.
                self.drag = None;
                self.pending = Point(
                    self.pending.0 - self.dragged.0,
                    self.pending.1 - self.dragged.1,
                );
                self.dragged = Point(0., 0.);
                moving(false)
            }
            _ => Reply::default(),
        }
    }
}

/// The desk's children.
pub struct Kids {
    pub chart: ChartPane,
    pub pad: Pad,
    pub preview: Preview,
    pub note: Note,
}

impl Kids {
    pub fn view(&self, k: Kid) -> &dyn View {
        match k {
            Kid::Chart => &self.chart,
            Kid::Pad => &self.pad,
            Kid::Preview => &self.preview,
            Kid::Note => &self.note,
        }
    }
    fn view_mut(&mut self, k: Kid) -> &mut dyn View {
        match k {
            Kid::Chart => &mut self.chart,
            Kid::Pad => &mut self.pad,
            Kid::Preview => &mut self.preview,
            Kid::Note => &mut self.note,
        }
    }
}

#[derive(Default)]
struct Cache {
    image: Option<Image>,
    scale: f64,
    version: u64,
}

/// What drawing the desk has cost so far.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DeskCounters {
    /// Renders of each child view (into a cache or directly), in
    /// [Kid::ALL] order.
    pub renders: [u64; 4],
    /// Cache refreshes of the cached children, in [Kid::CACHED] order.
    pub refreshes: [u64; 3],
    /// Content versions (redraw requests) of the cached children.
    pub versions: [u64; 3],
    /// Children drawn from a cache, and directly, over all frames.
    pub cached_draws: u64,
    pub direct_draws: u64,
    /// Text layouts (all at construction).
    pub layouts: u64,
}

/// Which caches a refresh re-rendered, in [Kid::CACHED] order.
pub type DeskRefreshed = [bool; 3];

pub struct Desk {
    heading: Vec<PlacedRun>,
    labels: Vec<PlacedRun>,
    hints: Vec<PlacedRun>,
    pub kids: Kids,
    router: Router<Kid>,
    note_at: Point,
    slide: Track<f64>,
    caches: [Cache; 3],
    versions: [u64; 3],
    refreshes: [u64; 3],
    caching: bool,
    layouts: u64,
    cached_draws: Cell<u64>,
    direct_draws: Cell<u64>,
}

impl Desk {
    pub fn new(
        fonts: &[FontId],
        measure: &dyn TextMeasure,
        staff: &Staff,
        music: &[PlacedRun],
    ) -> Result<Self, TextError> {
        let mut layouts = 0;
        let mut placer = Placer {
            measure,
            fonts,
            layouts: &mut layouts,
        };
        let mut heading = Vec::new();
        placer.place(
            "M6 · Nested views",
            15.,
            Point(14., 26.),
            f64::INFINITY,
            0.,
            &mut heading,
        )?;
        let mut labels = Vec::new();
        for (text, at) in [
            (
                "Chart: wheel or pinch zooms, drag pans",
                Point(CHART_AT.0, 22.),
            ),
            ("Drawing: drag draws (captured)", Point(PAD_AT.0, 22.)),
            ("Page 2 preview", Point(PREVIEW_AT.0, PREVIEW_AT.1 - 8.)),
        ] {
            placer.place(text, 9., at, f64::INFINITY, 0., &mut labels)?;
        }
        let mut hints = Vec::new();
        let mut y = 386.;
        for line in [
            "D comes here; F moves this page and its children.",
            "Click or press a pane to focus it; keys go there:",
            "the chart takes + - 0 and arrows, the drawing X.",
            "The note floats on top: drag it, tap to recolour.",
            "Each pane is cached; only the one that changes",
            "is drawn again.",
        ] {
            y = placer.place(line, 10., Point(156., y), f64::INFINITY, 16., &mut hints)?;
        }
        let mut note_text = Vec::new();
        placer.place(
            "Floating note",
            12.,
            Point(10., 30.),
            f64::INFINITY,
            0.,
            &mut note_text,
        )?;
        placer.place(
            "drag me · tap recolours",
            9.,
            Point(10., 50.),
            f64::INFINITY,
            0.,
            &mut note_text,
        )?;
        let chart_page = NotePage::titled(
            "Evening Hymn",
            "zoom me: my own viewport",
            fonts,
            measure,
            staff,
            music,
            &mut layouts,
        )?;
        let second = NotePage::titled(
            "Page 2 · Morning Song",
            "a preview at half size",
            fonts,
            measure,
            staff,
            music,
            &mut layouts,
        )?;
        Ok(Desk {
            heading,
            labels,
            hints,
            kids: Kids {
                chart: ChartPane {
                    page: chart_page,
                    viewport: Viewport::new(PANE_HOME),
                    drag: None,
                    renders: Cell::new(0),
                },
                pad: Pad {
                    strokes: Vec::new(),
                    open: None,
                    renders: Cell::new(0),
                    cancelled: 0,
                },
                preview: Preview {
                    page: second,
                    renders: Cell::new(0),
                },
                note: Note {
                    text: note_text,
                    colour: 0,
                    drag: None,
                    dragged: Point(0., 0.),
                    pending: Point(0., 0.),
                    renders: Cell::new(0),
                    taps: 0,
                },
            },
            router: Router::new(),
            note_at: NOTE_AT,
            slide: Track::new(0.),
            caches: Default::default(),
            versions: [0; 3],
            refreshes: [0; 3],
            caching: true,
            layouts,
            cached_draws: Cell::new(0),
            direct_draws: Cell::new(0),
        })
    }

    /// The page in card units: moved by the slide, clipped to its size.
    pub fn page_placement(&self) -> Placement {
        Placement::at(
            Point(FRAME.0 + self.slide.value(), FRAME.1),
            (FRAME.2, FRAME.3),
        )
    }

    /// Each child and its placement on the page, back to front.
    pub fn children(&self) -> [(Kid, Placement); 4] {
        [
            (Kid::Chart, Placement::at(CHART_AT, CHART_SIZE)),
            (Kid::Pad, Placement::at(PAD_AT, PAD_SIZE)),
            (
                Kid::Preview,
                Placement::new(
                    Affine::scale(PREVIEW_SCALE, PREVIEW_SCALE)
                        .then(Affine::translate(PREVIEW_AT.0, PREVIEW_AT.1)),
                    Rect(0., 0., PAGE.0, PAGE.1),
                ),
            ),
            (Kid::Note, Placement::at(self.note_at, NOTE_SIZE)),
        ]
    }

    pub fn placement(&self, k: Kid) -> Placement {
        self.children()[k.slot()].1
    }

    /// A child's placement in card units (page placement composed in).
    pub fn placement_in_card(&self, k: Kid) -> Placement {
        let c = self.placement(k);
        Placement::new(c.to_parent.then(self.page_placement().to_parent), c.clip)
    }

    pub fn focus(&self) -> Option<Kid> {
        self.router.focus()
    }
    pub fn set_focus(&mut self, k: Option<Kid>) {
        self.router.set_focus(k);
    }
    /// Captured contacts and their children.
    pub fn captures(&self) -> &[(PointerId, Kid)] {
        self.router.captures()
    }
    pub fn note_at(&self) -> Point {
        self.note_at
    }
    pub fn slide(&self) -> f64 {
        self.slide.value()
    }
    pub fn caching(&self) -> bool {
        self.caching
    }
    /// Caches on (the default) or off (children drawn directly).
    pub fn set_caching(&mut self, on: bool) {
        self.caching = on;
        if !on {
            self.caches = Default::default();
        }
    }
    /// The cached image of a cached child, if any.
    pub fn cache(&self, k: Kid) -> Option<&Image> {
        Kid::CACHED
            .iter()
            .position(|c| *c == k)
            .and_then(|i| self.caches[i].image.as_ref())
    }

    pub fn counters(&self) -> DeskCounters {
        DeskCounters {
            renders: [
                self.kids.chart.renders(),
                self.kids.pad.renders(),
                self.kids.preview.renders(),
                self.kids.note.renders(),
            ],
            refreshes: self.refreshes,
            versions: self.versions,
            cached_draws: self.cached_draws.get(),
            direct_draws: self.direct_draws.get(),
            layouts: self.layouts,
        }
    }

    pub fn animating(&self) -> bool {
        !self.slide.is_settled() || self.kids.chart.animating()
    }

    /// `F`: slide the page inside its frame, or back.
    pub fn toggle_slide(&mut self, now: Duration) -> Reply {
        let target = if self.slide.target() > 0. { 0. } else { SLIDE };
        self.slide
            .animate_to(target, now, SLIDE_TIME, Easing::EaseInOut);
        moving(true)
    }

    /// One event in card coordinates. Positional input outside the frame
    /// reaches no child unless a child holds the contact. Returns the
    /// child's reply; unhandled input is the caller's.
    pub fn input(&mut self, event: Event<'_>, now: Duration) -> Reply {
        let page = self.page_placement();
        let inside = |p: Point| FRAME.contains(p) && page.hit(p).is_some();
        let to_page = |p: Point| page.to_child(p).unwrap_or(p);
        let mut pts = Vec::new();
        let mapped = match event {
            Event::Pointer(s) => {
                if self.router.captured(s.id).is_none() && !inside(s.at) {
                    return Reply::default();
                }
                Event::Pointer(PointerSample {
                    at: to_page(s.at),
                    ..s
                })
            }
            Event::Click(at) if inside(at) => Event::Click(to_page(at)),
            Event::Zoom { anchor, factor } if inside(anchor) => Event::Zoom {
                anchor: to_page(anchor),
                factor,
            },
            Event::Click(_) | Event::Zoom { .. } => return Reply::default(),
            Event::Predicted { id, points } => {
                pts.extend(points.iter().map(|p| to_page(*p)));
                Event::Predicted { id, points: &pts }
            }
            other => other,
        };
        let children = self.children();
        let Desk { router, kids, .. } = self;
        let routed = router.route(mapped, &children, now, |k, e, t| {
            dispatch(kids.view_mut(k), e, t)
        });
        self.settle_children();
        routed.reply
    }

    /// Cancel every contact a child holds (focus loss).
    pub fn cancel_all(&mut self, template: PointerSample, now: Duration) -> Reply {
        let children = self.children();
        let page = self.page_placement();
        let template = PointerSample {
            at: page.to_child(template.at).unwrap_or(template.at),
            ..template
        };
        let Desk { router, kids, .. } = self;
        let r = router.cancel_all(template, &children, now, |k, e, t| {
            dispatch(kids.view_mut(k), e, t)
        });
        self.settle_children();
        r
    }

    /// Apply the note's move and turn redraw requests into new versions of
    /// the cached children.
    fn settle_children(&mut self) {
        let d = std::mem::replace(&mut self.kids.note.pending, Point(0., 0.));
        self.note_at = Point(self.note_at.0 + d.0, self.note_at.1 + d.1);
        for k in self.router.take_dirty() {
            if let Some(i) = Kid::CACHED.iter().position(|c| *c == k) {
                self.versions[i] += 1;
            }
        }
    }

    pub fn frame(&mut self, now: Duration) -> Reply {
        let was = !self.slide.is_settled();
        self.slide.advance(now);
        let r = Reply {
            handled: was,
            redraw: was,
            next_frame: !self.slide.is_settled(),
            ..Reply::default()
        };
        let kids = self.input(Event::Frame, now);
        r.merge(kids)
    }

    /// The scale each cached child's pixels need for `scale` pixels per
    /// card unit.
    fn kid_scale(&self, k: Kid, scale: f64) -> f64 {
        scale * self.placement(k).to_parent.determinant().abs().sqrt()
    }

    /// Forget the cached images (their GPU context was lost). Content and
    /// state stay; the next refresh renders the caches again.
    pub fn drop_caches(&mut self) {
        self.caches = Default::default();
    }

    /// Bring the caches up to date for drawing at `scale` pixels per card
    /// unit. A child whose content changed is re-rendered at once; a scale
    /// change only when `settled`. Old images are recycled.
    pub fn refresh(
        &mut self,
        offscreen: &mut dyn Offscreen,
        scale: f64,
        settled: bool,
    ) -> Result<DeskRefreshed, OffscreenError> {
        let mut done = [false; 3];
        if !self.caching {
            return Ok(done);
        }
        for (i, k) in Kid::CACHED.into_iter().enumerate() {
            let ks = self.kid_scale(k, scale);
            let c = &self.caches[i];
            let current = c.image.is_some() && c.version == self.versions[i];
            if current && (c.scale == ks || !settled) {
                continue;
            }
            let clip = self.placement(k).clip;
            let old = self.caches[i].image.take();
            let image = render_offscreen(offscreen, self.kids.view(k), clip.2, clip.3, ks, old)?;
            self.caches[i] = Cache {
                image: Some(image),
                scale: ks,
                version: self.versions[i],
            };
            self.refreshes[i] += 1;
            done[i] = true;
        }
        Ok(done)
    }

    /// Draw the card in card units.
    pub fn render(&self, p: &mut dyn Painter) {
        let card = Path::rounded_rect(Rect(0., 0., DESK.0, DESK.1), 10.);
        p.fill_path(&card, &PAPER.into());
        for run in &self.heading {
            run.draw(p, MUTED);
        }
        p.save();
        p.clip(FRAME);
        p.fill(FRAME, FRAME_BG);
        let page = self.page_placement();
        page.enter(p);
        p.fill(page.clip, PAGE_BG);
        for run in &self.labels {
            run.draw(p, MUTED);
        }
        for run in &self.hints {
            run.draw(p, INK);
        }
        for (k, pl) in self.children() {
            if k == Kid::Note {
                continue;
            }
            self.draw_kid(p, k, &pl);
            p.stroke_path(&Path::rect(pl.bounds()), &Stroke::new(0.75), &PALE.into());
        }
        if let Some(k) = self.router.focus().filter(|k| *k != Kid::Note) {
            let Rect(x, y, w, h) = self.placement(k).bounds();
            p.stroke_path(
                &Path::rect(Rect(x - 2.5, y - 2.5, w + 5., h + 5.)),
                &Stroke::new(2.),
                &FOCUS.into(),
            );
        }
        render_child(p, &self.placement(Kid::Note), &self.kids.note);
        p.restore();
        p.stroke_path(&Path::rect(FRAME), &Stroke::new(1.), &PALE.into());
    }

    /// One cached child: its image if it shows the current content, else
    /// a direct render. Either way under its placement and clip.
    fn draw_kid(&self, p: &mut dyn Painter, k: Kid, pl: &Placement) {
        let i = k.slot();
        let cached = Kid::CACHED
            .get(i)
            .filter(|_| self.caching)
            .and_then(|_| {
                self.caches[i]
                    .image
                    .as_ref()
                    .map(|im| (im, self.caches[i].version))
            })
            .filter(|(_, v)| *v == self.versions[i]);
        match cached {
            Some((image, _)) => {
                p.save();
                pl.enter(p);
                p.draw_image(image, image.bounds(), pl.clip, 1.);
                p.restore();
                self.cached_draws.set(self.cached_draws.get() + 1);
            }
            None => {
                render_child(p, pl, self.kids.view(k));
                self.direct_draws.set(self.direct_draws.get() + 1);
            }
        }
    }
}
