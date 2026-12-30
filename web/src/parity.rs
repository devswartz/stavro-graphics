//! The layout dump the web parity test compares. The desktop build of this
//! crate and its wasm build run this same function; `web/parity/diff.mjs`
//! compares the two JSON documents with the tolerances in docs/WEB.md.
//!
//! Each case lays the fixture out at a page width, optionally zooms to 125%
//! through the view's own shortcut, selects a word with a real click and
//! lets the fade finish, then records one render pass with the recorder
//! Surface. The dump holds the chart's geometry (line breaks, baselines,
//! chord anchors, word boxes, staff, noteheads and stems) and every painter
//! call (glyph IDs and baseline positions, fills, lines, clips, transforms).
//! The M6 desk case records the nested views after child input; the M7
//! book case records the page curl mid-turn (front, then back showing),
//! with the recorded page pictures its meshes sample. The M8 paragraph
//! case holds the full text geometry (line breaks, glyphs, grapheme boxes,
//! every caret rectangle, chords) and the text card's draw ops with a
//! caret and with a selection across the wrapped right-to-left block.

use crate::host::{config, Host, LYRIC_SIZE};
use serde_json::{json, Value};
use stavro_application::{dispatch, Event, View};
use stavro_application::{PointerId, PointerKind, PointerPhase, PointerSample};
use stavro_graphics::recording::{Op, Surface};
use stavro_graphics::{GradientStop, Layer, Mask, Paint, Path, Point, Rect, Stroke, Verb};
use stavro_graphics_chart::chart::{
    FixtureChart, IPAD_PORTRAIT, MAC_WINDOW, PRINT, PRINT_LYRIC_SIZE,
};
use stavro_graphics_chart::desk::Kid;
use stavro_graphics_chart::replay;
use stavro_graphics_skia::FontBook;
use std::time::Duration;

/// The word clicked in every case.
pub const WORD: &str = "lamp";
/// Page widths and lyric sizes compared.
pub const WIDTHS: [(&str, f64, f64); 3] = [
    (PRINT.0, PRINT.1, PRINT_LYRIC_SIZE),
    (IPAD_PORTRAIT.0, IPAD_PORTRAIT.1, LYRIC_SIZE),
    (MAC_WINDOW.0, MAC_WINDOW.1, LYRIC_SIZE),
];
/// Zoom levels, reached with the view's `z` shortcut.
pub const ZOOMS: [f64; 2] = [1., 1.25];
/// Device pixel ratios fed to the host for the density cases.
pub const DPRS: [f64; 3] = [1., 1.25, 2.];

fn rect(r: Rect) -> Value {
    json!([r.0, r.1, r.2, r.3])
}
fn point(p: Point) -> Value {
    json!([p.0, p.1])
}

