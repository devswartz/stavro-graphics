//! The M6 acceptance suite for nested views, run headless on every target
//! (the demo binary on Linux, Windows and macOS, the native macOS app
//! through the FFI, and inside the wasm build in the browser). It drives
//! the real chart and its desk card ([crate::desk]) through the chart's
//! own [View] entry points, in view coordinates, on a controlled clock, as
//! a host does; pixels come from the CPU raster.
//!
//! - **Moving a parent carries its children**: `F` slides the page; every
//!   op its children record moves by exactly the slide (recorder states,
//!   bit for bit), clips included, and the frame around it stays.
//! - **Child drawing respects the parent clip**: every op a child records
//!   is under the frame's clip, the page's clip and its own, in that order
//!   (recorder); the slid drawing pad's ink and a zoomed chart pane leave
//!   no pixel outside them, cached or direct (pixels).
//! - **The intended child receives each interaction**: a table of drags,
//!   taps, wheel zooms, scrolls and keys, including where the floating note
//!   overlaps the chart and the pad, each naming who changed and where
//!   focus went. Keys and scrolls follow focus.
//! - **Captured drags**: a stroke started on the pad continues over the
//!   chart, under the note and outside the card (points in pad units), and
//!   `Cancel` drops it and releases the contact; a cancelled note drag puts
//!   the note back.
//! - **Updating one child reuses the others' caches**: per-child cache
//!   refresh and render counters while the chart zooms, the pad draws, the
//!   page moves and the note is dragged.
//! - **Cached equals direct** at device scales 1, 1.25 and 2, per child.
//! - **Idle**: no frames are asked for once everything rests.
//! - **Reference capture** of the desk against
//!   `assets/reference/m6-desk.png` (the M4 tolerance).

use crate::chart::{ChartConfig, FixtureChart, IPAD_PORTRAIT};
use crate::desk::{Desk, Kid, DESK, FRAME, PAD_SIZE, SLIDE, SLIDE_TIME};
use crate::images_check::{agrees, scale_rect, DEVICE_SCALES};
use crate::paths_check::{Tolerance, REFERENCE_TOL};
use serde_json::{json, Value};
use stavro_application::{
    dispatch, Event, PointerId, PointerKind, PointerPhase, PointerSample, Reply,
};
use stavro_graphics::recording::{states, Clip, Op, State, Surface};
use stavro_graphics::{Affine, Painter, Point, Rect, Rgba, Transform};
use stavro_graphics_skia::{decode_image, FontBook, OffscreenPool, RasterSurface};
use std::time::{Duration, Instant};

macro_rules! ensure {
    ($cond:expr, $($fmt:tt)+) => {
        let ok: bool = $cond;
        if !ok {
            return Err(format!($($fmt)+));
        }
    };
}

/// The committed reference capture of the desk at 100%, device scale 1.
pub const REFERENCE_PNG: &[u8] = include_bytes!("../../assets/reference/m6-desk.png");
const FRAME_DT: Duration = Duration::from_millis(16);
const WHITE: Rgba = [255, 255, 255, 255];
/// The card's paper (outside the frame).
const PAPER: Rgba = [255, 253, 248, 255];
/// The page's background (between children).
const PAGE_BG: Rgba = [250, 247, 240, 255];

/// Points on the page (page units) that the routing table uses.
const ON_CHART: Point = Point(100., 100.);
const ON_PAD: Point = Point(430., 100.);
/// Where the floating note overlaps the chart, and the pad.
const NOTE_OVER_CHART: Point = Point(270., 270.);
const NOTE_OVER_PAD: Point = Point(350., 270.);
const ON_PREVIEW: Point = Point(72., 427.);

fn chart(book: &FontBook) -> Result<FixtureChart, String> {
    FixtureChart::new(&ChartConfig::bundled(IPAD_PORTRAIT.1, 16.), book).map_err(|e| e.to_string())
}

fn desk(c: &FixtureChart) -> Result<&Desk, String> {
    c.desk().ok_or_else(|| "the chart has no desk".into())
}

