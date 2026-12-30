//! The M7 acceptance suite for the page curl, run headless on every target
//! (the demo binary on Linux, Windows and macOS, the native macOS app
//! through the FFI, and inside the wasm build in the browser). It drives
//! the real chart and its book card ([crate::book]) through the chart's own
//! [stavro_application::View] entry points, in view coordinates, on a
//! controlled clock, as a host does; geometry comes from the recorder
//! (exactly what the painter was asked to draw) and pixels from the CPU
//! raster.
//!
//! - **The grabbed point follows the pointer**: after every sample of a
//!   drag, the grabbed page point, located in the recorded mesh (texture
//!   coordinates, barycentric) and mapped through the recorded transform,
//!   lies within [CHORD_TOLERANCE] page units of the pointer in view
//!   units. The curl model maps it exactly (1e-9).
//! - **A pause holds still**: frames and repeated samples at one place
//!   change no recorded op and request no frame.
//! - **Reversal does not jump**: the drag turns back; every step moves the
//!   page's corners by at most [JUMP_RATIO] times the pointer's step.
//! - **Complete or cancel**: release at four positions times five
//!   velocities, forward, and back from the turned side.
//! - **Grab again during automatic motion** (a `Q` turn and a released
//!   drag): the page does not move on the press and follows from there.
//! - **Front and back orientation** (the back is mirrored), **page order**
//!   over `Q Q Q A A A`, and **shadows** (a layer shadow under the lifted
//!   back, a cast shadow starting at the silhouette, moving with the curl).
//! - **Ink at device scales 1, 1.25 and 2**: the flat page's cache agrees
//!   with a direct render, the curled page shows its ink where the curl
//!   puts it, and a stroke stays on its page through turns.
//! - **Static content is reused**: no page renders or refreshes during a
//!   turn; the turning page is drawn as meshes over its cache.
//! - **Idle**: no frames are asked for in the 2 s after a turn.
//! - **Reference capture** of the book mid-turn against
//!   `assets/reference/m7-curl.png` (the M4 tolerance).

use crate::board::PAGE;
use crate::book::{mirror, BookCard, BOOK, PAGES, REGRAB_TOLERANCE, SPREAD_SCALE};
use crate::chart::{ChartConfig, FixtureChart, IPAD_PORTRAIT};
use crate::curl::{Face, CHORD_TOLERANCE};
use crate::images_check::{agrees, scale_rect, DEVICE_SCALES};
use crate::ink::PALETTE;
use crate::paths_check::{Tolerance, REFERENCE_TOL};
use serde_json::{json, Value};
use stavro_application::{
    dispatch, Event, PointerId, PointerKind, PointerPhase, PointerSample, Reply,
};
use stavro_graphics::recording::{states, Op, Surface};
use stavro_graphics::{Affine, Image, Mesh, Paint, Painter, Point, Rect, Rgba};
use stavro_graphics_skia::{decode_image, FontBook, OffscreenPool, Pixels, RasterSurface};
use std::time::{Duration, Instant};

macro_rules! ensure {
    ($cond:expr, $($fmt:tt)+) => {
        let ok: bool = $cond;
        if !ok {
            return Err(format!($($fmt)+));
        }
    };
}

/// The committed reference capture of the book mid-turn, device scale 1.
pub const REFERENCE_PNG: &[u8] = include_bytes!("../../assets/reference/m7-curl.png");
const FRAME_DT: Duration = Duration::from_millis(16);
const WHITE: Rgba = [255, 255, 255, 255];
/// Bound on how far the page's corners move per pointer step, as a
/// multiple of the step. The fold turns the far corners about the
/// grabbed point, so they move up to about four times further than the
/// pointer (3.8 measured on the test path); a jump of half a page in one
/// 8-unit step would be 15.
pub const JUMP_RATIO: f64 = 8.;
/// Where the tests grab the right page: in its edge band, low on the page.
const GRAB: Point = Point(PAGE.0 - 6., PAGE.1 * 0.72);
/// Release positions (pointer x, page units) and velocities (page units
/// per second) of the complete/cancel table.
const RELEASE_X: [f64; 4] = [0.7 * PAGE.0, 0.2 * PAGE.0, -0.2 * PAGE.0, -0.7 * PAGE.0];
const RELEASE_V: [f64; 5] = [-900., -200., 0., 200., 900.];
/// The fixed curl of the reference capture and the pixel checks: page 0
/// grabbed at its lower edge, held here.
const REF_GRAB: Point = Point(PAGE.0 - 4., PAGE.1 * 0.8);
const REF_AT: Point = Point(PAGE.0 * 0.3, PAGE.1 * 0.55);

const PAGE_CORNERS: [Point; 4] = [
    Point(0., 0.),
    Point(PAGE.0, 0.),
    Point(0., PAGE.1),
    Point(PAGE.0, PAGE.1),
];

fn chart(fonts: &FontBook) -> Result<FixtureChart, String> {
    FixtureChart::new(&ChartConfig::bundled(IPAD_PORTRAIT.1, 16.), fonts).map_err(|e| e.to_string())
}

fn card(c: &FixtureChart) -> Result<&BookCard, String> {
    c.book().ok_or_else(|| "the chart has no book".into())
}

fn card_mut(c: &mut FixtureChart) -> Result<&mut BookCard, String> {
    c.book_mut().ok_or_else(|| "the chart has no book".into())
}

/// Frames until the chart rests; returns the frames run.
fn settle(c: &mut FixtureChart, now: &mut Duration) -> Result<u32, String> {
    let mut n = 0;
    while c.animating() {
        ensure!(n < 400, "the chart did not come to rest");
        *now += FRAME_DT;
        dispatch(c, Event::Frame, *now);
        n += 1;
    }
    Ok(n)
}

/// The chart eased to the book (`K`) at 100%.
fn at_book(fonts: &FontBook) -> Result<(FixtureChart, Duration), String> {
    let mut c = chart(fonts)?;
    let mut now = Duration::from_secs(1);
    let r = dispatch(&mut c, Event::Key("k"), now);
    ensure!(r.handled, "K was not handled");
    settle(&mut c, &mut now)?;
    ensure!(
        c.viewport().transform().scale == 1.,
        "the book is not at 100%"
    );
    Ok((c, now))
}