fn op(o: &Op) -> Value {
    match o {
        Op::Save => json!(["save"]),
        Op::Restore => json!(["restore"]),
        Op::Map(t) => json!(["map", t.offset.0, t.offset.1, t.scale]),
        Op::Clip(r) => json!(["clip", r.0, r.1, r.2, r.3]),
        Op::Fill(r, c) => json!(["fill", r.0, r.1, r.2, r.3, c]),
        Op::Line(a, b, w, c) => json!(["line", a.0, a.1, b.0, b.1, w, c]),
        Op::Polyline(pts, w, c) => json!([
            "polyline",
            pts.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>(),
            w,
            c
        ]),
        Op::Concat(m) => json!(["concat", m.a, m.b, m.c, m.d, m.e, m.f]),
        Op::ClipPath(path) => json!(["clip_path", {"path": path_json(path)}]),
        Op::FillPath(path, paint) => {
            json!(["fill_path", {"path": path_json(path), "paint": paint_json(paint)}])
        }
        Op::StrokePath(path, stroke, paint) => json!([
            "stroke_path",
            {"path": path_json(path), "stroke": stroke_json(stroke), "paint": paint_json(paint)}
        ]),
        // Image ids differ between processes: compare size and placement.
        Op::Image(image, src, dst, opacity) => {
            let (w, h) = image.pixel_size();
            json!([
                "image",
                w,
                h,
                image.scale(),
                rect(*src),
                rect(*dst),
                opacity
            ])
        }
        // Mesh positions come from trigonometry, whose last bits differ
        // between maths libraries; the demo snaps them to 1/1024 unit, so
        // diff.mjs compares every number of a mesh exactly.
        Op::Mesh(image, mesh, opacity) => {
            let (w, h) = image.pixel_size();
            json!([
                "mesh",
                w,
                h,
                image.scale(),
                {
                    "positions": mesh.positions.iter().map(|p| point(*p)).collect::<Vec<_>>(),
                    "texcoords": mesh.texcoords.iter().map(|p| point(*p)).collect::<Vec<_>>(),
                    "colors": mesh.colors,
                    "indices": mesh.indices,
                },
                opacity
            ])
        }
        Op::SaveLayer(l) => json!(["save_layer", layer_json(l)]),
        Op::Text(f, size, glyphs, c) => json!([
            "text",
            f.0,
            size,
            glyphs
                .iter()
                .map(|g| json!([g.id, g.baseline.0, g.baseline.1]))
                .collect::<Vec<_>>(),
            c
        ]),
    }
}

fn layer_json(l: &Layer) -> Value {
    let mask = l.mask.as_ref().map(|m| match m {
        Mask::Paint(p) => json!({"paint": paint_json(p)}),
        Mask::Image { image, src, dst } => {
            let (w, h) = image.pixel_size();
            json!({"image": [w, h, image.scale()], "src": rect(*src), "dst": rect(*dst)})
        }
    });
    let shadow = l
        .shadow
        .map(|s| json!([s.offset.0, s.offset.1, s.blur, s.color]));
    json!({
        "opacity": l.opacity,
        "blend": format!("{:?}", l.blend),
        "mask": mask,
        "shadow": shadow,
        "bounds": l.bounds.map(rect),
    })
}

/// A path as its fill rule and verbs (`M`, `L`, `Q`, `C`, `Z` with points).
fn path_json(path: &Path) -> Value {
    let verbs: Vec<Value> = path
        .verbs
        .iter()
        .map(|v| match v {
            Verb::Move(p) => json!(["M", point(*p)]),
            Verb::Line(p) => json!(["L", point(*p)]),
            Verb::Quad(c, p) => json!(["Q", point(*c), point(*p)]),
            Verb::Cubic(a, b, p) => json!(["C", point(*a), point(*b), point(*p)]),
            Verb::Close => json!(["Z"]),
        })
        .collect();
    json!({"rule": format!("{:?}", path.fill_rule), "verbs": verbs})
}

fn paint_json(paint: &Paint) -> Value {
    let stops = |s: &[GradientStop]| {
        s.iter()
            .map(|g| json!({"offset": g.offset, "color": g.color}))
            .collect::<Vec<_>>()
    };
    match paint {
        Paint::Solid(c) => json!({"solid": c}),
        Paint::Linear {
            start,
            end,
            stops: s,
        } => {
            json!({"linear": [point(*start), point(*end)], "stops": stops(s)})
        }
        Paint::Radial {
            center,
            radius,
            stops: s,
        } => {
            json!({"radial": [point(*center), radius], "stops": stops(s)})
        }
    }
}

fn stroke_json(s: &Stroke) -> Value {
    json!({
        "width": s.width,
        "join": format!("{:?}", s.join),
        "miter_limit": s.miter_limit,
        "cap": format!("{:?}", s.cap),
        "dash": s.dash.as_ref().map(|d| json!({"intervals": d.intervals, "offset": d.offset})),
    })
}

