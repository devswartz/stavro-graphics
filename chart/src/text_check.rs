//! The M8 acceptance suite for rich text, run headless on every target
//! (the demo binary on Linux, Windows and macOS, the native macOS app
//! through the FFI, and inside the wasm build in the browser). It drives
//! the real chart and its text card ([crate::text]) through the chart's own
//! [stavro_application::View] entry points in view coordinates, on a
//! controlled clock, as a host does. Geometry comes from the library's
//! [Paragraph] (what the card draws, hits and selects with) and from the
//! recorder (what the painter was asked to draw); pixels from the CPU
//! raster.
//!
//! - **Geometry**: line breaks, glyph positions, grapheme boxes and every
//!   caret rectangle, reported in full ([geometry]) so targets can be
//!   compared exactly, with digests in the summary.
//! - **Caret round trip** at zoom 100%, 125% and 161.051%: a mouse press
//!   at every caret's screen position gives back a caret at that position,
//!   the same caret where the position is unique; a touch tap the same.
//! - **Affinity**: at every soft wrap and at direction changes the two
//!   affinities stand at different places, End lands upstream at a wrap,
//!   Home downstream; each is hit back.
//! - **Movement**: Left/Right visit every visual slot and come back,
//!   Home/End, Up/Down keep their column, Shift extends, Cmd/Ctrl
//!   combinations, Left/Right collapse a selection.
//! - **Selection**: mouse drag and Shift+click across wrapped lines and
//!   mixed-direction runs; every selected grapheme and no other is under
//!   the rectangles; a touch on the caret drags it, other touches pan.
//! - **Graphemes**: a combining accent, Hangul, an emoji ZWJ family and a
//!   skin-tone emoji are single caret steps and deletions; carets stand
//!   inside the "ffi" ligature.
//! - **Zoom and device scale**: at 100%, 125%, 161.051% and device scales
//!   1, 1.25 and 2 the recorded glyphs and selection rectangles are the
//!   paragraph's, mapped through the chart transform, and the raster shows
//!   the selection colour under every selected grapheme and none under the
//!   others, and the caret where it is.
//! - **Editing and chords**: typing (also letters that are ink shortcuts),
//!   Backspace, Enter, undo and redo through Ctrl/Cmd keys, Escape, a
//!   refused character with no bundled face; chords stay over their
//!   syllables (the same caret positions) after edits.
//! - **Idle**: no frames are asked for in the 2 s after interaction.
//! - **Reference capture** against `assets/reference/m8-text.png`.

use crate::chart::{ChartConfig, FixtureChart, IPAD_PORTRAIT};
use crate::paths_check::{Tolerance, REFERENCE_TOL};
use crate::pointers::PointerRouter;
use crate::text::{TextCard, CARET, SELECTION, TEXT_CARD};
use serde_json::{json, Value};
use stavro_application::{
    dispatch, Event, Modifiers, PointerId, PointerKind, PointerPhase, PointerSample, Reply,
};
use stavro_graphics::recording::{states, Op, Surface};
use stavro_graphics::{Affine, Caret, Direction, Glyph, Painter, Paragraph, Point, Rect, Rgba};
use stavro_graphics_skia::{decode_image, FontBook, Pixels, RasterSurface};
use std::rc::Rc;
use std::time::{Duration, Instant};

macro_rules! ensure {
    ($cond:expr, $($fmt:tt)+) => {
        let ok: bool = $cond;
        if !ok {
            return Err(format!($($fmt)+));
        }
    };
}

/// The committed reference capture of the text card, device scale 1.
pub const REFERENCE_PNG: &[u8] = include_bytes!("../../assets/reference/m8-text.png");
const FRAME_DT: Duration = Duration::from_millis(16);
const WHITE: Rgba = [255, 255, 255, 255];
/// Zoom levels of the acceptance (relative to the card at 100%): 125% as
/// one pinch sample, 161.051% as five keyboard steps of 1.1.
pub const ZOOMS: [(&str, f64); 3] = [("100", 1.), ("125", 1.25), ("161.051", 1.610_51)];
pub const DEVICE_SCALES: [f64; 3] = [1., 1.25, 2.];

/// The block 0 text pieces the checks address.
const FFI: &str = "ffi";
const ACCENT: &str = "e\u{301}";
const HANGUL: &str = "한글";
const FAMILY: &str = "👩\u{200D}👩\u{200D}👧\u{200D}👦";
const THUMB: &str = "👍🏽";
const HEBREW: &str = "שלום";
const ARABIC: &str = "مرحبا";
const DEVANAGARI: &str = "कि";
/// Block 1's left-to-right run inside right-to-left text.
const LATIN_IN_RTL: &str = "Amazing Grace";

fn chart(fonts: &FontBook) -> Result<FixtureChart, String> {
    let mut c = FixtureChart::new(&ChartConfig::bundled(IPAD_PORTRAIT.1, 16.), fonts)
        .map_err(|e| e.to_string())?;
    c.set_text_measure(Rc::new(fonts.clone()));
    Ok(c)
}