/// Book (page) units to card units.
fn card_of(c: &FixtureChart) -> Result<Affine, String> {
    Ok(card(c)?.placement().to_parent)
}

/// A book point in view units.
fn view_of(c: &FixtureChart, p: Point) -> Result<Point, String> {
    Ok(c.book_to_view().apply(card_of(c)?.apply(p)))
}

/// View units per book unit.
fn view_per_page(c: &FixtureChart) -> f64 {
    c.book_placement().1 * SPREAD_SCALE * c.viewport().transform().scale
}

/// A finger sample at book point `at`.
fn ptr(
    c: &mut FixtureChart,
    id: u64,
    phase: PointerPhase,
    at: Point,
    now: Duration,
) -> Result<Reply, String> {
    ptr_as(c, PointerKind::Touch, id, phase, at, now)
}

fn ptr_as(
    c: &mut FixtureChart,
    kind: PointerKind,
    id: u64,
    phase: PointerPhase,
    at: Point,
    now: Duration,
) -> Result<Reply, String> {
    let v = view_of(c, at)?;
    let s = PointerSample::new(PointerId(id), kind, phase, v);
    Ok(dispatch(c, Event::Pointer(s), now))
}

fn dist(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    Point(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// The turn's pointer, in book units.
fn turn_at(c: &FixtureChart) -> Result<Point, String> {
    Ok(card(c)?
        .book
        .turn()
        .ok_or("no turn in progress")?
        .pointer
        .value())
}

/// Where each page corner is seen now (empty with no turn).
fn corners(c: &FixtureChart) -> Result<Vec<Point>, String> {
    let Some(t) = card(c)?.book.turn() else {
        return Ok(Vec::new());
    };
    Ok(match t.curl() {
        Some(k) => PAGE_CORNERS.iter().map(|q| k.map(*q).at).collect(),
        None => PAGE_CORNERS.to_vec(),
    })
}

fn corner_move(a: &[Point], b: &[Point]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(p, q)| dist(*p, *q))
        .fold(0., f64::max)
}

/// The card's ops in view units (the chart's zoom applied).
fn record(c: &FixtureChart) -> Result<Vec<Op>, String> {
    let mut s = Surface::default();
    {
        let mut p = s.painter();
        p.concat(c.book_to_view());
        card(c)?.render(&mut p);
    }
    Ok(s.ops)
}

/// Bring the caches up to date as a host does before drawing.
fn refresh(
    c: &mut FixtureChart,
    pool: &mut OffscreenPool,
    fonts: &FontBook,
    device: f64,
) -> Result<(), String> {
    c.refresh_caches(&mut pool.raster(fonts), device)
        .map(|_| ())
        .map_err(|e| format!("offscreen: {e}"))
}

/// Where texture point `t` (book units) of `page` is drawn, in view units:
/// located in the last recorded mesh of that page's cache covering it.
fn locate_drawn(ops: &[Op], page: &Image, t: Point) -> Option<(Point, usize)> {
    let tex = page.size().0 / PAGE.0;
    let st = states(ops);
    let mut found = None;
    for (i, op) in ops.iter().enumerate() {
        if let Op::Mesh(im, mesh, _) = op {
            if im.id() != page.id() {
                continue;
            }
            if let Some(p) = mesh.locate(Point(t.0 * tex, t.1 * tex)) {
                found = Some((st[i].matrix.apply(p), i));
            }
        }
    }
    found
}

fn meshes<'a>(ops: &'a [Op], page: &Image) -> Vec<&'a Mesh> {
    ops.iter()
        .filter_map(|op| match op {
            Op::Mesh(im, m, _) if im.id() == page.id() => Some(m),
            _ => None,
        })
        .collect()
}

fn page_image(c: &FixtureChart, page: usize) -> Result<Image, String> {
    card(c)?
        .book
        .cache(page)
        .cloned()
        .ok_or_else(|| format!("page {page} has no cache"))
}

/// Grab the right page at [GRAB] and follow a path out and back: the
/// grabbed point stays under the pointer, a pause holds still, and the
/// reversal does not jump.
fn follow(fonts: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_book(fonts)?;
    let mut pool = OffscreenPool::new();
    refresh(&mut c, &mut pool, fonts, 1.)?;
    let page = page_image(&c, 0)?;
    let k = view_per_page(&c);
    let r = ptr(&mut c, 1, PointerPhase::Down, GRAB, now)?;
    ensure!(r.capture, "the edge press did not capture");
    ensure!(
        card(&c)?.book.turn().is_some(),
        "the edge press did not grab the page"
    );
    // Out to the left and up, then back right and down: steps of 8 units.
    let out: Vec<Point> = (1..=40)
        .map(|i| Point(GRAB.0 - 8. * i as f64, GRAB.1 - 1.5 * i as f64))
        .collect();
    let turn = *out.last().expect("a path");
    let back: Vec<Point> = (1..=24)
        .map(|i| Point(turn.0 + 8. * i as f64, turn.1 + 2. * i as f64))
        .collect();
    let (mut worst_view, mut worst_model) = (0f64, 0f64);
    let (mut worst_ratio, mut reversal_ratio) = (0f64, 0f64);
    let mut faces = [0u32; 2];
    let mut last_corners = corners(&c)?;
    let mut last_at = GRAB;
    for (n, at) in out.iter().chain(&back).enumerate() {
        now += FRAME_DT;
        ptr(&mut c, 1, PointerPhase::Move, *at, now)?;
        let t = card(&c)?.book.turn().ok_or("the turn ended mid-drag")?;
        ensure!(
            dist(t.pointer.value(), *at) < 1e-9,
            "the page's pointer is {:?}, not {at:?}",
            t.pointer.value()
        );
        let grab = t.grab;
        if let Some(curl) = t.curl() {
            let m = curl.map(grab);
            worst_model = worst_model.max(dist(m.at, *at));
            faces[usize::from(m.face == Face::Back)] += 1;
        }
        let ops = record(&c)?;
        let (drawn, _) = locate_drawn(&ops, &page, grab)
            .ok_or_else(|| format!("the grabbed point is not drawn at step {n}"))?;
        let want = view_of(&c, *at)?;
        worst_view = worst_view.max(dist(drawn, want));
        let now_corners = corners(&c)?;
        let ratio = corner_move(&last_corners, &now_corners) / dist(last_at, *at);
        worst_ratio = worst_ratio.max(ratio);
        if n == out.len() {
            reversal_ratio = ratio;
        }
        last_corners = now_corners;
        last_at = *at;
        if n + 1 == out.len() {
            // The pause, at the far point: frames pass and the same sample
            // repeats; nothing moves and no frame is asked for.
            let before = record(&c)?;
            let mut requested = 0;
            for i in 0..30 {
                now += FRAME_DT;
                let r = if i % 3 == 0 {
                    ptr(&mut c, 1, PointerPhase::Move, *at, now)?
                } else {
                    dispatch(&mut c, Event::Frame, now)
                };
                requested += u32::from(r.next_frame);
            }
            ensure!(requested == 0, "{requested} frames asked for in a pause");
            ensure!(record(&c)? == before, "the page moved during the pause");
        }
    }
    let tol_view = CHORD_TOLERANCE * k + 1e-6;
    ensure!(
        worst_model < 1e-9,
        "the curl puts the grabbed point {worst_model} from the pointer"
    );
    ensure!(
        worst_view <= tol_view,
        "the drawn grabbed point is {worst_view} view units from the pointer (allowed {tol_view})"
    );
    // A point grabbed at the edge goes over onto the flap at once.
    ensure!(
        faces[1] > 0,
        "the drag never took the grabbed point over the fold: {faces:?}"
    );
    ensure!(
        worst_ratio <= JUMP_RATIO,
        "a step moved the corners {worst_ratio} times the pointer's step"
    );
    now += FRAME_DT;
    ptr(&mut c, 1, PointerPhase::Up, last_at, now)?;
    settle(&mut c, &mut now)?;
    Ok(json!({
        "samples": out.len() + back.len(),
        "tolerance_page_units": CHORD_TOLERANCE,
        "max_error_view": worst_view,
        "max_error_page": worst_view / k,
        "model_error_page": worst_model,
        "samples_front_back": faces,
        "pause": { "frames": 30, "moved": false, "frames_requested": 0 },
        "max_corner_step_ratio": worst_ratio,
        "reversal_corner_step_ratio": reversal_ratio,
        "allowed_ratio": JUMP_RATIO,
    }))
}