fn desk_mut(c: &mut FixtureChart) -> Result<&mut Desk, String> {
    c.desk_mut().ok_or_else(|| "the chart has no desk".into())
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

/// The chart eased to the desk (`D`) at 100%.
fn at_desk(book: &FontBook) -> Result<(FixtureChart, Duration), String> {
    let mut c = chart(book)?;
    let mut now = Duration::from_secs(1);
    let r = dispatch(&mut c, Event::Key("d"), now);
    ensure!(r.handled, "D was not handled");
    settle(&mut c, &mut now)?;
    ensure!(
        c.viewport().transform().scale == 1.,
        "the desk is not at 100%"
    );
    Ok((c, now))
}

/// A page point in view units.
fn view_of_page(c: &FixtureChart, p: Point) -> Result<Point, String> {
    let card = desk(c)?.page_placement().to_parent.apply(p);
    Ok(c.desk_to_view().apply(card))
}

/// View units per page unit.
fn view_per_page(c: &FixtureChart) -> f64 {
    c.desk_placement().1 * c.viewport().transform().scale
}

fn sample(id: u64, phase: PointerPhase, at: Point) -> PointerSample {
    PointerSample::new(PointerId(id), PointerKind::Mouse, phase, at)
}

fn ptr(c: &mut FixtureChart, id: u64, phase: PointerPhase, at: Point, now: Duration) -> Reply {
    dispatch(c, Event::Pointer(sample(id, phase, at)), now)
}

/// Down, moves by view deltas, Up; returns the Down's reply.
fn drag(c: &mut FixtureChart, id: u64, from: Point, moves: &[Point], now: &mut Duration) -> Reply {
    let r = ptr(c, id, PointerPhase::Down, from, *now);
    let mut at = from;
    for d in moves {
        *now += FRAME_DT;
        at = Point(at.0 + d.0, at.1 + d.1);
        ptr(c, id, PointerPhase::Move, at, *now);
    }
    *now += FRAME_DT;
    ptr(c, id, PointerPhase::Up, at, *now);
    r
}

/// What the routing table compares: each child's state, the document's
/// zoom and ink, and focus.
#[derive(Debug, Clone, PartialEq)]
struct Snap {
    pane: Transform,
    pad: (usize, Option<usize>, u64),
    note: (Point, u64),
    doc: Transform,
    ink: (usize, bool),
    focus: Option<Kid>,
}

fn snap(c: &FixtureChart) -> Result<Snap, String> {
    let d = desk(c)?;
    let k = &d.kids;
    Ok(Snap {
        pane: k.chart.viewport().target(),
        pad: (
            k.pad.strokes().len(),
            k.pad.open().map(<[Point]>::len),
            k.pad.cancelled(),
        ),
        note: (d.note_at(), k.note.taps()),
        doc: c.viewport().target(),
        ink: (c.ink().strokes().len(), c.ink().open_stroke().is_some()),
        focus: d.focus(),
    })
}

fn changed(a: &Snap, b: &Snap) -> Vec<&'static str> {
    let mut out = Vec::new();
    if a.pane != b.pane {
        out.push("chart");
    }
    if a.pad != b.pad {
        out.push("pad");
    }
    if a.note != b.note {
        out.push("note");
    }
    if a.doc != b.doc || a.ink != b.ink {
        out.push("document");
    }
    out
}

fn focus_name(k: Option<Kid>) -> &'static str {
    k.map_or("none", Kid::name)
}

/// One routing row: act, let animations finish, and compare who changed
/// and where focus went with the expectation.
fn row(
    c: &mut FixtureChart,
    now: &mut Duration,
    rows: &mut Vec<Value>,
    name: &str,
    expect: &[&str],
    focus: Option<Kid>,
    act: impl FnOnce(&mut FixtureChart, &mut Duration) -> Result<(), String>,
) -> Result<(Snap, Snap), String> {
    *now += Duration::from_millis(100);
    let before = snap(c)?;
    act(c, now)?;
    settle(c, now)?;
    let after = snap(c)?;
    let got = changed(&before, &after);
    let pass = got == expect && after.focus == focus;
    rows.push(json!({
        "interaction": name,
        "expected": expect,
        "received": got,
        "focus_expected": focus_name(focus),
        "focus": focus_name(after.focus),
        "pass": pass,
    }));
    ensure!(
        pass,
        "{name}: expected {expect:?} with focus {}, got {got:?} with focus {}",
        focus_name(focus),
        focus_name(after.focus)
    );
    Ok((before, after))
}