fn card(c: &FixtureChart) -> Result<&TextCard, String> {
    c.text().ok_or_else(|| "the chart has no text card".into())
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

/// The chart eased to the text card (`8`), then zoomed by `zoom` about the
/// card's top-left corner.
fn at_text(fonts: &FontBook, zoom: f64) -> Result<(FixtureChart, Duration), String> {
    let mut c = chart(fonts)?;
    let mut now = Duration::from_secs(1);
    let r = dispatch(&mut c, Event::Key("8"), now);
    ensure!(r.handled, "8 was not handled");
    settle(&mut c, &mut now)?;
    ensure!(
        c.viewport().transform().scale == 1.,
        "the text card is not at 100%"
    );
    if zoom == 1.25 {
        let anchor = c.text_to_view().apply(Point(0., 0.));
        dispatch(
            &mut c,
            Event::Zoom {
                anchor,
                factor: 1.25,
            },
            now,
        );
        settle(&mut c, &mut now)?;
    } else if zoom != 1. {
        // Keyboard steps zoom about the view's centre; place the view so
        // the card's corner is the centre.
        let corner = c.text_to_view().apply(Point(0., 0.));
        c.set_view(Rect(corner.0 - 400., corner.1 - 300., 800., 600.));
        for _ in 0..5 {
            dispatch(&mut c, Event::Key("+"), now);
            settle(&mut c, &mut now)?;
        }
    }
    let got = c.viewport().transform().scale;
    ensure!(
        (got - zoom).abs() < 1e-9,
        "zoom {zoom}: the chart is at {got}"
    );
    Ok((c, now))
}

/// A point of block `b` (paragraph units) in view units.
fn view_of(c: &FixtureChart, b: usize, p: Point) -> Result<Point, String> {
    let o = card(c)?.blocks[b].origin;
    Ok(c.text_to_view().apply(Point(o.0 + p.0, o.1 + p.1)))
}

/// Where a caret is seen, in view units: its bar's middle.
fn caret_view(c: &FixtureChart, b: usize, caret: Caret) -> Result<Point, String> {
    let r = para(c, b)?
        .caret_rect(caret)
        .ok_or_else(|| format!("{caret:?} is not a caret of block {b}"))?;
    view_of(c, b, Point(r.x, (r.top + r.bottom) / 2.))
}

fn para(c: &FixtureChart, b: usize) -> Result<&Paragraph, String> {
    Ok(&card(c)?.blocks[b].para)
}

fn text_of(c: &FixtureChart, b: usize) -> Result<&str, String> {
    Ok(&card(c)?.blocks[b].doc.text)
}

fn find(c: &FixtureChart, b: usize, s: &str) -> Result<usize, String> {
    text_of(c, b)?
        .find(s)
        .ok_or_else(|| format!("block {b} has no {s:?}"))
}

/// One contact through the hosts' capture rule ([PointerRouter]): down at
/// the first point, a move per further point, up at the last. Returns the
/// reply to the down. An unclaimed contact that stays put is a click and
/// one that moves pans the chart, as on every host.
fn gesture(
    c: &mut FixtureChart,
    now: &mut Duration,
    kind: PointerKind,
    path: &[Point],
    m: Modifiers,
) -> Reply {
    let mut router = PointerRouter::new(Rect(-1e6, -1e6, 2e6, 2e6));
    let id = PointerId(match kind {
        PointerKind::Mouse => 1,
        PointerKind::Touch => 7,
        PointerKind::Pen => 9,
    });
    let send = |router: &mut PointerRouter, c: &mut FixtureChart, phase, at, now| {
        let mut s = PointerSample::new(id, kind, phase, at);
        s.modifiers = m;
        router.route(c, s, now)
    };
    *now += FRAME_DT;
    let down = send(&mut router, c, PointerPhase::Down, path[0], *now);
    for &p in &path[1..] {
        *now += FRAME_DT;
        send(&mut router, c, PointerPhase::Move, p, *now);
    }
    *now += FRAME_DT;
    send(&mut router, c, PointerPhase::Up, path[path.len() - 1], *now);
    down
}

/// `n` evenly spaced points from `a` to `b` after `a`.
fn line_to(a: Point, b: Point, n: usize) -> Vec<Point> {
    (1..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            Point(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        })
        .collect()
}

/// A mouse press and release at `at` (view units).
fn mouse_click(c: &mut FixtureChart, now: &mut Duration, at: Point, m: Modifiers) -> Reply {
    gesture(c, now, PointerKind::Mouse, &[at], m)
}

/// A mouse drag through `path` (view units), `steps` samples per segment.
fn mouse_drag(c: &mut FixtureChart, now: &mut Duration, path: &[Point], steps: usize) -> Reply {
    let mut pts = vec![path[0]];
    for w in path.windows(2) {
        pts.extend(line_to(w[0], w[1], steps));
    }
    gesture(c, now, PointerKind::Mouse, &pts, Modifiers::NONE)
}

fn key(c: &mut FixtureChart, now: &mut Duration, k: &str) -> Reply {
    *now += FRAME_DT;
    dispatch(c, Event::Key(k), *now)
}

fn mkey(c: &mut FixtureChart, now: &mut Duration, k: &str, m: Modifiers) -> Reply {
    *now += FRAME_DT;
    dispatch(
        c,
        Event::ModifiedKey {
            key: k,
            modifiers: m,
        },
        *now,
    )
}

const SHIFT: Modifiers = Modifiers::SHIFT;
const CMD: Modifiers = Modifiers {
    shift: false,
    alt: false,
    command: true,
};
const CMD_SHIFT: Modifiers = Modifiers {
    shift: true,
    alt: false,
    command: true,
};

fn focus_caret(c: &FixtureChart) -> Result<(usize, Caret), String> {
    let t = card(c)?;
    Ok((t.focus.ok_or("the text has no focus")?, t.caret))
}

/// Focus block `b` with a mouse press on `caret`.
fn place(c: &mut FixtureChart, now: &mut Duration, b: usize, caret: Caret) -> Result<(), String> {
    let at = caret_view(c, b, caret)?;
    let r = mouse_click(c, now, at, Modifiers::NONE);
    ensure!(r.handled && r.capture, "a press on block {b} was not taken");
    let (fb, got) = focus_caret(c)?;
    ensure!(
        fb == b && para(c, b)?.caret_rect(got) == para(c, b)?.caret_rect(caret),
        "a press at {caret:?} placed {got:?} in block {fb}"
    );
    Ok(())
}

/// 64-bit FNV-1a over a sequence of words.
fn fnv(words: impl IntoIterator<Item = u64>) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for w in words {
        for b in w.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

/// Every number the card draws, hits and selects with, per block: line
/// boxes and byte ranges, glyphs (face, size, id, position), grapheme boxes
/// and caret rectangles. Exact (shortest round-trip decimals).
/// The committed paragraph geometry every target must reproduce byte for
/// byte (written by `--text-check <dir>` as `m8-geometry.json`).
pub const REFERENCE_GEOMETRY: &str = include_str!("../../assets/reference/m8-geometry.json");

/// [geometry] as the exact text every target writes and compares.
pub fn geometry_text(fonts: &FontBook) -> Result<String, String> {
    Ok(format!("{:#}\n", geometry(fonts)?))
}

/// The geometry against [REFERENCE_GEOMETRY]: identical text, or a failure
/// naming how many numbers differ, by how much, and the first line.
fn same_geometry(fonts: &FontBook) -> Result<Value, String> {
    let mine = geometry_text(fonts)?;
    let want: Value =
        serde_json::from_str(REFERENCE_GEOMETRY).map_err(|e| format!("reference geometry: {e}"))?;
    let got: Value = serde_json::from_str(&mine).map_err(|e| e.to_string())?;
    let (mut numbers, mut differ, mut max, mut shape) = (0usize, 0usize, 0f64, 0usize);
    fn walk(a: &Value, b: &Value, n: &mut usize, d: &mut usize, m: &mut f64, s: &mut usize) {
        match (a, b) {
            (Value::Object(x), Value::Object(y)) if x.len() == y.len() => {
                for (k, v) in x {
                    match y.get(k) {
                        Some(w) => walk(v, w, n, d, m, s),
                        None => *s += 1,
                    }
                }
            }
            (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
                for (v, w) in x.iter().zip(y) {
                    walk(v, w, n, d, m, s);
                }
            }
            (Value::Number(x), Value::Number(y)) => {
                *n += 1;
                let (x, y) = (
                    x.as_f64().unwrap_or(f64::NAN),
                    y.as_f64().unwrap_or(f64::NAN),
                );
                if x.to_bits() != y.to_bits() {
                    *d += 1;
                    *m = m.max((x - y).abs());
                }
            }
            (x, y) if x == y => {}
            _ => *s += 1,
        }
    }
    walk(&want, &got, &mut numbers, &mut differ, &mut max, &mut shape);
    if mine == REFERENCE_GEOMETRY {
        return Ok(json!({ "identical": true, "bytes": mine.len(), "numbers": numbers }));
    }
    let first = REFERENCE_GEOMETRY
        .lines()
        .zip(mine.lines())
        .position(|(a, b)| a != b)
        .map_or(0, |i| i + 1);
    Err(format!(
        "the paragraph geometry differs from assets/reference/m8-geometry.json: \
         {differ} of {numbers} numbers (max |Δ| {max:e}), {shape} structural or text \
         differences, first at line {first}"
    ))
}

pub fn geometry(fonts: &FontBook) -> Result<Value, String> {
    let c = chart(fonts)?;
    let t = card(&c)?;
    let mut blocks = Vec::new();
    for b in &t.blocks {
        let p = &b.para;
        let lines: Vec<Value> = p
            .lines
            .iter()
            .map(|l| {
                json!({
                    "range": [l.range.start, l.range.end],
                    "top": l.top, "bottom": l.bottom, "baseline": l.baseline,
                    "left": l.left, "width": l.width,
                    "glyphs": l.runs.iter().map(|r| json!({
                        "font": r.font.0, "size": r.size,
                        "glyphs": r.glyphs.iter().map(|g| json!([g.id, g.x, g.y, g.cluster])).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        let graphemes: Vec<Value> = p
            .graphemes
            .iter()
            .map(|g| json!([g.range.start, g.range.end, g.line, g.x0, g.x1, g.rtl]))
            .collect();
        let carets: Vec<Value> = p
            .carets()
            .into_iter()
            .filter_map(|k| {
                let r = p.caret_rect(k)?;
                Some(json!([
                    k.offset,
                    format!("{:?}", k.affinity),
                    r.line,
                    r.x,
                    r.top,
                    r.bottom
                ]))
            })
            .collect();
        let chords: Vec<Value> = b
            .chords()
            .iter()
            .map(|(_, r)| json!([r.0, r.1, r.2, r.3]))
            .collect();
        blocks.push(json!({
            "base": format!("{:?}", b.base),
            "origin": [b.origin.0, b.origin.1],
            "text": b.doc.text,
            "width": p.width, "height": p.height,
            "lines": lines,
            "graphemes": graphemes,
            "carets": carets,
            "chords": chords,
        }));
    }
    Ok(json!({ "schema": 1, "card": [TEXT_CARD.0, TEXT_CARD.1], "blocks": blocks }))
}

/// Digests and counts of [geometry] for the summary.
fn layout(fonts: &FontBook) -> Result<Value, String> {
    let c = chart(fonts)?;
    let t = card(&c)?;
    let mut rows = Vec::new();
    for (i, b) in t.blocks.iter().enumerate() {
        let p = &b.para;
        let glyphs: Vec<u64> = p
            .lines
            .iter()
            .flat_map(|l| &l.runs)
            .flat_map(|r| {
                r.glyphs.iter().flat_map(move |g| {
                    [
                        u64::from(r.font.0),
                        r.size.to_bits(),
                        u64::from(g.id),
                        g.x.to_bits(),
                        g.y.to_bits(),
                        g.cluster as u64,
                    ]
                })
            })
            .collect();
        let carets: Vec<u64> = p
            .carets()
            .into_iter()
            .filter_map(|k| p.caret_rect(k).map(|r| (k, r)))
            .flat_map(|(k, r)| {
                [
                    k.offset as u64,
                    u64::from(k.affinity == stavro_graphics::Affinity::Upstream),
                    r.line as u64,
                    r.x.to_bits(),
                    r.top.to_bits(),
                    r.bottom.to_bits(),
                ]
            })
            .collect();
        let breaks: Vec<usize> = p.lines.iter().map(|l| l.range.start).collect();
        ensure!(
            p.lines.len() >= 3,
            "block {i} wraps to {} lines, want at least 3",
            p.lines.len()
        );
        // Lines tile and every byte is on exactly one line.
        let mut at = 0;
        for l in &p.lines {
            ensure!(l.range.start == at, "block {i}: lines do not tile the text");
            at = l.range.end;
        }
        ensure!(at == p.text_len, "block {i}: lines do not cover the text");
        rows.push(json!({
            "block": i,
            "base": format!("{:?}", b.base),
            "lines": p.lines.len(),
            "line_starts": breaks,
            "graphemes": p.graphemes.len(),
            "glyphs": glyphs.len() / 6,
            "carets": carets.len() / 6,
            "glyph_digest": fnv(glyphs),
            "caret_digest": fnv(carets),
            "width": p.width,
            "height": p.height,
        }));
    }
    Ok(json!({ "blocks": rows }))
}

/// A press at every caret's screen position (mouse) and a tap at some
/// (touch), at each zoom.
fn roundtrip(fonts: &FontBook) -> Result<Value, String> {
    let mut rows = Vec::new();
    for (name, zoom) in ZOOMS {
        let (mut c, mut now) = at_text(fonts, zoom)?;
        let (mut n, mut unique, mut shared, mut upstream, mut taps) = (0, 0, 0, 0, 0);
        let mut worst: f64 = 0.;
        for b in 0..card(&c)?.blocks.len() {
            let carets = para(&c, b)?.carets();
            for (i, &k) in carets.iter().enumerate() {
                let p = para(&c, b)?;
                let r = p.caret_rect(k).ok_or("caret without a rect")?;
                let same = carets
                    .iter()
                    .filter(|&&o| p.caret_rect(o) == Some(r))
                    .count();
                let at = caret_view(&c, b, k)?;
                let rep = mouse_click(&mut c, &mut now, at, Modifiers::NONE);
                ensure!(rep.handled, "zoom {name}: press at {k:?} not handled");
                let (fb, got) = focus_caret(&c)?;
                let p = para(&c, b)?;
                ensure!(
                    fb == b && p.caret_rect(got) == Some(r),
                    "zoom {name}: block {b} {k:?} at {r:?} came back as {got:?} {:?}",
                    p.caret_rect(got)
                );
                ensure!(
                    p.caret(got) == Some(got),
                    "hit returned a non-canonical caret"
                );
                // The bar is drawn where the caret maps to, in view units.
                let bar = card(&c)?.caret_box().ok_or("no caret bar")?;
                let seen = c.text_to_view().apply(Point(bar.0 + bar.2 / 2., 0.)).0;
                worst = worst.max((seen - at.0).abs());
                if same == 1 {
                    ensure!(
                        got == k,
                        "zoom {name}: block {b}: unique {k:?} came back as {got:?}"
                    );
                    unique += 1;
                } else {
                    shared += 1;
                }
                upstream += usize::from(k.affinity == stavro_graphics::Affinity::Upstream);
                n += 1;
                // Every fifth caret also by touch tap.
                if i % 5 == 0 {
                    gesture(&mut c, &mut now, PointerKind::Touch, &[at], Modifiers::NONE);
                    let (fb, got) = focus_caret(&c)?;
                    ensure!(
                        fb == b && para(&c, b)?.caret_rect(got) == Some(r),
                        "zoom {name}: tap at {k:?} placed {got:?}"
                    );
                    taps += 1;
                }
            }
        }
        ensure!(shared > 0 && upstream > 0, "no ambiguous positions tested");
        ensure!(
            worst < 1e-9,
            "zoom {name}: the caret bar is drawn {worst} view units from its hit point"
        );
        rows.push(json!({
            "zoom": name, "carets": n, "unique": unique, "shared_position": shared,
            "upstream": upstream, "touch_taps": taps, "bar_offset_max": worst,
        }));
    }
    Ok(json!({ "zooms": rows }))
}

/// Two affinities at soft wraps and direction changes; End and Home at a
/// wrap; each position hit back.
fn affinity(fonts: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_text(fonts, 1.)?;
    let mut wraps = Vec::new();
    for b in 0..card(&c)?.blocks.len() {
        let starts: Vec<usize> = para(&c, b)?
            .lines
            .iter()
            .skip(1)
            .map(|l| l.range.start)
            .collect();
        for (i, w) in starts.into_iter().enumerate() {
            let p = para(&c, b)?;
            let up = p
                .caret(Caret::upstream(w))
                .filter(|k| k.affinity == stavro_graphics::Affinity::Upstream)
                .ok_or_else(|| format!("block {b}: no upstream caret at wrap {w}"))?;
            let down = Caret::downstream(w);
            let (ru, rd) = (
                p.caret_rect(up).ok_or("rect")?,
                p.caret_rect(down).ok_or("rect")?,
            );
            ensure!(
                ru.line == i && rd.line == i + 1,
                "block {b} wrap {w}: upstream on line {}, downstream on line {}",
                ru.line,
                rd.line
            );
            // End on the earlier line lands upstream at the wrap (on that
            // line), Home on the next line downstream.
            let first = p.lines[i].range.start;
            place(&mut c, &mut now, b, Caret::downstream(first))?;
            key(&mut c, &mut now, "End");
            let (_, got) = focus_caret(&c)?;
            ensure!(
                got == up,
                "block {b}: End on line {i} gave {got:?}, want {up:?}"
            );
            key(&mut c, &mut now, "ArrowDown");
            key(&mut c, &mut now, "Home");
            let (_, got) = focus_caret(&c)?;
            ensure!(
                got == down,
                "block {b}: Home on line {} gave {got:?}",
                i + 1
            );
            for k in [up, down] {
                place(&mut c, &mut now, b, k)?;
                let (_, got) = focus_caret(&c)?;
                ensure!(
                    got == k || shared(para(&c, b)?, k) > 1,
                    "block {b}: a press at {k:?} gave {got:?}"
                );
            }
            wraps.push(json!({
                "block": b, "offset": w,
                "upstream": [ru.line, ru.x], "downstream": [rd.line, rd.x],
            }));
        }
    }
    // Direction changes: where an LTR run meets an RTL one in block 0 and
    // the Latin run inside block 1's RTL text.
    let mut bidi = Vec::new();
    for (b, s) in [(0, HEBREW), (0, ARABIC), (1, LATIN_IN_RTL)] {
        let start = find(&c, b, s)?;
        for o in [start, start + s.len()] {
            let p = para(&c, b)?;
            let (Some(u), Some(d)) = (p.caret(Caret::upstream(o)), p.caret(Caret::downstream(o)))
            else {
                return Err(format!("block {b}: offset {o} has no carets"));
            };
            let (ru, rd) = (
                p.caret_rect(u).ok_or("rect")?,
                p.caret_rect(d).ok_or("rect")?,
            );
            if u == d {
                continue;
            }
            ensure!(
                ru != rd,
                "block {b} offset {o}: two canonical carets at one position"
            );
            // A press gives back a caret at the same position (`place`
            // checks); the same caret where no other offset shares it.
            let mut exact = 0;
            for k in [u, d] {
                place(&mut c, &mut now, b, k)?;
                let (_, got) = focus_caret(&c)?;
                if shared(para(&c, b)?, k) == 1 {
                    ensure!(got == k, "block {b}: a press at {k:?} gave {got:?}");
                    exact += 1;
                }
            }
            bidi.push(json!({
                "block": b, "at": s, "offset": o,
                "upstream": [ru.line, ru.x], "downstream": [rd.line, rd.x],
                "unique_positions": exact,
            }));
        }
    }
    ensure!(
        bidi.len() >= 3,
        "only {} direction changes with two carets",
        bidi.len()
    );
    Ok(json!({ "wraps": wraps, "direction_changes": bidi }))
}

/// How many canonical carets stand where `k` does.
fn shared(p: &Paragraph, k: Caret) -> usize {
    let r = p.caret_rect(k);
    p.carets().iter().filter(|&&o| p.caret_rect(o) == r).count()
}

/// Visual slots per line: graphemes (without line breaks) plus one.
fn slots(p: &Paragraph) -> usize {
    (0..p.lines.len())
        .map(|li| {
            p.graphemes
                .iter()
                .filter(|g| g.line == li && !g.newline)
                .count()
                + 1
        })
        .sum()
}

/// Arrow keys, Home/End, Shift and Cmd/Ctrl through the chart.
fn movement(fonts: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_text(fonts, 1.)?;
    let mut rows = Vec::new();
    for b in 0..card(&c)?.blocks.len() {
        let p = para(&c, b)?;
        // Right walks forward through the text in a left-to-right block and
        // backward in a right-to-left one, crossing to the next line in that
        // order: start at the left end of the first (or last) line.
        let first = match p.base {
            Direction::Ltr => 0,
            Direction::Rtl => p.lines.len() - 1,
        };
        let start = p.hit_line(first, -1.);
        let want = slots(p);
        place(&mut c, &mut now, b, start)?;
        let mut seen = vec![focus_caret(&c)?.1];
        for _ in 0..10_000 {
            let r = key(&mut c, &mut now, "ArrowRight");
            ensure!(r.handled, "ArrowRight not handled");
            let k = focus_caret(&c)?.1;
            if Some(&k) == seen.last() {
                break;
            }
            seen.push(k);
        }
        ensure!(
            seen.len() == want,
            "block {b}: Right visited {} positions, want {want}",
            seen.len()
        );
        // Each step moves to a different screen position, left to right
        // within a line.
        let p = para(&c, b)?;
        for w in seen.windows(2) {
            let (a, z) = (
                p.caret_rect(w[0]).ok_or("rect")?,
                p.caret_rect(w[1]).ok_or("rect")?,
            );
            ensure!(
                (z.line == a.line && z.x > a.x) || z.line != a.line,
                "block {b}: Right went from {:?} to {:?}",
                w[0],
                w[1]
            );
        }
        for i in (0..seen.len() - 1).rev() {
            key(&mut c, &mut now, "ArrowLeft");
            let k = focus_caret(&c)?.1;
            let p = para(&c, b)?;
            ensure!(
                p.caret_rect(k) == p.caret_rect(seen[i]),
                "block {b}: Left back to slot {i} gave {k:?}, want {:?}",
                seen[i]
            );
        }
        // Up and Down keep the column.
        let column = {
            let p = para(&c, b)?;
            p.hit_line(0, p.lines[0].left + p.lines[0].width / 3.)
        };
        place(&mut c, &mut now, b, column)?;
        let k0 = focus_caret(&c)?.1;
        let x0 = para(&c, b)?.caret_rect(k0).ok_or("rect")?.x;
        let lines = para(&c, b)?.lines.len();
        let mut drift: f64 = 0.;
        for _ in 1..lines {
            key(&mut c, &mut now, "ArrowDown");
            let k = focus_caret(&c)?.1;
            let p = para(&c, b)?;
            let r = p.caret_rect(k).ok_or("rect")?;
            // The nearest boundary: within the widest grapheme of the line.
            let widest = p
                .graphemes
                .iter()
                .filter(|g| g.line == r.line)
                .map(|g| g.x1 - g.x0)
                .fold(0., f64::max);
            drift = drift.max((r.x - x0).abs());
            ensure!(
                (r.x - x0).abs() <= widest
                    || r.x <= p.lines[r.line].left + 0.01
                    || r.x >= p.lines[r.line].left + p.lines[r.line].width - 0.01,
                "block {b}: Down moved to x {} from column {x0}",
                r.x
            );
        }
        for _ in 1..lines {
            key(&mut c, &mut now, "ArrowUp");
        }
        let back = focus_caret(&c)?.1;
        ensure!(
            para(&c, b)?.caret_rect(back) == para(&c, b)?.caret_rect(k0),
            "block {b}: Down then Up returned to {back:?}, not {k0:?}"
        );
        // Shift+Right extends, the anchor stays; Left collapses to the
        // selection's visual left end.
        for _ in 0..4 {
            ensure!(
                mkey(&mut c, &mut now, "ArrowRight", SHIFT).handled,
                "Shift+Right not handled"
            );
        }
        let t = card(&c)?;
        ensure!(
            t.anchor == back && !t.selection().is_empty(),
            "block {b}: Shift+Right did not extend from the anchor"
        );
        key(&mut c, &mut now, "ArrowLeft");
        let t = card(&c)?;
        ensure!(
            t.selection().is_empty()
                && para(&c, b)?.caret_rect(t.caret) == para(&c, b)?.caret_rect(back),
            "block {b}: Left did not collapse to the left end"
        );
        // Home/End and their Cmd/Ctrl forms.
        key(&mut c, &mut now, "Home");
        let home = focus_caret(&c)?.1;
        key(&mut c, &mut now, "End");
        let end = focus_caret(&c)?.1;
        mkey(&mut c, &mut now, "ArrowLeft", CMD);
        ensure!(
            focus_caret(&c)?.1 == home,
            "block {b}: Cmd+Left is not Home"
        );
        mkey(&mut c, &mut now, "ArrowRight", CMD);
        ensure!(focus_caret(&c)?.1 == end, "block {b}: Cmd+Right is not End");
        let line = para(&c, b)?.caret_rect(home).ok_or("rect")?.line;
        let range = para(&c, b)?.lines[line].range.clone();
        ensure!(
            home.offset == range.start && end.offset <= range.end && end.offset > home.offset,
            "block {b}: Home {home:?} / End {end:?} outside line {line} {range:?}"
        );
        mkey(&mut c, &mut now, "ArrowDown", CMD_SHIFT);
        let t = card(&c)?;
        ensure!(
            t.caret.offset == t.blocks[b].doc.text.len() && t.anchor == end,
            "block {b}: Cmd+Shift+Down did not select to the end"
        );
        mkey(&mut c, &mut now, "ArrowUp", CMD);
        ensure!(
            focus_caret(&c)?.1.offset == 0,
            "block {b}: Cmd+Up is not the start"
        );
        mkey(&mut c, &mut now, "a", CMD);
        let t = card(&c)?;
        ensure!(
            t.selection() == (0..t.blocks[b].doc.text.len()),
            "block {b}: Cmd+A did not select the block"
        );
        rows.push(json!({
            "block": b, "right_left_slots": seen.len(), "lines": lines,
            "column_drift_max": drift,
        }));
    }
    Ok(json!({ "blocks": rows }))
}

/// Each grapheme's box middle (paragraph units) is under a selection
/// rectangle exactly when the grapheme is selected.
fn selection_covers(
    p: &Paragraph,
    range: &std::ops::Range<usize>,
) -> Result<(usize, usize), String> {
    let rects = p.selection_rects(range.clone());
    let inside = |pt: Point| {
        rects
            .iter()
            .any(|r| pt.0 >= r.0 && pt.0 <= r.0 + r.2 && pt.1 >= r.1 && pt.1 <= r.1 + r.3)
    };
    let (mut sel, mut other) = (0, 0);
    for g in p.graphemes.iter().filter(|g| !g.newline && g.x1 > g.x0) {
        let l = &p.lines[g.line];
        let mid = Point((g.x0 + g.x1) / 2., (l.top + l.bottom) / 2.);
        let selected = g.range.start >= range.start && g.range.end <= range.end;
        ensure!(
            inside(mid) == selected,
            "grapheme {:?} (selected {selected}) and the rectangles disagree",
            g.range
        );
        if selected {
            sel += 1;
        } else {
            other += 1;
        }
    }
    Ok((sel, other))
}

/// Lines a selection's rectangles cover.
fn rect_lines(p: &Paragraph, range: std::ops::Range<usize>) -> Vec<usize> {
    let mut out: Vec<usize> = p
        .selection_rects(range)
        .iter()
        .filter_map(|r| {
            p.lines
                .iter()
                .position(|l| r.1 + r.3 / 2. > l.top && r.1 + r.3 / 2. < l.bottom)
        })
        .collect();
    out.dedup();
    out
}

/// Drag and Shift+click selection across wraps and direction changes;
/// touch on the caret, touch elsewhere.
fn select(fonts: &FontBook) -> Result<Value, String> {
    let mut rows = Vec::new();
    for (name, zoom) in ZOOMS {
        let (mut c, mut now) = at_text(fonts, zoom)?;
        // Block 0: from inside "official" (line 0) to inside the Hangul
        // (a later line), through the middle of the paragraph.
        let from = find(&c, 0, "official")? + 3;
        let to = find(&c, 0, HANGUL)? + 3;
        let a = caret_view(&c, 0, Caret::downstream(from))?;
        let z = caret_view(&c, 0, Caret::downstream(to))?;
        let mid = view_of(&c, 0, Point(PARA_MID, para(&c, 0)?.height / 2.))?;
        let r = mouse_drag(&mut c, &mut now, &[a, mid, z], 6);
        ensure!(r.capture, "zoom {name}: the drag's press was not captured");
        let t = card(&c)?;
        ensure!(
            t.selection() == (from..to) && t.anchor.offset == from,
            "zoom {name}: drag selected {:?}, want {from}..{to}",
            t.selection()
        );
        let lines = rect_lines(para(&c, 0)?, from..to);
        ensure!(lines.len() >= 2, "zoom {name}: the drag stayed on one line");
        let (sel0, _) = selection_covers(para(&c, 0)?, &(from..to))?;
        // Shift+click extends from the same anchor to the last line.
        let last = para(&c, 0)?.lines.len() - 1;
        let end = para(&c, 0)?.lines[last].range.start + 2;
        let at = caret_view(&c, 0, Caret::downstream(end))?;
        mouse_click(&mut c, &mut now, at, SHIFT);
        let t = card(&c)?;
        ensure!(
            t.selection() == (from..end),
            "zoom {name}: Shift+click gave {:?}, want {from}..{end}",
            t.selection()
        );
        let shift_lines = rect_lines(para(&c, 0)?, from..end);
        ensure!(
            shift_lines.len() == last + 1,
            "zoom {name}: Shift+click selection covers lines {shift_lines:?}"
        );
        selection_covers(para(&c, 0)?, &(from..end))?;
        // Block 1 (right-to-left): from inside the Latin run into the
        // Hebrew after it. The selection is one logical range shown as
        // separate pieces where the directions meet.
        let latin = find(&c, 1, LATIN_IN_RTL)?;
        let (from1, to1) = (latin + 4, latin + LATIN_IN_RTL.len() + 9);
        let a = caret_view(&c, 1, Caret::downstream(from1))?;
        let z = caret_view(&c, 1, Caret::downstream(to1))?;
        mouse_drag(&mut c, &mut now, &[a, z], 8);
        let t = card(&c)?;
        ensure!(
            t.focus == Some(1) && t.selection() == (from1..to1),
            "zoom {name}: block 1 drag selected {:?}, want {from1}..{to1}",
            t.selection()
        );
        let pieces = para(&c, 1)?.selection_rects(from1..to1).len();
        ensure!(
            pieces >= 2,
            "zoom {name}: mixed-direction selection in {pieces} piece"
        );
        let (sel1, _) = selection_covers(para(&c, 1)?, &(from1..to1))?;
        // Touch: a tap places the caret; a touch on the caret drags it; a
        // touch elsewhere in the text pans the chart instead.
        let tap_at = caret_view(&c, 0, Caret::downstream(from))?;
        let r = gesture(
            &mut c,
            &mut now,
            PointerKind::Touch,
            &[tap_at],
            Modifiers::NONE,
        );
        ensure!(
            !r.capture,
            "zoom {name}: a tap away from the caret was captured"
        );
        ensure!(
            focus_caret(&c)? == (0, Caret::downstream(from)),
            "zoom {name}: a tap did not place the caret"
        );
        let goal = z_of(&c, to)?;
        let mut path = vec![tap_at];
        path.extend(line_to(tap_at, goal, 8));
        let r = gesture(&mut c, &mut now, PointerKind::Touch, &path, Modifiers::NONE);
        ensure!(r.capture, "zoom {name}: a touch on the caret was not taken");
        ensure!(
            card(&c)?.selection() == (from..to),
            "zoom {name}: touch drag of the caret selected {:?}",
            card(&c)?.selection()
        );
        let before = c.viewport().transform();
        let far = caret_view(&c, 0, Caret::downstream(find(&c, 0, "sing")?))?;
        let mut path = vec![far];
        path.extend(line_to(far, Point(far.0, far.1 - 48.), 6));
        let r = gesture(&mut c, &mut now, PointerKind::Touch, &path, Modifiers::NONE);
        ensure!(
            !r.capture,
            "zoom {name}: a touch away from the caret was captured by the text"
        );
        settle(&mut c, &mut now)?;
        let after = c.viewport().transform();
        ensure!(
            card(&c)?.selection() == (from..to) && after.offset != before.offset,
            "zoom {name}: a touch drag off the caret did not pan (or changed the selection)"
        );
        rows.push(json!({
            "zoom": name,
            "drag": [from, to], "drag_lines": lines, "drag_graphemes": sel0,
            "shift_click": [from, end], "shift_lines": shift_lines,
            "mixed": [from1, to1], "mixed_pieces": pieces, "mixed_graphemes": sel1,
        }));
    }
    Ok(json!({ "zooms": rows }))
}

/// A horizontal point through the paragraph's middle.
const PARA_MID: f64 = crate::text::PARA_WIDTH / 2.;

fn z_of(c: &FixtureChart, to: usize) -> Result<Point, String> {
    caret_view(c, 0, Caret::downstream(to))
}

/// Complex characters are single caret steps and deletions; the "ffi"
/// ligature has carets inside.
fn graphemes(fonts: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_text(fonts, 1.)?;
    let mut rows = Vec::new();
    for s in [ACCENT, HANGUL, FAMILY, THUMB, DEVANAGARI, ARABIC] {
        let at = find(&c, 0, s)?;
        let p = para(&c, 0)?;
        let first = p
            .graphemes
            .iter()
            .find(|g| g.range.start == at)
            .ok_or_else(|| format!("no grapheme starts at {s:?}"))?
            .range
            .clone();
        for o in first.start + 1..first.end {
            ensure!(!p.is_boundary(o), "{s:?}: a caret stands inside at {o}");
        }
        // Step across it with Right (in its direction) from the boundary
        // before it: the caret moves by the whole grapheme.
        place(&mut c, &mut now, 0, Caret::downstream(first.start))?;
        let rtl = para(&c, 0)?
            .graphemes
            .iter()
            .any(|g| g.range == first && g.rtl);
        key(
            &mut c,
            &mut now,
            if rtl { "ArrowLeft" } else { "ArrowRight" },
        );
        let k = focus_caret(&c)?.1;
        ensure!(
            k.offset == first.end,
            "{s:?}: one step went to {}, want {}",
            k.offset,
            first.end
        );
        // Backspace after it removes it whole; undo restores it.
        let text = text_of(&c, 0)?.to_owned();
        let r = key(&mut c, &mut now, "Backspace");
        ensure!(r.handled, "Backspace not handled");
        let after = text_of(&c, 0)?;
        let want = format!("{}{}", &text[..first.start], &text[first.end..]);
        ensure!(
            after == want,
            "{s:?}: Backspace removed {} bytes, want {}",
            text.len() - after.len(),
            first.len()
        );
        mkey(&mut c, &mut now, "z", CMD);
        ensure!(
            text_of(&c, 0)? == text,
            "{s:?}: undo did not restore the text"
        );
        rows.push(json!({ "text": s, "bytes": first.len(), "chars": s.chars().count() }));
    }
    // The ligature: one glyph for three letters, two carets inside it at
    // distinct places between its edges, each hit back by a press.
    let ffi = find(&c, 0, FFI)?;
    let p = para(&c, 0)?;
    let glyphs = p
        .lines
        .iter()
        .flat_map(|l| &l.runs)
        .flat_map(|r| &r.glyphs)
        .filter(|g| (ffi..ffi + 3).contains(&g.cluster))
        .count();
    ensure!(
        glyphs == 1,
        "\"ffi\" is drawn with {glyphs} glyphs, want one ligature"
    );
    let x = |o: usize| p.caret_rect(Caret::downstream(o)).map(|r| r.x);
    let xs: Vec<f64> = (0..4).filter_map(|i| x(ffi + i)).collect();
    ensure!(
        xs.len() == 4 && xs.windows(2).all(|w| w[0] < w[1]),
        "carets through the ligature are not ordered: {xs:?}"
    );
    for o in [ffi + 1, ffi + 2] {
        place(&mut c, &mut now, 0, Caret::downstream(o))?;
        ensure!(
            focus_caret(&c)?.1.offset == o,
            "a press inside the ligature missed {o}"
        );
    }
    Ok(json!({ "clusters": rows, "ligature": { "glyphs": glyphs, "caret_x": xs } }))
}

/// The card's ops in view units (the chart's zoom applied).
fn record(c: &FixtureChart) -> Result<Vec<Op>, String> {
    let mut s = Surface::default();
    {
        let mut p = s.painter();
        p.concat(c.text_to_view());
        card(c)?.render(&mut p);
    }
    Ok(s.ops)
}

/// Close to `want` (sum of channel differences).
fn near(px: &[u8], want: Rgba, tol: u32) -> bool {
    (0..3)
        .map(|i| u32::from(px[i].abs_diff(want[i])))
        .sum::<u32>()
        <= tol
}

/// View units per card unit.
fn view_per_card(c: &FixtureChart) -> f64 {
    c.text_placement().1 * c.viewport().transform().scale
}

/// The card alone at `device` pixels per view unit, top-left at 0.
fn card_surface(c: &FixtureChart, fonts: &FontBook, device: f64) -> Result<RasterSurface, String> {
    let k = view_per_card(c);
    let (w, h) = (
        (TEXT_CARD.0 * k * device).ceil() as u32,
        (TEXT_CARD.1 * k * device).ceil() as u32,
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

fn close(a: Point, b: Point) -> bool {
    (a.0 - b.0).abs() <= 1e-9 * (1. + b.0.abs()) && (a.1 - b.1).abs() <= 1e-9 * (1. + b.1.abs())
}

/// The selection used for the zoom, pixel and reference checks: block 0
/// from "official" across the wrap to the end of the Hangul.
fn fixed_selection(c: &FixtureChart) -> Result<std::ops::Range<usize>, String> {
    Ok(find(c, 0, "official")?..find(c, 0, HANGUL)? + HANGUL.len())
}

/// Recorded glyphs and selection rectangles against the paragraph, and the
/// raster against both, at each zoom and device scale.
fn zoom(fonts: &FontBook) -> Result<Value, String> {
    let mut rows = Vec::new();
    for (name, zoom) in ZOOMS {
        let (mut c, mut now) = at_text(fonts, zoom)?;
        let range = fixed_selection(&c)?;
        let a = caret_view(&c, 0, Caret::downstream(range.start))?;
        let z = caret_view(
            &c,
            0,
            para(&c, 0)?
                .caret(Caret::upstream(range.end))
                .ok_or("caret")?,
        )?;
        mouse_drag(&mut c, &mut now, &[a, z], 10);
        ensure!(
            card(&c)?.selection() == range,
            "zoom {name}: dragged {:?}, want {range:?}",
            card(&c)?.selection()
        );
        let ops = record(&c)?;
        let st = states(&ops);
        let m = c.text_to_view();
        // Every glyph the paragraphs place is drawn where they say.
        let mut drawn: Vec<(u32, u16, Point)> = Vec::new();
        let mut fills = Vec::new();
        for (i, op) in ops.iter().enumerate() {
            match op {
                Op::Text(font, _, glyphs, _) => {
                    for g in glyphs {
                        drawn.push((font.0, g.id, st[i].matrix.apply(g.baseline)));
                    }
                }
                Op::Fill(r, color) if *color == SELECTION => {
                    let p0 = st[i].matrix.apply(Point(r.0, r.1));
                    let p1 = st[i].matrix.apply(Point(r.0 + r.2, r.1 + r.3));
                    fills.push((p0, p1));
                }
                _ => {}
            }
        }
        let mut glyphs = 0;
        for b in &card(&c)?.blocks {
            for (run, _) in b.para.placed(b.origin) {
                let font = run.font;
                for Glyph { id, baseline } in run.glyphs {
                    let want = m.apply(baseline);
                    ensure!(
                        drawn
                            .iter()
                            .any(|(f, g, at)| *f == font.0 && *g == id && close(*at, want)),
                        "zoom {name}: glyph {id} of face {} not drawn at {want:?}",
                        font.0
                    );
                    glyphs += 1;
                }
            }
        }
        let b0 = &card(&c)?.blocks[0];
        let want: Vec<(Point, Point)> = b0
            .para
            .selection_rects(range.clone())
            .iter()
            .map(|r| {
                (
                    m.apply(Point(b0.origin.0 + r.0, b0.origin.1 + r.1)),
                    m.apply(Point(b0.origin.0 + r.0 + r.2, b0.origin.1 + r.1 + r.3)),
                )
            })
            .collect();
        ensure!(
            fills.len() == want.len()
                && fills
                    .iter()
                    .zip(&want)
                    .all(|(f, w)| close(f.0, w.0) && close(f.1, w.1)),
            "zoom {name}: drawn selection {fills:?}, the paragraph's {want:?}"
        );
        // Pixels: the selection colour under every selected grapheme and
        // none under the others; the caret where it is.
        let k = view_per_card(&c);
        let mut dev_rows = Vec::new();
        for device in DEVICE_SCALES {
            let px = card_surface(&c, fonts, device)?.pixels();
            let s = k * device;
            let at = |x: f64, y: f64| -> &[u8] {
                let (x, y) = (
                    (x.max(0.) as u32).min(px.width - 1),
                    (y.max(0.) as u32).min(px.height - 1),
                );
                let i = ((y * px.width + x) * 4) as usize;
                &px.data[i..i + 4]
            };
            let (mut checked_sel, mut checked_other, mut stray) = (0, 0, 0);
            for g in b0.para.graphemes.iter().filter(|g| !g.newline) {
                let l = &b0.para.lines[g.line];
                let (x0, x1) = (
                    (b0.origin.0 + g.x0) * s + 1.5,
                    (b0.origin.0 + g.x1) * s - 1.5,
                );
                let (y0, y1) = (
                    (b0.origin.1 + l.top) * s + 1.5,
                    (b0.origin.1 + l.bottom) * s - 1.5,
                );
                if x1 - x0 < 1. {
                    continue;
                }
                let mut hits = 0;
                let mut y = y0.ceil();
                while y < y1 {
                    let mut x = x0.ceil();
                    while x < x1 {
                        hits += usize::from(near(at(x, y), SELECTION, 12));
                        x += 1.;
                    }
                    y += 1.;
                }
                let selected = g.range.start >= range.start && g.range.end <= range.end;
                if selected {
                    ensure!(
                        hits > 0,
                        "zoom {name} device {device}: no selection colour under {:?}",
                        g.range
                    );
                    checked_sel += 1;
                } else {
                    stray += hits;
                    checked_other += 1;
                }
            }
            ensure!(
                stray == 0,
                "zoom {name} device {device}: {stray} selection pixels under unselected graphemes"
            );
            let bar = card(&c)?.caret_box().ok_or("no caret")?;
            let cx = (bar.0 + bar.2 / 2.) * s;
            let cy = (bar.1 + bar.3 / 2.) * s;
            ensure!(
                (-1..=1).any(|d| near(at(cx + f64::from(d), cy), CARET, 60)),
                "zoom {name} device {device}: no caret colour at the caret ({cx}, {cy})"
            );
            dev_rows.push(json!({
                "device": device, "size": [px.width, px.height],
                "selected_graphemes": checked_sel, "other_graphemes": checked_other,
            }));
        }
        rows.push(json!({
            "zoom": name, "scale": c.viewport().transform().scale,
            "glyphs": glyphs, "selection_rects": fills.len(), "devices": dev_rows,
        }));
    }
    Ok(json!({ "zooms": rows }))
}

/// Each chord's edge stands at its syllable's caret (the same paragraph
/// numbers): the left edge over left-to-right text, the right edge over
/// right-to-left text; it sits in the lane above the line.
fn chords_on_syllables(c: &FixtureChart) -> Result<usize, String> {
    let mut n = 0;
    for (i, b) in card(c)?.blocks.iter().enumerate() {
        ensure!(
            b.chords().len() == b.doc.chords.len(),
            "block {i}: {} chords placed for {}",
            b.chords().len(),
            b.doc.chords.len()
        );
        for ((at, name), (_, r)) in b.doc.chords.iter().zip(b.chords()) {
            let k = b.para.caret_rect(Caret::downstream(*at)).ok_or("rect")?;
            let rtl = b
                .para
                .graphemes
                .iter()
                .any(|g| g.range.start == *at && g.rtl);
            let edge = if rtl { r.0 + r.2 } else { r.0 };
            ensure!(
                (edge - (b.origin.0 + k.x)).abs() < 1e-9,
                "block {i}: chord {name} at {edge}, its syllable at {}",
                b.origin.0 + k.x
            );
            ensure!(
                r.1 + r.3 <= b.origin.1 + k.top + 1e-9,
                "block {i}: chord {name} overlaps its line"
            );
            n += 1;
        }
    }
    Ok(n)
}

/// Typing, deleting, line breaks, undo and redo through the chart's keys;
/// refused edits; chords following their syllables.
fn editing(fonts: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_text(fonts, 1.)?;
    let original = text_of(&c, 0)?.to_owned();
    let chords0 = chords_on_syllables(&c)?;
    let at = find(&c, 0, "the")?;
    place(&mut c, &mut now, 0, Caret::downstream(at))?;
    ensure!(c.text_focused(), "the chart does not report text focus");
    // Typing: letters that are ink and chart shortcuts elsewhere insert
    // here; one undo step for the run.
    let layouts = card(&c)?.layouts;
    let started = Instant::now();
    for k in ["p", "8", "e", "+", " "] {
        let r = key(&mut c, &mut now, k);
        ensure!(r.handled && r.redraw, "typing {k:?} not handled");
    }
    let typing_ms = started.elapsed().as_secs_f64() * 1e3 / 5.;
    let typed = format!("{}p8e+ {}", &original[..at], &original[at..]);
    ensure!(
        text_of(&c, 0)? == typed,
        "typing gave {:?}",
        text_of(&c, 0)?
    );
    ensure!(
        card(&c)?.undo_depth() == (1, 0),
        "typing made {:?} undo steps",
        card(&c)?.undo_depth()
    );
    ensure!(
        card(&c)?.layouts == layouts + 5,
        "typing laid out {} times for 5 characters",
        card(&c)?.layouts - layouts
    );
    ensure!(
        c.viewport().transform().scale == 1.,
        "typed + zoomed the chart"
    );
    chords_on_syllables(&c)?;
    // The chord over "sing" moved with its syllable.
    let sing = find(&c, 0, "sing")?;
    ensure!(
        card(&c)?.blocks[0]
            .doc
            .chords
            .iter()
            .any(|(o, _)| *o == sing),
        "the chord over \"sing\" did not move with it"
    );
    // Enter breaks the line; the caret starts the new line.
    let lines = para(&c, 0)?.lines.len();
    key(&mut c, &mut now, "Enter");
    let (_, k) = focus_caret(&c)?;
    let r = para(&c, 0)?.caret_rect(k).ok_or("rect")?;
    ensure!(
        text_of(&c, 0)?.contains('\n') && r.x == para(&c, 0)?.lines[r.line].left && r.line >= 1,
        "Enter did not start a new line (caret {k:?} at {r:?})"
    );
    let lines_after_enter = para(&c, 0)?.lines.len();
    ensure!(lines_after_enter > lines, "Enter did not add a line");
    // Backspace joins again; Delete removes the grapheme after the caret.
    key(&mut c, &mut now, "Backspace");
    ensure!(
        text_of(&c, 0)? == typed,
        "Backspace did not remove the break"
    );
    key(&mut c, &mut now, "Delete");
    let deleted = format!("{}p8e+ {}", &original[..at], &original[at + 1..]);
    ensure!(
        text_of(&c, 0)? == deleted,
        "Delete gave {:?}",
        text_of(&c, 0)?
    );
    // Undo walks back to the original; redo forwards again.
    let mut undos = 0;
    while card(&c)?.undo_depth().0 > 0 {
        let r = mkey(&mut c, &mut now, "z", CMD);
        ensure!(r.handled, "Cmd+Z not handled");
        undos += 1;
    }
    ensure!(
        text_of(&c, 0)? == original,
        "undo did not restore the original"
    );
    chords_on_syllables(&c)?;
    mkey(&mut c, &mut now, "z", CMD_SHIFT);
    ensure!(
        text_of(&c, 0)? == typed,
        "redo (Cmd+Shift+Z) gave {:?}",
        text_of(&c, 0)?
    );
    mkey(&mut c, &mut now, "y", CMD);
    let broken = format!("{}p8e+ \n{}", &original[..at], &original[at..]);
    ensure!(
        text_of(&c, 0)? == broken && card(&c)?.undo_depth() == (2, 2),
        "redo (Cmd+Y) gave {:?}",
        text_of(&c, 0)?
    );
    // Replacing a selection that holds a chord's syllable drops the chord.
    let sing = find(&c, 0, "sing")?;
    let n0 = card(&c)?.blocks[0].doc.chords.len();
    let a = caret_view(&c, 0, Caret::downstream(sing))?;
    let z = caret_view(&c, 0, Caret::downstream(sing + 4))?;
    mouse_drag(&mut c, &mut now, &[a, z], 4);
    key(&mut c, &mut now, "x");
    ensure!(
        card(&c)?.blocks[0].doc.chords.len() == n0 - 1 && text_of(&c, 0)?.contains("x it once"),
        "replacing \"sing\" kept its chord or lost the text"
    );
    mkey(&mut c, &mut now, "z", CMD);
    ensure!(
        card(&c)?.blocks[0].doc.chords.len() == n0,
        "undo did not bring the chord back"
    );
    // Refused edits leave the text alone and say why.
    let before = text_of(&c, 0)?.to_owned();
    key(&mut c, &mut now, "\u{2713}");
    ensure!(
        text_of(&c, 0)? == before
            && card(&c)?.notice == Some(crate::text::Notice::MissingGlyph('\u{2713}')),
        "a character with no bundled face was not refused visibly"
    );
    mkey(&mut c, &mut now, "a", CMD);
    key(&mut c, &mut now, "Backspace");
    ensure!(
        text_of(&c, 0)? == before && card(&c)?.notice == Some(crate::text::Notice::KeepOne),
        "emptying the block was not refused visibly"
    );
    // Escape leaves the text: keys are the chart's again.
    key(&mut c, &mut now, "Escape");
    ensure!(!c.text_focused(), "Escape kept the focus");
    key(&mut c, &mut now, "p");
    ensure!(
        text_of(&c, 0)? == before,
        "a key reached the unfocused text"
    );
    // Without a measure the text is selectable but read-only, visibly.
    let mut ro = FixtureChart::new(&ChartConfig::bundled(IPAD_PORTRAIT.1, 16.), fonts)
        .map_err(|e| e.to_string())?;
    let mut t = Duration::from_secs(1);
    dispatch(&mut ro, Event::Key("8"), t);
    settle(&mut ro, &mut t)?;
    place(&mut ro, &mut t, 0, Caret::downstream(at))?;
    key(&mut ro, &mut t, "p");
    ensure!(
        text_of(&ro, 0)? == original && card(&ro)?.notice == Some(crate::text::Notice::ReadOnly),
        "a read-only card changed or did not say so"
    );
    Ok(json!({
        "typed": "p8e+ ", "undo_steps": undos, "chords": chords0,
        "lines_before_enter": lines, "lines_after_enter": lines_after_enter,
        "typing_ms_per_char": typing_ms,
        "refused": ["missing glyph U+2713", "empty block", "read-only without a measure"],
    }))
}

/// No frames in the 2 s after interaction; the caret does not blink.
fn idle(fonts: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_text(fonts, 1.)?;
    let range = fixed_selection(&c)?;
    let a = caret_view(&c, 0, Caret::downstream(range.start))?;
    let z = caret_view(&c, 0, Caret::downstream(range.end))?;
    let mut requested = 0;
    let r = mouse_drag(&mut c, &mut now, &[a, z], 6);
    requested += u32::from(r.next_frame);
    for k in ["ArrowRight", "x", "Backspace"] {
        requested += u32::from(key(&mut c, &mut now, k).next_frame);
    }
    ensure!(requested == 0, "text input asked for {requested} frames");
    let end = now;
    while now < end + Duration::from_secs(2) {
        now += FRAME_DT;
        requested += u32::from(dispatch(&mut c, Event::Frame, now).next_frame);
    }
    ensure!(
        requested == 0 && !c.animating(),
        "{requested} frames requested while idle"
    );
    Ok(json!({ "frames_requested_idle_2s": 0 }))
}

/// Timings (informational): layout, hit, drag sample and render.
fn timings(fonts: &FontBook) -> Result<Value, String> {
    let (mut c, mut now) = at_text(fonts, 1.)?;
    let t = Instant::now();
    let reps = 20;
    for _ in 0..reps {
        chart(fonts)?;
    }
    let chart_ms = t.elapsed().as_secs_f64() * 1e3 / f64::from(reps);
    let p = para(&c, 0)?.clone();
    let carets = p.carets();
    let t = Instant::now();
    let mut n = 0;
    for _ in 0..50 {
        for k in &carets {
            if let Some(r) = p.caret_rect(*k) {
                std::hint::black_box(p.hit(Point(r.x, r.top + 1.)));
                n += 1;
            }
        }
    }
    let hit_us = t.elapsed().as_secs_f64() * 1e6 / f64::from(n);
    let range = fixed_selection(&c)?;
    let a = caret_view(&c, 0, Caret::downstream(range.start))?;
    let z = caret_view(&c, 0, Caret::downstream(range.end))?;
    let t = Instant::now();
    mouse_drag(&mut c, &mut now, &[a, z], 50);
    let drag_us = t.elapsed().as_secs_f64() * 1e6 / 52.;
    let t = Instant::now();
    let surface = card_surface(&c, fonts, 2.)?;
    let render_ms = t.elapsed().as_secs_f64() * 1e3;
    drop(surface);
    Ok(json!({
        "chart_with_text_ms": chart_ms, "hit_us": hit_us,
        "drag_sample_us": drag_us, "card_render_2x_ms": render_ms,
    }))
}

/// A capture state at `zoom` and `device` with the fixed selection (and
/// block 1's mixed selection when `rtl`).
fn capture_surface(
    fonts: &FontBook,
    zoom: f64,
    device: f64,
    rtl: bool,
) -> Result<RasterSurface, String> {
    let (mut c, mut now) = at_text(fonts, zoom)?;
    if rtl {
        let latin = find(&c, 1, LATIN_IN_RTL)?;
        let a = caret_view(&c, 1, Caret::downstream(latin + 4))?;
        let z = caret_view(&c, 1, Caret::downstream(latin + LATIN_IN_RTL.len() + 9))?;
        mouse_drag(&mut c, &mut now, &[a, z], 8);
    } else {
        let range = fixed_selection(&c)?;
        let a = caret_view(&c, 0, Caret::downstream(range.start))?;
        let z = caret_view(
            &c,
            0,
            para(&c, 0)?
                .caret(Caret::upstream(range.end))
                .ok_or("caret")?,
        )?;
        mouse_drag(&mut c, &mut now, &[a, z], 8);
    }
    card_surface(&c, fonts, device)
}

fn reference_surface(fonts: &FontBook) -> Result<RasterSurface, String> {
    capture_surface(fonts, 1., 1., false)
}

/// The reference capture as PNG (developer tool and CI comparison file).
pub fn text_png(fonts: &FontBook) -> Result<Vec<u8>, String> {
    reference_surface(fonts)?
        .encode_png()
        .ok_or_else(|| "PNG encoding failed".into())
}

/// The comparison captures as PNG (and the geometry as JSON bytes).
pub fn captures(fonts: &FontBook) -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    let png = |mut s: RasterSurface| {
        s.encode_png()
            .ok_or_else(|| "PNG encoding failed".to_string())
    };
    let geometry = serde_json::to_vec_pretty(&geometry(fonts)?).map_err(|e| e.to_string())?;
    Ok(vec![
        ("m8-text.png", png(reference_surface(fonts)?)?),
        (
            "m8-text-rtl.png",
            png(capture_surface(fonts, 1., 1., true)?)?,
        ),
        (
            "m8-text-2x.png",
            png(capture_surface(fonts, 1., 2., false)?)?,
        ),
        (
            "m8-text-161-125.png",
            png(capture_surface(fonts, 1.610_51, 1.25, false)?)?,
        ),
        ("m8-geometry.json", geometry),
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
    let n = f64::from(got.width * got.height);
    let mad = sum as f64 / (n * 4.);
    let share = n_strong as f64 / n;
    ensure!(
        mad <= mean && share <= strong_share,
        "the text card differs from the reference: mean {mad:.3}, {share:.4} of pixels by more than {strong}"
    );
    Ok(json!({
        "size": [got.width, got.height],
        "mean_abs_diff": mad,
        "strong_share": share,
        "max_diff": max,
    }))
}

/// What host smoke runs and browser tests press, in view units: a caret
/// inside block 0's second line (a click between two characters), and
/// carets inside block 1's first and third lines (a drag across the
/// wrapped right-to-left block).
pub struct Probes {
    pub click: (Caret, Point),
    pub drag_from: (Caret, Point),
    pub drag_to: (Caret, Point),
}

/// The caret after the second grapheme of `line` in block `b`, and where
/// it is seen.
fn inner_caret(c: &FixtureChart, b: usize, line: usize) -> Result<(Caret, Point), String> {
    let p = para(c, b)?;
    let g = p
        .graphemes
        .iter()
        .filter(|g| g.line == line)
        .nth(1)
        .ok_or_else(|| format!("block {b} line {line} has fewer than 2 graphemes"))?;
    let caret = p
        .caret(Caret::downstream(g.range.end))
        .ok_or_else(|| format!("block {b} has no caret at {}", g.range.end))?;
    Ok((caret, caret_view(c, b, caret)?))
}

pub fn probes(c: &FixtureChart) -> Result<Probes, String> {
    Ok(Probes {
        click: inner_caret(c, 0, 1)?,
        drag_from: inner_caret(c, 1, 0)?,
        drag_to: inner_caret(c, 1, 2)?,
    })
}

/// The text card's state for host tests: focus, caret, anchor, selection,
/// the blocks' text, layouts, undo depth, notice, the caret and selection
/// boxes on screen (view units) and the [probes].
pub fn summary(c: &FixtureChart) -> Value {
    let Some(card) = c.text() else {
        return json!({ "card": false });
    };
    let to_view = c.text_to_view();
    let view_rect = |r: Rect| {
        let a = to_view.apply(Point(r.0, r.1));
        let b = to_view.apply(Point(r.0 + r.2, r.1 + r.3));
        [a.0, a.1, b.0 - a.0, b.1 - a.1]
    };
    let caret = |k: Caret| json!([k.offset, format!("{:?}", k.affinity).to_lowercase()]);
    let probe = |(k, p): (Caret, Point)| json!({ "offset": k.offset, "at": [p.0, p.1] });
    let probes = probes(c).map(|p| {
        json!({
            "click": probe(p.click),
            "drag_from": probe(p.drag_from),
            "drag_to": probe(p.drag_to),
        })
    });
    let sel = card.selection();
    let (undo, redo) = card.undo_depth();
    json!({
        "card": true,
        "shown": c.text_shown(),
        "focused": c.text_focused(),
        "focus": card.focus,
        "caret": caret(card.caret),
        "anchor": caret(card.anchor),
        "selection": [sel.start, sel.end],
        "texts": card.blocks.iter().map(|b| b.doc.text.clone()).collect::<Vec<_>>(),
        "layouts": card.layouts,
        "undo": [undo, redo],
        "notice": card.notice.as_ref().map(|n| format!("{n:?}")),
        "caret_box": card.caret_box().map(view_rect),
        "selection_boxes": card.selection_boxes().into_iter().map(view_rect).collect::<Vec<_>>(),
        "probes": probes.unwrap_or_else(|e| json!({ "error": e })),
        "transform": [c.transform().offset.0, c.transform().offset.1, c.transform().scale],
        "animating": c.animating(),
    })
}

pub fn run(fonts: &FontBook) -> Result<Value, String> {
    let chords = chords_on_syllables(&chart(fonts)?)?;
    Ok(json!({
        "schema": 1,
        "layout": layout(fonts)?,
        "geometry": same_geometry(fonts)?,
        "chords_on_syllables": chords,
        "roundtrip": roundtrip(fonts)?,
        "affinity": affinity(fonts)?,
        "movement": movement(fonts)?,
        "selection": select(fonts)?,
        "graphemes": graphemes(fonts)?,
        "zoom": zoom(fonts)?,
        "editing": editing(fonts)?,
        "idle": idle(fonts)?,
        "timings": timings(fonts)?,
        "reference": reference(fonts)?,
        "pass": true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    #[test]
    fn m8_acceptance_passes() {
        let fonts = bundled::book().unwrap();
        let v = run(&fonts).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(v["pass"], true);
    }
}

#[cfg(test)]
mod host_sequence {
    //! The browser section's key and mouse sequence (web/parity/run.mjs,
    //! section 11) against the same chart, so its expectations hold here.
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    #[test]
    fn web_sequence_holds() {
        let fonts = bundled::book().unwrap();
        let (mut c, mut now) = at_text(&fonts, 1.).unwrap();
        let pr = probes(&c).unwrap();
        mouse_click(&mut c, &mut now, pr.click.1, Modifiers::default());
        settle(&mut c, &mut now).unwrap();
        let s = summary(&c);
        assert_eq!(s["caret"][0], pr.click.0.offset);
        for _ in 0..3 {
            key(&mut c, &mut now, "ArrowRight");
        }
        let s3 = summary(&c);
        assert_ne!(s3["caret"][0], s["caret"][0]);
        mkey(
            &mut c,
            &mut now,
            "ArrowDown",
            Modifiers {
                shift: true,
                ..Default::default()
            },
        );
        let s4 = summary(&c);
        assert!(s4["selection"][1].as_u64() > s4["selection"][0].as_u64());
        assert!(s4["selection_boxes"].as_array().unwrap().len() >= 2);
        key(&mut c, &mut now, "ArrowUp");
        key(&mut c, &mut now, "End");
        let s5 = summary(&c);
        assert_eq!(s5["caret"][1], "upstream", "{s5}");
        assert_eq!(s5["selection"][0], s5["selection"][1]);
        key(&mut c, &mut now, "Home");
        let s6 = summary(&c);
        assert_eq!(s6["caret"][1], "downstream", "{s6}");
        assert!(s6["caret"][0].as_u64() < s5["caret"][0].as_u64());
        mouse_drag(&mut c, &mut now, &[pr.drag_from.1, pr.drag_to.1], 10);
        settle(&mut c, &mut now).unwrap();
        let s7 = summary(&c);
        let (lo, hi) = (
            pr.drag_from.0.offset.min(pr.drag_to.0.offset),
            pr.drag_from.0.offset.max(pr.drag_to.0.offset),
        );
        assert_eq!(s7["focus"], 1);
        assert_eq!(s7["selection"], json!([lo, hi]), "{s7}");
        mouse_click(&mut c, &mut now, pr.click.1, Modifiers::default());
        let before = summary(&c)["texts"][0].as_str().unwrap().to_string();
        key(&mut c, &mut now, "p");
        let s8 = summary(&c);
        assert_eq!(s8["texts"][0].as_str().unwrap().len(), before.len() + 1);
        mkey(
            &mut c,
            &mut now,
            "z",
            Modifiers {
                command: true,
                ..Default::default()
            },
        );
        assert_eq!(summary(&c)["texts"][0].as_str().unwrap(), before);
        key(&mut c, &mut now, "Escape");
        assert_eq!(summary(&c)["focused"], false);
    }
}