/// Drag the page grabbed at `grab` (book units, contact `id`) to `x`
/// (keeping its height), arriving at `v` units per second, and release.
fn throw(
    c: &mut FixtureChart,
    now: &mut Duration,
    id: u64,
    grab: Point,
    x: f64,
    v: f64,
) -> Result<(), String> {
    let r = ptr(c, id, PointerPhase::Down, grab, *now)?;
    ensure!(r.capture, "the press at {grab:?} did not grab");
    // The run-up: 7 samples at `v` end the drag (the velocity window).
    let run = 6;
    let start = Point(x - v * FRAME_DT.as_secs_f64() * run as f64, grab.1);
    for i in 1..=12 {
        *now += FRAME_DT;
        ptr(
            c,
            id,
            PointerPhase::Move,
            lerp(grab, start, i as f64 / 12.),
            *now,
        )?;
    }
    if v == 0. {
        for _ in 0..8 {
            *now += FRAME_DT;
            ptr(c, id, PointerPhase::Move, start, *now)?;
        }
    }
    for i in 1..=run {
        *now += FRAME_DT;
        let at = Point(start.0 + v * FRAME_DT.as_secs_f64() * i as f64, grab.1);
        let phase = if i == run {
            PointerPhase::Up
        } else {
            PointerPhase::Move
        };
        ptr(c, id, phase, at, *now)?;
    }
    Ok(())
}

/// The application's decision over release positions and velocities.
fn release(fonts: &FontBook) -> Result<Value, String> {
    let mut rows = Vec::new();
    for back in [false, true] {
        for x in RELEASE_X {
            for v in RELEASE_V {
                let (mut c, mut now) = at_book(fonts)?;
                let grab = if back {
                    // Turn page 0 over first, then grab it on the left.
                    dispatch(&mut c, Event::Key("q"), now);
                    settle(&mut c, &mut now)?;
                    mirror(GRAB)
                } else {
                    GRAB
                };
                let first = card(&c)?.book.current();
                // Forward drags move left from the right edge; backward
                // drags mirror them.
                let (x, v) = if back { (-x, -v) } else { (x, v) };
                throw(&mut c, &mut now, 10, grab, x, v)?;
                let frames = settle(&mut c, &mut now)?;
                let turned = if v.abs() > crate::book::FLICK {
                    // Forward: a flick left completes, right cancels.
                    (v < 0.) != back
                } else {
                    (x < 0.) != back
                };
                let want = if turned {
                    if back {
                        first - 1
                    } else {
                        first + 1
                    }
                } else {
                    first
                };
                let got = card(&c)?.book.current();
                let n = card(&c)?.counters();
                let pass = got == want && card(&c)?.book.turn().is_none();
                rows.push(json!({
                    "direction": if back { "back" } else { "forward" },
                    "release_x": x, "velocity": v,
                    "expected": if turned { "complete" } else { "cancel" },
                    "page_before": first, "page_after": got,
                    "completed": n.completed, "cancelled": n.cancelled,
                    "settle_frames": frames, "pass": pass,
                }));
                ensure!(
                    pass,
                    "{} release at x {x} with v {v}: page {got}, expected {want}",
                    if back { "back" } else { "forward" }
                );
            }
        }
    }
    Ok(json!({ "flick": crate::book::FLICK, "cases": rows }))
}