fn close(a: Point, b: Point) -> bool {
    (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
}

/// The intended child receives each interaction, overlaps included.
fn routing(book: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_desk(book)?;
    let mut rows = Vec::new();
    let c = &mut c;
    let k = view_per_page(c);

    let (b, a) = row(
        c,
        &mut now,
        &mut rows,
        "drag on the chart",
        &["chart"],
        Some(Kid::Chart),
        |c, now| {
            let at = view_of_page(c, ON_CHART)?;
            let r = drag(c, 1, at, &[Point(12., 6.), Point(8., 4.)], now);
            ensure!(r.capture, "the chart did not capture its drag");
            Ok(())
        },
    )?;
    let moved = Point(
        a.pane.offset.0 - b.pane.offset.0,
        a.pane.offset.1 - b.pane.offset.1,
    );
    ensure!(
        close(moved, Point(20. / k, 10. / k)),
        "the chart panned by {moved:?}, not the drag in its units"
    );

    let mut anchor_drift = 0.;
    row(
        c,
        &mut now,
        &mut rows,
        "wheel zoom over the chart",
        &["chart"],
        Some(Kid::Chart),
        |c, now| {
            let anchor = view_of_page(c, ON_CHART)?;
            let pane_at = desk(c)?.placement_in_card(Kid::Chart);
            let in_pane = pane_at
                .to_child(c.desk_to_view().invert().ok_or("singular")?.apply(anchor))
                .ok_or("singular")?;
            let page_before = desk(c)?.kids.chart.transform().to_page(in_pane);
            let r = dispatch(
                c,
                Event::Zoom {
                    anchor,
                    factor: 1.25,
                },
                *now,
            );
            ensure!(r.handled, "the zoom was not handled");
            settle(c, now)?;
            let page_after = desk(c)?.kids.chart.transform().to_page(in_pane);
            anchor_drift = (page_after.0 - page_before.0).hypot(page_after.1 - page_before.1);
            ensure!(
                anchor_drift < 1e-9,
                "the chart's anchor moved by {anchor_drift}"
            );
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "key + (chart focused)",
        &["chart"],
        Some(Kid::Chart),
        |c, now| {
            dispatch(c, Event::Key("+"), *now);
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "key ArrowDown (chart focused)",
        &["chart"],
        Some(Kid::Chart),
        |c, now| {
            dispatch(c, Event::Key("ArrowDown"), *now);
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "scroll (chart focused)",
        &["chart"],
        Some(Kid::Chart),
        |c, now| {
            dispatch(
                c,
                Event::Scroll {
                    delta: Point(0., 40.),
                },
                *now,
            );
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "key 0 (chart focused)",
        &["chart"],
        Some(Kid::Chart),
        |c, now| {
            dispatch(c, Event::Key("0"), *now);
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "drag on the drawing",
        &["pad"],
        Some(Kid::Pad),
        |c, now| {
            let at = view_of_page(c, ON_PAD)?;
            let r = drag(c, 2, at, &[Point(30., 20.), Point(30., -10.)], now);
            ensure!(r.capture, "the pad did not capture its drag");
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "key x (drawing focused)",
        &["pad"],
        Some(Kid::Pad),
        |c, now| {
            dispatch(c, Event::Key("x"), *now);
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "tap the note over the chart",
        &["note"],
        Some(Kid::Note),
        |c, now| {
            let at = view_of_page(c, NOTE_OVER_CHART)?;
            drag(c, 3, at, &[], now);
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "wheel zoom over the note (the chart is under it)",
        &["document"],
        Some(Kid::Note),
        |c, now| {
            let anchor = view_of_page(c, NOTE_OVER_CHART)?;
            dispatch(
                c,
                Event::Zoom {
                    anchor,
                    factor: 1.1,
                },
                *now,
            );
            Ok(())
        },
    )?;
    let k2 = view_per_page(c);
    let (b, a) = row(
        c,
        &mut now,
        &mut rows,
        "drag the note over the drawing",
        &["note"],
        Some(Kid::Note),
        |c, now| {
            let at = view_of_page(c, NOTE_OVER_PAD)?;
            drag(c, 4, at, &[Point(15., 10.), Point(15., 10.)], now);
            Ok(())
        },
    )?;
    let moved = Point(a.note.0 .0 - b.note.0 .0, a.note.0 .1 - b.note.0 .1);
    ensure!(
        close(moved, Point(30. / k2, 20. / k2)),
        "the note moved by {moved:?}, not the drag in page units"
    );
    row(
        c,
        &mut now,
        &mut rows,
        "click the preview",
        &[],
        None,
        |c, now| {
            let at = view_of_page(c, ON_PREVIEW)?;
            dispatch(c, Event::Click(at), *now);
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "tap the chart",
        &[],
        Some(Kid::Chart),
        |c, now| {
            let at = view_of_page(c, ON_CHART)?;
            drag(c, 5, at, &[], now);
            Ok(())
        },
    )?;
    row(c, &mut now, &mut rows, "key Escape", &[], None, |c, now| {
        dispatch(c, Event::Key("Escape"), *now);
        Ok(())
    })?;
    row(
        c,
        &mut now,
        &mut rows,
        "key + (nothing focused)",
        &["document"],
        None,
        |c, now| {
            dispatch(c, Event::Key("+"), *now);
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "scroll (nothing focused)",
        &["document"],
        None,
        |c, now| {
            dispatch(
                c,
                Event::Scroll {
                    delta: Point(0., 40.),
                },
                *now,
            );
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "tap the drawing",
        &["pad"],
        Some(Kid::Pad),
        |c, now| {
            let at = view_of_page(c, ON_PAD)?;
            drag(c, 6, at, &[], now);
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "click outside the desk",
        &[],
        None,
        |c, now| {
            let card = Point(DESK.0 / 2., -20.);
            let at = c.desk_to_view().apply(card);
            dispatch(c, Event::Click(at), *now);
            Ok(())
        },
    )?;
    row(
        c,
        &mut now,
        &mut rows,
        "key x (nothing focused)",
        &[],
        None,
        |c, now| {
            dispatch(c, Event::Key("x"), *now);
            Ok(())
        },
    )?;
    Ok(json!({ "rows": rows, "chart_anchor_drift": anchor_drift }))
}

/// A captured drag continues across views and ends cleanly on Cancel.
fn capture(book: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_desk(book)?;
    let c = &mut c;
    let start = snap(c)?;
    // A stroke from the pad over the chart, under the note and out of the
    // card.
    let path = [
        view_of_page(c, Point(520., 60.))?,
        view_of_page(c, ON_CHART)?,
        view_of_page(c, NOTE_OVER_CHART)?,
        c.desk_to_view().apply(Point(-40., DESK.1 + 40.)),
        Point(-25., -25.),
    ];
    let r = ptr(c, 7, PointerPhase::Down, path[0], now);
    ensure!(
        r.handled && r.capture,
        "the pad did not capture the contact"
    );
    for p in &path[1..] {
        now += FRAME_DT;
        ptr(c, 7, PointerPhase::Move, *p, now);
    }
    let d = desk(c)?;
    let open = d.kids.pad.open().ok_or("no open stroke")?.to_vec();
    ensure!(
        open.len() == path.len(),
        "the stroke has {} points",
        open.len()
    );
    let pad = d.placement_in_card(Kid::Pad);
    let inv = c.desk_to_view().invert().ok_or("singular")?;
    for (v, got) in path.iter().zip(&open) {
        let want = pad.to_child(inv.apply(*v)).ok_or("singular")?;
        ensure!(close(want, *got), "stroke point {got:?}, expected {want:?}");
    }
    let outside = open
        .iter()
        .filter(|p| !Rect(0., 0., PAD_SIZE.0, PAD_SIZE.1).contains(**p))
        .count();
    ensure!(outside >= 3, "only {outside} points left the pad");
    ensure!(
        d.captures() == [(PointerId(7), Kid::Pad)],
        "captures while dragging: {:?}",
        d.captures()
    );
    let mid = snap(c)?;
    ensure!(
        changed(&start, &mid) == ["pad"],
        "the drag reached {:?}",
        changed(&start, &mid)
    );
    now += FRAME_DT;
    let r = ptr(c, 7, PointerPhase::Cancel, path[4], now);
    ensure!(r.handled, "Cancel was not handled");
    let d = desk(c)?;
    ensure!(d.kids.pad.open().is_none(), "the stroke is still open");
    ensure!(d.captures().is_empty(), "a capture survived Cancel");
    ensure!(
        d.kids.pad.strokes().len() == start.pad.0,
        "the cancelled stroke was committed"
    );
    ensure!(d.kids.pad.cancelled() == 1, "no cancel was counted");
    // The same contact id moving on afterwards reaches nobody.
    let after_cancel = snap(c)?;
    now += FRAME_DT;
    let stray = ptr(c, 7, PointerPhase::Move, view_of_page(c, ON_CHART)?, now);
    let after_stray = snap(c)?;
    ensure!(
        !stray.handled && after_stray == after_cancel,
        "a sample after Cancel was delivered: {:?}",
        changed(&after_cancel, &after_stray)
    );

    // A chart drag across the drawing pans only the chart.
    now += Duration::from_millis(100);
    let before = snap(c)?;
    let from = view_of_page(c, Point(280., 150.))?;
    drag(c, 8, from, &[Point(60., 0.), Point(60., 0.)], &mut now);
    settle(c, &mut now)?;
    let after = snap(c)?;
    ensure!(
        changed(&before, &after) == ["chart"],
        "a chart drag over the pad reached {:?}",
        changed(&before, &after)
    );

    // A note dragged out of the frame and cancelled goes back.
    now += Duration::from_millis(100);
    let note_at = desk(c)?.note_at();
    let at = view_of_page(c, NOTE_OVER_PAD)?;
    ptr(c, 9, PointerPhase::Down, at, now);
    let far = c.desk_to_view().apply(Point(DESK.0 + 60., DESK.1 + 30.));
    now += FRAME_DT;
    ptr(c, 9, PointerPhase::Move, far, now);
    let dragged_to = desk(c)?.note_at();
    ensure!(dragged_to != note_at, "the note did not follow the drag");
    now += FRAME_DT;
    ptr(c, 9, PointerPhase::Cancel, far, now);
    let d = desk(c)?;
    ensure!(
        d.note_at() == note_at,
        "the cancelled note rests at {:?}, not {note_at:?}",
        d.note_at()
    );
    ensure!(d.captures().is_empty(), "the note kept its capture");
    Ok(json!({
        "stroke_points": open.len(),
        "points_outside_pad": outside,
        "children_reached_while_captured": changed(&start, &mid),
        "open_after_cancel": false,
        "captures_after_cancel": 0,
        "stray_move_after_cancel_handled": stray.handled,
        "chart_drag_over_pad_reached": changed(&before, &after),
        "note_drag_cancel_restored": true,
    }))
}

/// Draw the desk's recording with caches off (children render directly).
fn record(c: &FixtureChart) -> Result<Vec<Op>, String> {
    let mut s = Surface::default();
    desk(c)?.render(&mut s.painter());
    Ok(s.ops)
}

fn is_drawing(op: &Op) -> bool {
    matches!(
        op,
        Op::Fill(..)
            | Op::Line(..)
            | Op::Text(..)
            | Op::Polyline(..)
            | Op::FillPath(..)
            | Op::StrokePath(..)
            | Op::Image(..)
    )
}

fn clip_moved(a: &Clip, b: &Clip, shift: Affine) -> bool {
    match (a, b) {
        (Clip::Rect(ma, ra), Clip::Rect(mb, rb)) => ra == rb && ma.then(shift) == *mb,
        (Clip::Path(ma, pa), Clip::Path(mb, pb)) => pa == pb && ma.then(shift) == *mb,
        _ => false,
    }
}

/// A pad stroke from its left to past its right edge, in view units.
fn long_stroke(c: &mut FixtureChart, now: &mut Duration) -> Result<(), String> {
    let from = view_of_page(c, Point(340., 200.))?;
    let k = view_per_page(c);
    drag(
        c,
        20,
        from,
        &[Point(100. * k, 40. * k), Point(100. * k, -20. * k)],
        now,
    );
    settle(c, now)?;
    Ok(())
}

/// A pad stroke that stays inside the frame when the page has slid (a
/// path the frame clip cuts is rasterized by Skia's clipped scan in the
/// direct pass, which differs from the cache's on antialiased edges; see
/// docs/M6-ACCEPTANCE.md).
fn inner_stroke(c: &mut FixtureChart, now: &mut Duration) -> Result<(), String> {
    let from = view_of_page(c, Point(340., 200.))?;
    let k = view_per_page(c);
    drag(
        c,
        21,
        from,
        &[Point(80. * k, 40. * k), Point(60. * k, -20. * k)],
        now,
    );
    settle(c, now)?;
    Ok(())
}

/// Moving the page carries every child, bit for bit; its clip holds them.
fn parent(book: &FontBook) -> Result<(Value, Value), String> {
    let (mut c, mut now) = at_desk(book)?;
    desk_mut(&mut c)?.set_caching(false);
    long_stroke(&mut c, &mut now)?;
    dispatch(&mut c, Event::Key("Escape"), now);
    let a_ops = record(&c)?;
    now += Duration::from_millis(100);
    let r = dispatch(&mut c, Event::Key("f"), now);
    ensure!(r.handled && r.next_frame, "F did not start the slide");
    let t0 = now;
    settle(&mut c, &mut now)?;
    ensure!(
        now - t0 >= SLIDE_TIME && now - t0 < SLIDE_TIME + FRAME_DT,
        "the slide took {:?}",
        now - t0
    );
    ensure!(
        desk(&c)?.slide() == SLIDE,
        "the page rests at {}",
        desk(&c)?.slide()
    );
    let b_ops = record(&c)?;
    ensure!(a_ops.len() == b_ops.len(), "the slide changed the op count");
    let (sa, sb) = (states(&a_ops), states(&b_ops));
    let shift = Affine::translate(SLIDE, 0.);
    let (mut moved, mut fixed, mut changed_ops) = (0, 0, 0);
    for (i, ((oa, ob), (a, b))) in a_ops.iter().zip(&b_ops).zip(sa.iter().zip(&sb)).enumerate() {
        if oa != ob {
            changed_ops += 1;
            ensure!(
                matches!((oa, ob), (Op::Concat(_), Op::Concat(_))),
                "op {i} changed: {oa:?} -> {ob:?}"
            );
        }
        if !is_drawing(oa) {
            continue;
        }
        if a.matrix == b.matrix && a.clips == b.clips {
            fixed += 1;
            continue;
        }
        ensure!(
            a.matrix.then(shift) == b.matrix,
            "op {i} moved by something other than the slide: {:?} -> {:?}",
            a.matrix,
            b.matrix
        );
        ensure!(
            a.clips.len() == b.clips.len()
                && a.clips[0] == b.clips[0]
                && a.clips[1..]
                    .iter()
                    .zip(&b.clips[1..])
                    .all(|(x, y)| clip_moved(x, y, shift)),
            "op {i}: the clips did not move with the page"
        );
        moved += 1;
    }
    ensure!(
        changed_ops == 1,
        "{changed_ops} ops changed, expected the page's own"
    );

    // The clip chain of every op drawn on the slid page.
    let d = desk(&c)?;
    let page = d.page_placement();
    let frame_clip = Clip::Rect(Affine::IDENTITY, FRAME);
    let page_clip = Clip::Rect(page.to_parent, page.clip);
    let mut per_kid = [0u32; 4];
    let mut page_ops = 0;
    for (i, (op, State { clips, .. })) in b_ops.iter().zip(&sb).enumerate() {
        if !is_drawing(op) || clips.is_empty() {
            continue;
        }
        ensure!(clips[0] == frame_clip, "op {i} is not under the frame clip");
        if clips.len() == 1 {
            continue; // the frame's own background
        }
        ensure!(
            clips.get(1) == Some(&page_clip),
            "op {i} is not under the page clip"
        );
        page_ops += 1;
        let Some(own) = clips.get(2) else { continue };
        let kid = Kid::ALL.into_iter().find(|k| {
            let p = d.placement_in_card(*k);
            *own == Clip::Rect(p.to_parent, p.clip)
        });
        let kid = kid.ok_or(format!("op {i} has a third clip no child owns"))?;
        per_kid[kid as usize] += 1;
    }
    ensure!(
        per_kid.iter().all(|n| *n > 0),
        "a child drew nothing under its clip: {per_kid:?}"
    );
    let parent_move = json!({
        "slide": SLIDE,
        "ops": a_ops.len(),
        "ops_moved_exactly": moved,
        "ops_fixed": fixed,
        "ops_changed": changed_ops,
    });

    // Pixels: the slid pad's stroke runs past the frame; nothing shows
    // outside it, cached or direct. The pad's ink really reaches there.
    let pad = d.placement_in_card(Kid::Pad);
    let reach = d
        .kids
        .pad
        .strokes()
        .iter()
        .flatten()
        .map(|p| pad.to_parent(*p).0)
        .fold(f64::MIN, f64::max);
    ensure!(
        reach > FRAME.0 + FRAME.2 + 4.,
        "control: the stroke reaches only x = {reach}"
    );
    let strip = Rect(
        FRAME.0 + FRAME.2 + 2.,
        FRAME.1 + 2.,
        DESK.0 - FRAME.0 - FRAME.2 - 4.,
        FRAME.3 - 4.,
    );
    // A zoomed chart: its page overflows the pane; the gutter to the pad
    // stays empty.
    now += Duration::from_millis(100);
    let at = view_of_page(&c, ON_CHART)?;
    dispatch(
        &mut c,
        Event::Zoom {
            anchor: at,
            factor: 3.,
        },
        now,
    );
    settle(&mut c, &mut now)?;
    dispatch(&mut c, Event::Key("Escape"), now);
    let pane = desk(&c)?.placement_in_card(Kid::Chart).bounds();
    // Down to the floating note, which crosses the gutter.
    let note_top = desk(&c)?.placement_in_card(Kid::Note).bounds().1;
    let gutter = Rect(
        pane.0 + pane.2 + 3.,
        pane.1 + 3.,
        6.,
        note_top - pane.1 - 6.,
    );
    let mut probes = Vec::new();
    for cached in [false, true] {
        desk_mut(&mut c)?.set_caching(cached);
        let mut pool = OffscreenPool::new();
        if cached {
            c.refresh_caches(&mut pool.raster(book), 1.)
                .map_err(|e| e.to_string())?;
        }
        let k = c.desk_placement().1;
        let px = desk_surface(&c, book, 1.)?.pixels();
        let outside = count_not(&px, scale_rect(strip, k), PAPER);
        let leak = count_not(&px, scale_rect(gutter, k), PAGE_BG);
        ensure!(
            outside == 0 && leak == 0,
            "cached {cached}: {outside} pixels outside the frame, {leak} in the gutter"
        );
        probes.push(
            json!({ "cached": cached, "pixels_outside_frame": outside, "pixels_in_gutter": leak }),
        );
    }
    let parent_clip = json!({
        "ops_under_frame_and_page_clip": page_ops,
        "ops_under_child_clip": {
            "chart": per_kid[0], "pad": per_kid[1], "preview": per_kid[2], "note": per_kid[3],
        },
        "stroke_reach_card_x": reach,
        "frame_right": FRAME.0 + FRAME.2,
        "pixels": probes,
    });
    Ok((parent_move, parent_clip))
}

/// Pixels in device rect `r` that are not `want`.
fn count_not(px: &stavro_graphics_skia::Pixels, r: Rect, want: Rgba) -> usize {
    let (x0, y0) = (r.0.ceil().max(0.) as u32, r.1.ceil().max(0.) as u32);
    let x1 = ((r.0 + r.2).floor() as u32).min(px.width);
    let y1 = ((r.1 + r.3).floor() as u32).min(px.height);
    let mut n = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            n += usize::from(px.get(x, y) != want);
        }
    }
    n
}

/// The desk alone at the chart's zoom and `device` pixels per unit.
fn desk_surface(c: &FixtureChart, book: &FontBook, device: f64) -> Result<RasterSurface, String> {
    let k = c.desk_placement().1 * c.viewport().transform().scale;
    let (w, h) = (
        (DESK.0 * k * device).ceil() as u32,
        (DESK.1 * k * device).ceil() as u32,
    );
    let mut s = RasterSurface::new(w, h, device).ok_or("raster surface")?;
    s.clear(WHITE);
    {
        let mut p = s.painter(book);
        p.concat(Affine::scale(k, k));
        desk(c)?.render(&mut p);
    }
    let errors = s.take_errors();
    ensure!(errors.is_empty(), "paint errors: {errors:?}");
    Ok(s)
}

/// Frames until rest, refreshing caches and drawing the desk each frame as
/// a host does. Returns the frames drawn.
fn run_frames(
    c: &mut FixtureChart,
    pool: &mut OffscreenPool,
    book: &FontBook,
    now: &mut Duration,
) -> Result<u32, String> {
    let mut n = 0;
    loop {
        c.refresh_caches(&mut pool.raster(book), 1.)
            .map_err(|e| format!("offscreen: {e}"))?;
        record(c)?;
        n += 1;
        if !c.animating() {
            return Ok(n);
        }
        ensure!(n < 400, "no rest");
        *now += FRAME_DT;
        dispatch(c, Event::Frame, *now);
    }
}

fn sub(a: [u64; 3], b: [u64; 3]) -> [u64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Updating one child re-renders its cache alone.
fn cache(book: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_desk(book)?;
    let c = &mut c;
    let mut pool = OffscreenPool::new();
    run_frames(c, &mut pool, book, &mut now)?;
    let warm = desk(c)?.counters();
    ensure!(
        warm.refreshes == [1, 1, 1],
        "warm-up refreshes {:?}",
        warm.refreshes
    );
    let mut cases = Vec::new();
    type Act = fn(&mut FixtureChart, &mut Duration) -> Result<(), String>;
    let acts: [(&str, Act, [bool; 3]); 5] = [
        (
            "chart zoom (focused, key +)",
            |c, now| {
                let at = view_of_page(c, ON_CHART)?;
                drag(c, 30, at, &[], now);
                dispatch(c, Event::Key("+"), *now);
                Ok(())
            },
            [true, false, false],
        ),
        (
            "drawing stroke",
            |c, now| {
                let at = view_of_page(c, ON_PAD)?;
                drag(c, 31, at, &[Point(20., 20.), Point(20., -10.)], now);
                Ok(())
            },
            [false, true, false],
        ),
        (
            "page slide (F)",
            |c, now| {
                dispatch(c, Event::Key("Escape"), *now);
                dispatch(c, Event::Key("f"), *now);
                Ok(())
            },
            [false, false, false],
        ),
        (
            "note drag",
            |c, now| {
                let at = view_of_page(c, NOTE_OVER_PAD)?;
                drag(c, 32, at, &[Point(-10., 12.), Point(-10., 12.)], now);
                Ok(())
            },
            [false, false, false],
        ),
        (
            "note tap (recolour)",
            |c, now| {
                let at = view_of_page(c, NOTE_OVER_CHART)?;
                drag(c, 33, at, &[], now);
                Ok(())
            },
            [false, false, false],
        ),
    ];
    for (name, act, want) in acts {
        now += Duration::from_millis(100);
        let before = desk(c)?.counters();
        let stats = pool.stats();
        act(c, &mut now)?;
        let frames = run_frames(c, &mut pool, book, &mut now)?;
        let after = desk(c)?.counters();
        let refreshed = sub(after.refreshes, before.refreshes);
        let renders = [
            after.renders[0] - before.renders[0],
            after.renders[1] - before.renders[1],
            after.renders[2] - before.renders[2],
        ];
        let got = [refreshed[0] > 0, refreshed[1] > 0, refreshed[2] > 0];
        ensure!(
            got == want && renders == refreshed,
            "{name}: refreshed {refreshed:?} (renders {renders:?}), expected {want:?}"
        );
        let created = pool.stats().surfaces_created - stats.surfaces_created;
        ensure!(created == 0, "{name}: {created} surfaces allocated");
        ensure!(
            after.direct_draws == before.direct_draws,
            "{name}: a cached child was drawn directly"
        );
        cases.push(json!({
            "update": name,
            "frames": frames,
            "refreshed": { "chart": refreshed[0], "pad": refreshed[1], "preview": refreshed[2] },
            "surfaces_created": created,
            "cached_draws": after.cached_draws - before.cached_draws,
        }));
    }
    // A document zoom changes every cache's resolution: each re-renders
    // once, at rest.
    now += Duration::from_millis(100);
    let before = desk(c)?.counters();
    dispatch(c, Event::Key("+"), now);
    let frames = run_frames(c, &mut pool, book, &mut now)?;
    let zoom = sub(desk(c)?.counters().refreshes, before.refreshes);
    ensure!(zoom == [1, 1, 1], "document zoom refreshed {zoom:?}");
    // Control: without caches every frame renders every child.
    desk_mut(c)?.set_caching(false);
    now += Duration::from_millis(100);
    let before = desk(c)?.counters();
    dispatch(c, Event::Key("f"), now);
    let dframes = run_frames(c, &mut pool, book, &mut now)?;
    let after = desk(c)?.counters();
    let direct = [
        after.renders[0] - before.renders[0],
        after.renders[1] - before.renders[1],
        after.renders[2] - before.renders[2],
    ];
    ensure!(
        direct.iter().all(|n| *n == u64::from(dframes)),
        "caches off: {direct:?} renders over {dframes} frames"
    );
    Ok(json!({
        "cases": cases,
        "document_zoom": { "frames": frames, "refreshed": zoom },
        "caches_off_control": { "frames": dframes, "renders": direct },
    }))
}

/// Each cached child matches its direct render.
/// Share of a child's pixels allowed to differ, cached against direct, by
/// more than [crate::images_check::AGREE_MAX]: five times M5's page
/// allowance. The card is drawn at 4/3 of its units on the iPad page, so
/// at device scale 1.25 every coordinate is scaled by 5/3, which no float
/// represents; the direct pass adds the child's origin before that scale
/// and the cache after it, and coordinates of the zoomed chart land on
/// Skia's 1/4-pixel antialiasing samples. Which side of a sample they fall
/// on then depends on float rounding inside Skia, which differs by
/// platform: Windows and macOS covered 105 and 130 of the chart's 250,500
/// pixels differently (up to 0.052%) where Linux agrees exactly, and a
/// shift of 1e-4 device pixels moves 0.6% of them on Linux. Device scales
/// 1 and 2 are exact on every target.
const AGREE_OUTLIERS_DESK: f64 = 0.001;

fn agree(book: &FontBook) -> Result<Value, String> {
    let mut cases = Vec::new();
    for device in DEVICE_SCALES {
        let (mut c, mut now) = at_desk(book)?;
        inner_stroke(&mut c, &mut now)?;
        let at = view_of_page(&c, ON_CHART)?;
        drag(&mut c, 40, at, &[], &mut now);
        dispatch(&mut c, Event::Key("+"), now);
        settle(&mut c, &mut now)?;
        dispatch(&mut c, Event::Key("Escape"), now);
        for moved in [false, true] {
            if moved {
                dispatch(&mut c, Event::Key("f"), now);
                settle(&mut c, &mut now)?;
            }
            desk_mut(&mut c)?.set_caching(true);
            let mut pool = OffscreenPool::new();
            c.refresh_caches(&mut pool.raster(book), device)
                .map_err(|e| e.to_string())?;
            for k in Kid::CACHED {
                ensure!(desk(&c)?.cache(k).is_some(), "no {} cache", k.name());
            }
            let cached = desk_surface(&c, book, device)?.pixels();
            desk_mut(&mut c)?.set_caching(false);
            let direct = desk_surface(&c, book, device)?.pixels();
            let k = c.desk_placement().1 * device;
            let mut kids = serde_json::Map::new();
            for kid in Kid::CACHED {
                let b = desk(&c)?.placement_in_card(kid).bounds();
                // Inside the frame only (the slid pad is cut by it).
                let x1 = (b.0 + b.2).min(FRAME.0 + FRAME.2);
                let r = Rect(b.0, b.1, x1 - b.0, b.3);
                let (_, v) = agrees(&cached, &direct, scale_rect(r, k));
                let share = v["share_over_max"].as_f64().unwrap_or(1.);
                ensure!(
                    share <= AGREE_OUTLIERS_DESK,
                    "device {device}, moved {moved}: {} differs: {v}",
                    kid.name()
                );
                kids.insert(kid.name().into(), v);
            }
            cases.push(json!({ "device_scale": device, "moved": moved, "children": kids }));
        }
    }
    Ok(json!({
        "max_allowed": crate::images_check::AGREE_MAX,
        "outlier_share_allowed": AGREE_OUTLIERS_DESK,
        "cases": cases,
    }))
}

/// No frames are asked for once the page and the chart rest.
fn idle(book: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_desk(book)?;
    let at = view_of_page(&c, ON_CHART)?;
    drag(&mut c, 50, at, &[], &mut now);
    dispatch(&mut c, Event::Key("+"), now);
    dispatch(&mut c, Event::Key("f"), now);
    settle(&mut c, &mut now)?;
    let end = now;
    let mut requested = 0;
    while now < end + Duration::from_secs(2) {
        now += FRAME_DT;
        requested += u32::from(dispatch(&mut c, Event::Frame, now).next_frame);
    }
    ensure!(requested == 0, "{requested} frames requested while idle");
    Ok(json!({ "frames_requested_idle_2s": requested }))
}

/// The desk at 100%, device scale 1, warm caches, a scripted stroke and a
/// recoloured note.
fn reference_surface(book: &FontBook) -> Result<RasterSurface, String> {
    let (mut c, mut now) = at_desk(book)?;
    long_stroke(&mut c, &mut now)?;
    let at = view_of_page(&c, NOTE_OVER_CHART)?;
    drag(&mut c, 60, at, &[], &mut now);
    dispatch(&mut c, Event::Key("Escape"), now);
    let mut pool = OffscreenPool::new();
    c.refresh_caches(&mut pool.raster(book), 1.)
        .map_err(|e| e.to_string())?;
    desk_surface(&c, book, 1.)
}

/// The reference capture as PNG (developer tool and CI comparison file).
pub fn desk_png(book: &FontBook) -> Result<Vec<u8>, String> {
    reference_surface(book)?
        .encode_png()
        .ok_or_else(|| "PNG encoding failed".into())
}

fn reference(book: &FontBook) -> Result<Value, String> {
    let want = decode_image(REFERENCE_PNG).ok_or("the reference PNG does not decode")?;
    let start = Instant::now();
    let got = reference_surface(book)?.pixels();
    let took = start.elapsed();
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
        "desk differs from the reference: mean {mad:.3}, {share:.4} of pixels by more than {strong}"
    );
    Ok(json!({
        "size": [got.width, got.height],
        "mean_abs_diff": mad,
        "strong_share": share,
        "max_diff": max,
        "render_ms": took.as_secs_f64() * 1e3,
    }))
}

pub fn run(book: &FontBook) -> Result<Value, String> {
    let (parent_move, parent_clip) = parent(book)?;
    Ok(json!({
        "schema": 1,
        "parent_move": parent_move,
        "parent_clip": parent_clip,
        "routing": routing(book)?,
        "capture": capture(book)?,
        "cache": cache(book)?,
        "agree": agree(book)?,
        "idle": idle(book)?,
        "reference": reference(book)?,
        "pass": true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    #[test]
    fn m6_acceptance_passes() {
        let book = bundled::book().unwrap();
        let v = run(&book).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(v["pass"], true);
    }
}