/// Geometry and one recorded render pass of `chart`.
pub fn snapshot(chart: &FixtureChart) -> Value {
    let staff = chart.staff();
    let note = |n: &stavro_graphics_chart::chart::Note| json!({"codepoint": n.codepoint as u32, "origin": point(n.origin), "stem": rect(n.stem)});
    let mut surface = Surface::default();
    chart.render(&mut surface.painter());
    let t = chart.transform();
    json!({
        "page": [chart.page_size().0, chart.page_size().1],
        "transform": [t.offset.0, t.offset.1, t.scale],
        "lines": chart.lyric_lines().iter().map(|l| json!({"text": l.text, "baselines": l.baselines})).collect::<Vec<_>>(),
        "chords": chart.chords().iter().map(|c| json!({"name": c.name, "line": c.line, "byte": c.byte, "at": point(c.at)})).collect::<Vec<_>>(),
        "words": chart.words().iter().map(|w| json!({"text": w.text, "rects": w.rects.iter().map(|r| rect(*r)).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "text": chart.text_elements().iter().map(|e| json!({"role": format!("{:?}", e.role), "text": e.text, "bounds": rect(e.bounds)})).collect::<Vec<_>>(),
        "staff": {
            "left": staff.left, "right": staff.right, "top": staff.top,
            "space": staff.space, "line_thickness": staff.line_thickness,
            "quarter": note(&staff.quarter), "half": note(&staff.half),
        },
        "selected": chart.selected_word().map(|w| w.text.clone()),
        "ops": surface.ops.iter().map(op).collect::<Vec<_>>(),
    })
}

/// Zoom with the shortcut, click [WORD], and finish the fade.
fn interact(chart: &mut FixtureChart, zoom: f64) -> Result<(), String> {
    let t0 = Duration::from_secs(1);
    if zoom != 1. {
        dispatch(chart, Event::Key("z"), t0);
        if chart.transform().scale != zoom {
            return Err(format!("zoom shortcut gave {}", chart.transform().scale));
        }
    }
    let r = chart
        .words()
        .iter()
        .find(|w| w.text == WORD)
        .and_then(|w| w.rects.first().copied())
        .ok_or_else(|| format!("{WORD:?} is not in the chart"))?;
    let at = chart
        .transform()
        .to_view(Point(r.0 + r.2 / 2., r.1 + r.3 / 2.));
    if !dispatch(chart, Event::Click(at), t0).handled {
        return Err("the click on the word was not handled".into());
    }
    dispatch(chart, Event::Frame, t0 + Duration::from_millis(200));
    if chart.animating() {
        return Err("the fade did not finish".into());
    }
    Ok(())
}

/// M6: the desk of nested views after a stroke on the drawing, a zoom of
/// the chart pane, a note move and the page slide, drawn directly (no
/// caches), with the children's placements on the card.
fn desk_case(book: &FontBook) -> Result<Value, String> {
    let (_, width, lyric) = WIDTHS[1];
    let mut chart = FixtureChart::new(&config(width, lyric), book).map_err(|e| e.to_string())?;
    let desk = chart.desk_mut().ok_or("no desk")?;
    let mut now = Duration::from_secs(1);
    let step = Duration::from_millis(16);
    let drag = |desk: &mut stavro_graphics_chart::desk::Desk,
                k: Kid,
                from: Point,
                by: Point,
                now: &mut Duration| {
        let at = |p: Point| desk.placement_in_card(k).to_parent.apply(p);
        let (a, b) = (at(from), at(Point(from.0 + by.0, from.1 + by.1)));
        for (i, phase) in [
            PointerPhase::Down,
            PointerPhase::Move,
            PointerPhase::Move,
            PointerPhase::Up,
        ]
        .into_iter()
        .enumerate()
        {
            let t = (i.min(2)) as f64 / 2.;
            let p = Point(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            desk.input(
                Event::Pointer(PointerSample::new(PointerId(5), PointerKind::Pen, phase, p)),
                *now,
            );
            *now += step;
        }
    };
    drag(desk, Kid::Pad, Point(30., 40.), Point(120., 90.), &mut now);
    drag(desk, Kid::Note, Point(40., 30.), Point(-60., 24.), &mut now);
    desk.set_focus(Some(Kid::Chart));
    desk.input(Event::Key("+"), now);
    desk.toggle_slide(now);
    now += Duration::from_secs(1);
    desk.frame(now);
    if desk.animating() {
        return Err("the desk did not settle".into());
    }
    desk.set_caching(false);
    let mut surface = Surface::default();
    desk.render(&mut surface.painter());
    let placements = Kid::ALL
        .iter()
        .map(|&k| {
            let p = desk.placement_in_card(k);
            let m = p.to_parent;
            json!({"kid": k.name(), "matrix": [m.a, m.b, m.c, m.d, m.e, m.f], "clip": rect(p.clip)})
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "case": "m6-desk",
        "placements": placements,
        "ops": surface.ops.iter().map(op).collect::<Vec<_>>(),
    }))
}

/// M7: the book card with the right page grabbed at its edge and held
/// at two pointer positions (the front curling; past the spine, the back
/// showing), its pages cached by the recording offscreen at 2 pixels per
/// unit. Records each pass and the ops of every page picture a mesh
/// samples, in first-use order.
fn book_case(book: &FontBook) -> Result<Value, String> {
    use stavro_graphics::recording::{picture, Offscreen};
    use stavro_graphics_chart::board::PAGE;
    let (_, width, lyric) = WIDTHS[1];
    let mut chart = FixtureChart::new(&config(width, lyric), book).map_err(|e| e.to_string())?;
    let card = chart.book_mut().ok_or("no book")?;
    let to_card = card.placement().to_parent;
    let mut now = Duration::from_secs(1);
    let mut offscreen = Offscreen::default();
    let ptr = |phase, p: Point| {
        Event::Pointer(PointerSample::new(
            PointerId(9),
            PointerKind::Mouse,
            phase,
            to_card.apply(p),
        ))
    };
    let grab = Point(PAGE.0 - 6., PAGE.1 * 0.72);
    if !card.input(ptr(PointerPhase::Down, grab), now).capture {
        return Err("the page edge did not grab".into());
    }
    let mut passes = Vec::new();
    let mut pictures: Vec<(stavro_graphics::ImageId, Value)> = Vec::new();
    for at in [
        Point(PAGE.0 * 0.35, PAGE.1 * 0.6),
        Point(-PAGE.0 * 0.4, PAGE.1 * 0.5),
    ] {
        for i in 1..=4 {
            now += Duration::from_millis(16);
            let t = i as f64 / 4.;
            let last = card.book.turn().ok_or("no turn")?.pointer.value();
            let p = Point(last.0 + (at.0 - last.0) * t, last.1 + (at.1 - last.1) * t);
            card.input(ptr(PointerPhase::Move, p), now);
        }
        card.refresh(&mut offscreen, 2., true)
            .map_err(|e| e.to_string())?;
        let mut surface = Surface::default();
        card.render(&mut surface.painter());
        for o in &surface.ops {
            if let Op::Mesh(image, ..) | Op::Image(image, ..) = o {
                if !pictures.iter().any(|(id, _)| *id == image.id()) {
                    let pic = picture(image).ok_or("the book drew a non-recorded image")?;
                    pictures.push((
                        image.id(),
                        json!(pic.ops.iter().map(op).collect::<Vec<_>>()),
                    ));
                }
            }
        }
        passes.push(json!({
            "pointer": point(at),
            "ops": surface.ops.iter().map(op).collect::<Vec<_>>(),
        }));
    }
    card.input(ptr(PointerPhase::Cancel, grab), now);
    Ok(json!({
        "case": "m7-book",
        "passes": passes,
        "pictures": pictures.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
        "offscreen": [offscreen.renders, offscreen.surfaces_created],
    }))
}

/// M8: the shared paragraph geometry and the text card's recorded passes:
/// at rest, with a caret inside the ligature, and with a selection over
/// the right-to-left block's wrapped lines.
fn paragraph_case(book: &FontBook) -> Result<Value, String> {
    use stavro_graphics::Caret;
    let (_, width, lyric) = WIDTHS[1];
    let mut chart = FixtureChart::new(&config(width, lyric), book).map_err(|e| e.to_string())?;
    chart.set_text_measure(std::rc::Rc::new(book.clone()));
    let probes = stavro_graphics_chart::text_check::probes(&chart)?;
    let card = chart.text_mut().ok_or("no text card")?;
    let mut passes = Vec::new();
    let mut record = |card: &stavro_graphics_chart::text::TextCard, what: &str| {
        let mut surface = Surface::default();
        card.render(&mut surface.painter());
        passes.push(json!({
            "state": what,
            "ops": surface.ops.iter().map(op).collect::<Vec<_>>(),
        }));
    };
    record(card, "rest");
    let ffi = card.blocks[0].doc.text.find("ffi").ok_or("no ffi")?;
    card.place(0, Caret::downstream(ffi + 1));
    record(card, "caret in ffi");
    let (a, b) = (probes.drag_from.0.offset, probes.drag_to.0.offset);
    card.select(1, a.min(b)..a.max(b));
    record(card, "rtl selection");
    Ok(json!({
        "case": "m8-paragraph",
        "geometry": stavro_graphics_chart::text_check::geometry(book)?,
        "passes": passes,
    }))
}

/// The whole dump: `target` names the build ("desktop" or "web").
pub fn dump(book: &FontBook, target: &str) -> Result<Value, String> {
    let mut cases = Vec::new();
    for (name, width, lyric) in WIDTHS {
        for zoom in ZOOMS {
            let mut chart =
                FixtureChart::new(&config(width, lyric), book).map_err(|e| e.to_string())?;
            interact(&mut chart, zoom)?;
            cases.push(json!({
                "case": format!("{name}@{}%", zoom * 100.),
                "width": width, "zoom": zoom,
                "chart": snapshot(&chart),
            }));
        }
    }
    // Display density: the web host at one CSS width and several pixel
    // ratios. The logical layout must not move.
    let mut density = Vec::new();
    for dpr in DPRS {
        let host = Host::new(816., 640., dpr)?;
        density.push(json!({
            "case": format!("host-816css@dpr{dpr}"),
            "dpr": dpr,
            "pixels": [host.pixel_size().0, host.pixel_size().1],
            "chart": snapshot(host.chart()),
        }));
    }
    // Ink: every bundled replay fixture through the web host's own input
    // path, checked against its expected file here and compared with the
    // desktop dump by diff.mjs.
    let mut ink = Vec::new();
    for (name, script, expected) in replay::FIXTURES {
        let mut host = Host::new(replay::VIEW.0, replay::VIEW.1, 1.)?;
        for line in replay::parse_script(script)? {
            host.input(&line.to_string())?;
        }
        let got = replay::ink_summary(host.chart());
        let want: Value =
            serde_json::from_str(expected).map_err(|e| format!("{name}.ink.json: {e}"))?;
        replay::compare(&want, &got, 1e-3).map_err(|e| format!("replay {name}: {e}"))?;
        ink.push(json!({ "case": name, "ink": got }));
    }
    Ok(json!({
        "schema": 1,
        "target": target,
        "word": WORD,
        "cases": cases,
        "density": density,
        "ink": ink,
        "desk": desk_case(book)?,
        "book": book_case(book)?,
        "paragraph": paragraph_case(book)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    #[test]
    fn dump_covers_every_case_and_density_keeps_layout() {
        let book = bundled::book().unwrap();
        let d = dump(&book, "desktop").unwrap();
        assert_eq!(d["cases"].as_array().unwrap().len(), 6);
        let density = d["density"].as_array().unwrap();
        for case in density {
            assert_eq!(case["chart"], density[0]["chart"], "{}", case["case"]);
            assert_eq!(case["chart"]["selected"], Value::Null);
        }
        for case in d["cases"].as_array().unwrap() {
            assert_eq!(case["chart"]["selected"], json!(WORD));
            assert!(case["chart"]["ops"].as_array().unwrap().len() > 20);
        }
    }
}