/// Grab the page again while it moves on its own: a `Q` turn, and a drag
/// released past the spine. The press moves nothing; the page then
/// follows the new contact and the app's decision applies to it.
fn regrab(fonts: &FontBook) -> Result<Value, String> {
    let mut rows = Vec::new();
    for case in ["q turn, grabbed point", "q turn, mid page", "released drag"] {
        let (mut c, mut now) = at_book(fonts)?;
        if case == "released drag" {
            throw(&mut c, &mut now, 20, GRAB, -0.3 * PAGE.0, 0.)?;
        } else {
            dispatch(&mut c, Event::Key("q"), now);
        }
        // Into the automatic motion.
        for _ in 0..6 {
            now += FRAME_DT;
            dispatch(&mut c, Event::Frame, now);
        }
        ensure!(
            card(&c)?.animating(),
            "{case}: the page is not moving on its own"
        );
        let before = corners(&c)?;
        let t = card(&c)?.book.turn().ok_or("no turn")?;
        let curl = t.curl().ok_or("the moving page is flat")?;
        let press = if case == "q turn, mid page" {
            let m = curl.map(Point(PAGE.0 * 0.55, PAGE.1 * 0.5));
            let top = curl.hit(m.at, PAGE).ok_or("mid page not hit")?;
            ensure!((top.s - m.s).abs() < 1e-9, "{case}: mid page is covered");
            m.at
        } else {
            t.pointer.value()
        };
        let regrabs = card(&c)?.counters().regrabs;
        // The press lands on the frame on screen (same timestamp); a later
        // one also sees the motion since.
        let r = ptr(&mut c, 21, PointerPhase::Down, press, now)?;
        ensure!(r.capture, "{case}: the press did not capture");
        ensure!(
            card(&c)?.counters().regrabs == regrabs + 1,
            "{case}: not counted as a re-grab"
        );
        let held = corners(&c)?;
        let jump = corner_move(&before, &held);
        ensure!(
            jump <= REGRAB_TOLERANCE,
            "{case}: the press moved the page by {jump}"
        );
        ensure!(!card(&c)?.animating(), "{case}: still animating when held");
        // Follow: the pointer's moves move the turn's pointer by the same.
        let p0 = turn_at(&c)?;
        let mut worst = 0f64;
        let mut at = press;
        for _ in 0..10 {
            now += FRAME_DT;
            // Toward the spine: a point is never dragged past its rest.
            at = Point(at.0 - 6., at.1 + 1.);
            ptr(&mut c, 21, PointerPhase::Move, at, now)?;
            let moved = Point(turn_at(&c)?.0 - p0.0, turn_at(&c)?.1 - p0.1);
            worst = worst.max(dist(moved, Point(at.0 - press.0, at.1 - press.1)));
        }
        ensure!(worst < 1e-9, "{case}: the page lags the pointer by {worst}");
        // Exact re-grabs keep the touched page point under the pointer.
        let t = card(&c)?.book.turn().ok_or("no turn")?;
        let exact = t.curl().is_some_and(|k| dist(k.map(t.grab).at, at) < 1e-9);
        // Hold still and release: the side of the spine decides.
        for _ in 0..8 {
            now += FRAME_DT;
            ptr(&mut c, 21, PointerPhase::Move, at, now)?;
        }
        now += FRAME_DT;
        ptr(&mut c, 21, PointerPhase::Up, at, now)?;
        settle(&mut c, &mut now)?;
        let cur = card(&c)?.book.current();
        let want = usize::from(at.0 < 0.);
        ensure!(cur == want, "{case}: page {cur} after release at {at:?}");
        rows.push(json!({
            "case": case, "press_moved": jump, "follow_error": worst,
            "exact_grab": exact, "release_at": [at.0, at.1], "page_after": cur,
        }));
    }
    Ok(json!({ "tolerance": REGRAB_TOLERANCE, "cases": rows }))
}

/// Signed doubled area of a triangle.
fn area(a: Point, b: Point, c: Point) -> f64 {
    (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1)
}

/// Triangles whose positions keep (`+`) or flip (`-`) the texture's
/// orientation; degenerate ones are skipped.
fn handedness(m: &Mesh) -> (u32, u32) {
    let (mut keep, mut flip) = (0, 0);
    for tri in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(usize::from);
        let p = area(m.positions[a], m.positions[b], m.positions[c]);
        let t = area(m.texcoords[a], m.texcoords[b], m.texcoords[c]);
        if p.abs() < 1e-9 || t.abs() < 1e-9 {
            continue;
        }
        if (p > 0.) == (t > 0.) {
            keep += 1;
        } else {
            flip += 1;
        }
    }
    (keep, flip)
}

/// Hold a drag of page 0 grabbed at `grab` at `at` (contact 30).
fn hold(c: &mut FixtureChart, now: &mut Duration, grab: Point, at: Point) -> Result<(), String> {
    let r = ptr(c, 30, PointerPhase::Down, grab, *now)?;
    ensure!(r.capture, "the press at {grab:?} did not grab");
    for i in 1..=10 {
        *now += FRAME_DT;
        ptr(
            c,
            30,
            PointerPhase::Move,
            lerp(grab, at, i as f64 / 10.),
            *now,
        )?;
    }
    Ok(())
}

/// Front and back orientation, page order and shadows, from the recorder.
fn faces_order_shadows(fonts: &FontBook) -> Result<(Value, Value, Value), String> {
    let (mut c, mut now) = at_book(fonts)?;
    let mut pool = OffscreenPool::new();
    refresh(&mut c, &mut pool, fonts, 1.)?;
    let ids: Vec<Image> = (0..PAGES)
        .map(|i| page_image(&c, i))
        .collect::<Result<_, _>>()?;

    // Orientation mid-turn: the front keeps the texture's handedness, the
    // back flips it (seen from behind).
    hold(&mut c, &mut now, REF_GRAB, REF_AT)?;
    let ops = record(&c)?;
    let m = meshes(&ops, &ids[0]);
    ensure!(m.len() == 2, "{} meshes for the turning page", m.len());
    let (front, back) = (handedness(m[0]), handedness(m[1]));
    ensure!(
        front.0 > 0 && front.1 == 0 && back.1 > 0 && back.0 == 0,
        "orientation: front {front:?}, back {back:?} (kept, flipped)"
    );
    // A page point on the back appears mirrored about the fold: page
    // points left and right of it swap sides on screen.
    let curl = card(&c)?.book.turn().and_then(|t| t.curl()).ok_or("flat")?;
    let along = Point(-curl.normal.1, curl.normal.0);
    let flap = curl.radius * std::f64::consts::PI + 40.;
    let base = Point(
        curl.origin.0 + curl.normal.0 * flap,
        curl.origin.1 + curl.normal.1 * flap,
    );
    let probe = |d: f64| Point(base.0 + along.0 * d, base.1 + along.1 * d);
    let (l, r) = (curl.map(probe(-10.)), curl.map(probe(10.)));
    ensure!(
        l.face == Face::Back && r.face == Face::Back,
        "probes are not on the back"
    );
    // Mirrored: their order across the normal is kept but they lie on the
    // other side of the fold line (flipped along the normal).
    let side =
        |p: Point| (p.0 - curl.origin.0) * curl.normal.0 + (p.1 - curl.origin.1) * curl.normal.1;
    ensure!(
        side(l.at) < 0. && side(probe(-10.)) > 0.,
        "the back is not folded over"
    );
    let flap_back = meshes(&ops, &ids[0])[1].clone();
    // The resting left page: page 0 turned over is a mirror of its texture.
    now += FRAME_DT;
    ptr(&mut c, 30, PointerPhase::Cancel, REF_AT, now)?;
    settle(&mut c, &mut now)?;
    dispatch(&mut c, Event::Key("q"), now);
    settle(&mut c, &mut now)?;
    let ops = record(&c)?;
    let left = meshes(&ops, &ids[0]);
    ensure!(
        left.len() == 1,
        "the turned page drew {} meshes",
        left.len()
    );
    let tex = ids[0].size().0 / PAGE.0;
    let worst = left[0]
        .positions
        .iter()
        .zip(&left[0].texcoords)
        .map(|(p, t)| dist(*p, mirror(Point(t.0 / tex, t.1 / tex))))
        .fold(0f64, f64::max);
    // Vertices are snapped to 1/1024 unit (see [crate::curl::sheet]).
    ensure!(
        worst <= 2. / 1024.,
        "the turned page is not mirrored ({worst})"
    );
    ensure!(
        handedness(left[0]).0 == 0,
        "the turned page keeps the texture's handedness"
    );
    let orientation = json!({
        "front_triangles_kept_flipped": front,
        "back_triangles_kept_flipped": back,
        "back_vertices": flap_back.len(),
        "turned_page_mirror_error": worst,
    });

    // Page order over Q Q Q A A A: the spread after each key, and the
    // images drawn for it.
    let (mut c, mut now) = at_book(fonts)?;
    refresh(&mut c, &mut pool, fonts, 1.)?;
    let ids: Vec<Image> = (0..PAGES)
        .map(|i| page_image(&c, i))
        .collect::<Result<_, _>>()?;
    let id_of = |im: &Image| ids.iter().position(|i| i.id() == im.id());
    let drawn = |ops: &[Op]| -> (Vec<usize>, Vec<usize>) {
        let (mut flat, mut mesh) = (Vec::new(), Vec::new());
        for op in ops {
            match op {
                Op::Image(im, ..) => flat.extend(id_of(im)),
                Op::Mesh(im, ..) => mesh.extend(id_of(im)),
                _ => {}
            }
        }
        mesh.dedup();
        (flat, mesh)
    };
    let mut spreads = Vec::new();
    let keys = ["q", "q", "q", "a", "a", "a"];
    let want_spreads: [(Option<usize>, Option<usize>); 7] = [
        (None, Some(0)),
        (Some(0), Some(1)),
        (Some(1), Some(2)),
        (Some(1), Some(2)),
        (Some(0), Some(1)),
        (None, Some(0)),
        (None, Some(0)),
    ];
    let mut mid_turn = Vec::new();
    for (i, want) in want_spreads.iter().enumerate() {
        let spread = card(&c)?.book.base();
        let (flat, mesh) = drawn(&record(&c)?);
        let expect_flat: Vec<usize> = spread.1.into_iter().collect();
        let expect_mesh: Vec<usize> = spread.0.into_iter().collect();
        ensure!(
            spread == *want && flat == expect_flat && mesh == expect_mesh,
            "after {:?}: spread {spread:?} drawing flat {flat:?} meshes {mesh:?}, expected {want:?}",
            &keys[..i]
        );
        spreads.push(json!({
            "keys": keys[..i].join(""),
            "left": spread.0, "right": spread.1,
            "drawn_flat": flat, "drawn_mesh": mesh,
        }));
        if let Some(k) = keys.get(i) {
            dispatch(&mut c, Event::Key(k), now);
            for _ in 0..8 {
                now += FRAME_DT;
                dispatch(&mut c, Event::Frame, now);
            }
            if let Some(t) = card(&c)?.book.turn() {
                // Mid-turn: the turning page over the one it reveals.
                let page = t.page;
                let (flat, mesh) = drawn(&record(&c)?);
                // Forward or back, the page beneath is the next one.
                let under = page + 1;
                ensure!(
                    mesh.contains(&page) && flat.contains(&under),
                    "mid-turn {k}: page {page} drawn {mesh:?} over {flat:?}"
                );
                mid_turn.push(json!({ "key": k, "turning": page, "flat": flat, "meshes": mesh }));
            }
            settle(&mut c, &mut now)?;
        }
    }
    let order = json!({ "spreads": spreads, "mid_turn": mid_turn });

    // Shadows at two pointer positions, and none at rest.
    let (mut c, mut now) = at_book(fonts)?;
    refresh(&mut c, &mut pool, fonts, 1.)?;
    let shadows = |ops: &[Op]| -> (Vec<Rgba>, Vec<(Point, Rgba)>) {
        let layer = ops
            .iter()
            .filter_map(|op| match op {
                Op::SaveLayer(l) => l.shadow.map(|s| s.color),
                _ => None,
            })
            .collect();
        let cast = ops
            .iter()
            .filter_map(|op| match op {
                Op::FillPath(_, Paint::Linear { start, stops, .. })
                    if stops.len() == 2 && stops[0].color[..3] == [0, 0, 0] =>
                {
                    Some((*start, stops[0].color))
                }
                _ => None,
            })
            .collect();
        (layer, cast)
    };
    let rest = shadows(&record(&c)?);
    ensure!(
        rest.0.is_empty() && rest.1.is_empty(),
        "shadows at rest: {rest:?}"
    );
    // Pixels: the shadow darkens only past the fold. Behind it (the left
    // side, which this turn does not reach) nothing changes.
    let at_rest = card_surface(&c, fonts, 1.)?.pixels();
    let k = c.book_placement().1;
    let left = {
        let m = card_of(&c)?;
        let (a, b) = (
            m.apply(Point(-PAGE.0 + 4., 4.)),
            m.apply(Point(-12., PAGE.1 - 4.)),
        );
        scale_rect(Rect(a.0, a.1, b.0 - a.0, b.1 - a.1), k)
    };
    let mut cases = Vec::new();
    let mut starts = Vec::new();
    for at in [REF_AT, Point(PAGE.0 * -0.1, PAGE.1 * 0.4)] {
        hold(&mut c, &mut now, REF_GRAB, at)?;
        if at == REF_AT {
            let (same, behind) = agrees(&at_rest, &card_surface(&c, fonts, 1.)?.pixels(), left);
            ensure!(
                same && behind["max_diff"] == 0,
                "the turn changed the spread behind the fold: {behind}"
            );
        }
        let t = card(&c)?.book.turn().ok_or("no turn")?;
        let (curl, lift) = (t.curl().ok_or("flat")?, t.lift());
        let (layer, cast) = shadows(&record(&c)?);
        ensure!(
            layer.len() == 1 && layer[0][3] > 0,
            "the lifted back has no shadow: {layer:?}"
        );
        ensure!(
            cast.len() == 1 && cast[0].1[3] > 0 && dist(cast[0].0, curl.silhouette()) < 1e-9,
            "the cast shadow is {cast:?}, silhouette {:?}",
            curl.silhouette()
        );
        starts.push(cast[0].0);
        cases.push(json!({
            "pointer": [at.0, at.1], "lift": lift,
            "back_shadow_alpha": layer[0][3], "cast_alpha": cast[0].1[3],
            "cast_start": [cast[0].0 .0, cast[0].0 .1],
        }));
        now += FRAME_DT;
        ptr(&mut c, 30, PointerPhase::Cancel, at, now)?;
        settle(&mut c, &mut now)?;
    }
    ensure!(
        dist(starts[0], starts[1]) > 10.,
        "the cast shadow did not move with the curl"
    );
    let after = shadows(&record(&c)?);
    ensure!(
        after.0.is_empty() && after.1.is_empty(),
        "shadows after the turn: {after:?}"
    );
    Ok((orientation, order, json!({ "cases": cases })))
}

/// The card alone at `device` pixels per view unit.
fn card_surface(c: &FixtureChart, fonts: &FontBook, device: f64) -> Result<RasterSurface, String> {
    let k = c.book_placement().1 * c.viewport().transform().scale;
    let (w, h) = (
        (BOOK.0 * k * device).ceil() as u32,
        (BOOK.1 * k * device).ceil() as u32,
    );
    let mut s = RasterSurface::new(w, h, device).ok_or("raster surface")?;
    s.clear(WHITE);
    {
        let mut p = s.painter(fonts);
        p.concat(Affine::scale(k, k));
        card(c)?.render(&mut p);
    }
    let errors = s.take_errors();
    ensure!(errors.is_empty(), "paint errors: {errors:?}");
    Ok(s)
}

/// Close to `want` (sum of channel differences).
fn near(px: Rgba, want: Rgba, tol: u32) -> bool {
    (0..3)
        .map(|i| u32::from(px[i].abs_diff(want[i])))
        .sum::<u32>()
        <= tol
}

/// Ink stays on its page and shows where the curl puts it, at device
/// scales 1, 1.25 and 2.
fn ink(fonts: &FontBook) -> Result<Value, String> {
    let mut cases = Vec::new();
    for device in DEVICE_SCALES {
        let (mut c, mut now) = at_book(fonts)?;
        let mut pool = OffscreenPool::new();
        refresh(&mut c, &mut pool, fonts, device)?;
        let px_per_page = view_per_page(&c) * device;
        let im = page_image(&c, 0)?;
        let want_px = (PAGE.0 * px_per_page).round() as u32;
        ensure!(
            im.pixel_size().0.abs_diff(want_px) <= 1,
            "device {device}: the cache is {:?} pixels for {want_px}",
            im.pixel_size()
        );
        // The flat page: cached against direct.
        let cached = card_surface(&c, fonts, device)?.pixels();
        card_mut(&mut c)?.book.set_caching(false);
        let direct = card_surface(&c, fonts, device)?.pixels();
        card_mut(&mut c)?.book.set_caching(true);
        let k = c.book_placement().1 * device;
        let page_card = card_of(&c)?;
        let tl = page_card.apply(Point(0., 0.));
        let br = page_card.apply(Point(PAGE.0, PAGE.1));
        let r = Rect(tl.0, tl.1, br.0 - tl.0, br.1 - tl.1);
        let (ok, flat) = agrees(&cached, &direct, scale_rect(r, k));
        ensure!(ok, "device {device}: the cached page differs: {flat}");

        // Curled: every seeded ink point on the visible front shows ink.
        hold(&mut c, &mut now, REF_GRAB, REF_AT)?;
        let px = card_surface(&c, fonts, device)?.pixels();
        let t = card(&c)?.book.turn().ok_or("no turn")?;
        let curl = t.curl().ok_or("flat")?;
        let strokes = card(&c)?.book.pages[0].ink.strokes();
        let to_px = card_of(&c)?.then(Affine::scale(k, k));
        let (mut front, mut inked, mut back) = (0u32, 0u32, 0u32);
        for s in strokes {
            // Points every 2 units along the stroke's centre line.
            let raw = s.path(false);
            let along = raw.windows(2).flat_map(|w| {
                let n = (dist(w[0], w[1]) / 2.).ceil().max(1.) as usize;
                (0..n).map(move |i| lerp(w[0], w[1], i as f64 / n as f64))
            });
            for q in along {
                let m = curl.map(q);
                let top = curl.hit(m.at, PAGE).map(|h| h.s);
                if top.is_none_or(|s| (s - m.s).abs() > 1e-6) {
                    continue;
                }
                if m.face == Face::Back {
                    back += 1;
                    continue;
                }
                front += 1;
                let d = to_px.apply(m.at);
                inked += u32::from(near(px.get(d.0 as u32, d.1 as u32), s.color, 120));
            }
        }
        ensure!(
            front >= 10 && inked == front,
            "device {device}: {inked} of {front} ink points on the curled front show ink"
        );
        cases.push(json!({
            "device_scale": device, "cache_pixels": im.pixel_size(),
            "flat_cached_vs_direct": flat,
            "curled_front_points": front, "curled_front_inked": inked,
            "points_on_back": back,
        }));
    }

    // Annotations stay on their page: a stroke on page 0, turn forward,
    // a stroke on page 1, turn back and forward again.
    let (mut c, mut now) = at_book(fonts)?;
    let mut pool = OffscreenPool::new();
    refresh(&mut c, &mut pool, fonts, 1.)?;
    let count = |c: &FixtureChart| -> Result<Vec<usize>, String> {
        Ok(card(c)?
            .book
            .pages
            .iter()
            .map(|p| p.ink.strokes().len())
            .collect())
    };
    let seeded = count(&c)?;
    let write = |c: &mut FixtureChart, now: &mut Duration, id: u64| -> Result<(), String> {
        let pen = PointerKind::Pen;
        let mut at = Point(60., 90.);
        let r = ptr_as(c, pen, id, PointerPhase::Down, at, *now)?;
        ensure!(r.capture, "the pen did not start a stroke");
        for _ in 0..6 {
            *now += FRAME_DT;
            at = Point(at.0 + 12., at.1 + 4.);
            ptr_as(c, pen, id, PointerPhase::Move, at, *now)?;
        }
        *now += FRAME_DT;
        ptr_as(c, pen, id, PointerPhase::Up, at, *now)?;
        Ok(())
    };
    let r0 = card(&c)?.counters().refreshes;
    write(&mut c, &mut now, 40)?;
    refresh(&mut c, &mut pool, fonts, 1.)?;
    let r1 = card(&c)?.counters().refreshes;
    ensure!(
        r1[0] == r0[0] + 1 && r1[1..] == r0[1..],
        "a stroke on page 0 refreshed {r0:?} -> {r1:?}"
    );
    for (key, page) in [("q", Some(1)), ("a", None), ("q", None)] {
        dispatch(&mut c, Event::Key(key), now);
        settle(&mut c, &mut now)?;
        if let Some(p) = page {
            ensure!(card(&c)?.book.current() == p, "not on page {p}");
            write(&mut c, &mut now, 41)?;
        }
        refresh(&mut c, &mut pool, fonts, 1.)?;
    }
    let after = count(&c)?;
    let want: Vec<usize> = seeded
        .iter()
        .enumerate()
        .map(|(i, n)| n + usize::from(i < 2))
        .collect();
    ensure!(
        after == want,
        "strokes per page {after:?}, expected {want:?}"
    );
    Ok(json!({
        "cases": cases,
        "strokes_per_page_seeded": seeded,
        "strokes_per_page_after": after,
    }))
}

/// Frames until rest, refreshing caches and drawing the card into a
/// raster each frame as a host does. Returns the frames and the time spent
/// per frame.
fn run_frames(
    c: &mut FixtureChart,
    pool: &mut OffscreenPool,
    fonts: &FontBook,
    now: &mut Duration,
) -> Result<(u32, Vec<f64>), String> {
    let mut times = Vec::new();
    loop {
        let start = Instant::now();
        refresh(c, pool, fonts, 1.)?;
        card_surface(c, fonts, 1.)?;
        times.push(start.elapsed().as_secs_f64() * 1e3);
        if !c.animating() {
            return Ok((times.len() as u32, times));
        }
        ensure!(times.len() < 400, "no rest");
        *now += FRAME_DT;
        dispatch(c, Event::Frame, *now);
    }
}

/// A turn re-renders no page; meshes over the caches draw it.
fn reuse(fonts: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_book(fonts)?;
    let mut pool = OffscreenPool::new();
    run_frames(&mut c, &mut pool, fonts, &mut now)?;
    let before = card(&c)?.counters();
    // A drag (drawn after every sample) and its settle, then a Q turn.
    let mut times = Vec::new();
    let r = ptr(&mut c, 50, PointerPhase::Down, GRAB, now)?;
    ensure!(r.capture, "no grab");
    for i in 1..=20 {
        now += FRAME_DT;
        let at = lerp(GRAB, Point(-0.4 * PAGE.0, GRAB.1 - 30.), i as f64 / 20.);
        let phase = if i == 20 {
            PointerPhase::Up
        } else {
            PointerPhase::Move
        };
        ptr(&mut c, 50, phase, at, now)?;
        times.extend(run_frames_once(&mut c, &mut pool, fonts)?);
    }
    let (f1, t1) = run_frames(&mut c, &mut pool, fonts, &mut now)?;
    dispatch(&mut c, Event::Key("q"), now);
    let (f2, t2) = run_frames(&mut c, &mut pool, fonts, &mut now)?;
    times.extend(t1);
    times.extend(t2);
    let after = card(&c)?.counters();
    ensure!(
        after.completed - before.completed == 2,
        "the turns did not complete: {} completed",
        after.completed - before.completed
    );
    ensure!(
        after.renders == before.renders && after.refreshes == before.refreshes,
        "pages re-rendered during turns: renders {:?} -> {:?}, refreshes {:?} -> {:?}",
        before.renders,
        after.renders,
        before.refreshes,
        after.refreshes
    );
    ensure!(
        after.direct_draws == before.direct_draws,
        "pages drawn directly during turns"
    );
    let meshes = after.mesh_draws - before.mesh_draws;
    ensure!(meshes > 0, "no meshes drawn");
    let frames = 20 + f1 + f2;
    // Control: without caches every frame renders the pages it shows.
    card_mut(&mut c)?.book.set_caching(false);
    let b2 = card(&c)?.counters();
    dispatch(&mut c, Event::Key("a"), now);
    let (f3, _) = run_frames(&mut c, &mut pool, fonts, &mut now)?;
    let a2 = card(&c)?.counters();
    let direct: u64 = (0..PAGES).map(|i| a2.renders[i] - b2.renders[i]).sum();
    ensure!(
        direct >= u64::from(f3) * 2,
        "caches off: {direct} renders over {f3} frames"
    );
    times.sort_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
    Ok(json!({
        "frames": frames,
        "page_renders_during_turns": 0,
        "page_refreshes_during_turns": 0,
        "mesh_draws": meshes,
        "cached_draws": after.cached_draws - before.cached_draws,
        "raster_frame_ms": { "mean": mean, "max": times.last().copied().unwrap_or(0.) },
        "caches_off_control": { "frames": f3, "renders": direct },
    }))
}

fn run_frames_once(
    c: &mut FixtureChart,
    pool: &mut OffscreenPool,
    fonts: &FontBook,
) -> Result<Vec<f64>, String> {
    let start = Instant::now();
    refresh(c, pool, fonts, 1.)?;
    card_surface(c, fonts, 1.)?;
    Ok(vec![start.elapsed().as_secs_f64() * 1e3])
}

/// No frames are asked for in the 2 s after a turn, dragged or keyed.
fn idle(fonts: &FontBook) -> Result<Value, String> {
    let mut rows = Vec::new();
    for case in ["drag", "q"] {
        let (mut c, mut now) = at_book(fonts)?;
        if case == "drag" {
            throw(&mut c, &mut now, 60, GRAB, -0.5 * PAGE.0, -600.)?;
        } else {
            dispatch(&mut c, Event::Key("q"), now);
        }
        let frames = settle(&mut c, &mut now)?;
        ensure!(
            card(&c)?.book.current() == 1,
            "{case}: the turn did not complete"
        );
        let end = now;
        let mut requested = 0;
        while now < end + Duration::from_secs(2) {
            now += FRAME_DT;
            requested += u32::from(dispatch(&mut c, Event::Frame, now).next_frame);
        }
        ensure!(
            requested == 0 && !c.animating(),
            "{case}: {requested} frames requested while idle"
        );
        rows.push(
            json!({ "turn": case, "turn_frames": frames, "frames_requested_idle_2s": requested }),
        );
    }
    Ok(json!({ "cases": rows, "frames_requested_idle_2s": 0 }))
}

/// A capture state: the book with page `turned` pages turned, page
/// `grab` held at `at` (or at rest).
fn capture_surface(
    fonts: &FontBook,
    device: f64,
    turned: usize,
    held: Option<(Point, Point)>,
) -> Result<RasterSurface, String> {
    let (mut c, mut now) = at_book(fonts)?;
    for _ in 0..turned {
        dispatch(&mut c, Event::Key("q"), now);
        settle(&mut c, &mut now)?;
    }
    let mut pool = OffscreenPool::new();
    refresh(&mut c, &mut pool, fonts, device)?;
    if let Some((grab, at)) = held {
        hold(&mut c, &mut now, grab, at)?;
    }
    card_surface(&c, fonts, device)
}

/// The reference state: page 0 held at [REF_AT], device scale 1.
fn reference_surface(fonts: &FontBook) -> Result<RasterSurface, String> {
    capture_surface(fonts, 1., 0, Some((REF_GRAB, REF_AT)))
}

/// The reference capture as PNG (developer tool and CI comparison file).
pub fn curl_png(fonts: &FontBook) -> Result<Vec<u8>, String> {
    reference_surface(fonts)?
        .encode_png()
        .ok_or_else(|| "PNG encoding failed".into())
}

/// The comparison captures at fixed parameters, as PNG: the reference,
/// a corner pulled far over, a turn back from page 2, and the reference
/// at device scale 2.
pub fn captures(fonts: &FontBook) -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    let png = |mut s: RasterSurface| {
        s.encode_png()
            .ok_or_else(|| "PNG encoding failed".to_string())
    };
    Ok(vec![
        ("m7-curl.png", png(reference_surface(fonts)?)?),
        (
            "m7-curl-far.png",
            png(capture_surface(
                fonts,
                1.,
                0,
                Some((
                    Point(PAGE.0 - 2., PAGE.1 - 2.),
                    Point(-0.55 * PAGE.0, 0.35 * PAGE.1),
                )),
            )?)?,
        ),
        (
            "m7-curl-back.png",
            png(capture_surface(
                fonts,
                1.,
                2,
                Some((mirror(Point(PAGE.0 - 4., 30.)), Point(0.2 * PAGE.0, 60.))),
            )?)?,
        ),
        (
            "m7-curl-2x.png",
            png(capture_surface(fonts, 2., 0, Some((REF_GRAB, REF_AT)))?)?,
        ),
    ])
}

fn reference(fonts: &FontBook) -> Result<Value, String> {
    let want = decode_image(REFERENCE_PNG).ok_or("the reference PNG does not decode")?;
    let start = Instant::now();
    let got = reference_surface(fonts)?.pixels();
    let took = start.elapsed();
    compare(&want, &got).map(|mut v| {
        v["render_ms"] = json!(took.as_secs_f64() * 1e3);
        v
    })
}

fn compare(want: &Pixels, got: &Pixels) -> Result<Value, String> {
    let Tolerance {
        mean,
        strong,
        strong_share,
    } = REFERENCE_TOL;
    ensure!(
        (want.width, want.height) == (got.width, got.height),
        "reference is {}x{}, render is {}x{}",
        want.width,
        want.height,
        got.width,
        got.height
    );
    let (mut sum, mut n_strong, mut max) = (0u64, 0usize, 0u8);
    for (a, b) in got.data.chunks(4).zip(want.data.chunks(4)) {
        let mut m = 0;
        for c in 0..4 {
            let d = a[c].abs_diff(b[c]);
            sum += u64::from(d);
            m = m.max(d);
        }
        max = max.max(m);
        n_strong += usize::from(m > strong);
    }
    let n = (got.width * got.height) as f64;
    let mad = sum as f64 / (n * 4.);
    let share = n_strong as f64 / n;
    ensure!(
        mad <= mean && share <= strong_share,
        "the curl differs from the reference: mean {mad:.3}, {share:.4} of pixels by more than {strong}"
    );
    Ok(json!({
        "size": [got.width, got.height],
        "mean_abs_diff": mad,
        "strong_share": share,
        "max_diff": max,
    }))
}

pub fn run(fonts: &FontBook) -> Result<Value, String> {
    let (orientation, order, shadows) = faces_order_shadows(fonts)?;
    Ok(json!({
        "schema": 1,
        "follow": follow(fonts)?,
        "release": release(fonts)?,
        "regrab": regrab(fonts)?,
        "orientation": orientation,
        "page_order": order,
        "shadows": shadows,
        "ink": ink(fonts)?,
        "reuse": reuse(fonts)?,
        "idle": idle(fonts)?,
        "reference": reference(fonts)?,
        "ink_colors": [PALETTE[1], PALETTE[3]],
        "pass": true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    #[test]
    fn m7_acceptance_passes() {
        let fonts = bundled::book().unwrap();
        let v = run(&fonts).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(v["pass"], true);
    }
}
