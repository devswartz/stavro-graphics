//! M0 parity checks from the roadmap: the page content the roadmap lists
//! (subtitle, styled paragraphs, line widths, transparency, clipping), the
//! logical layout across zoom and display density, the screen sample against
//! the PDF sample at the same scale, and two idle seconds without frames.
//! Public APIs only; no window or GPU. Poppler is needed for the PDF test
//! and a missing tool fails it.
#![forbid(unsafe_code)]

use stavro_application::{Event, View};
use stavro_graphics::recording::{top_level_blocks, Op, Surface};
use stavro_graphics::{FontId, Point, Rect};
use stavro_graphics_demo::chart::*;
use stavro_graphics_demo::export::{print_sheet, PRINT_WORD};
use stavro_graphics_demo::host::Session;
use stavro_graphics_skia::{fonts::bundled, FontBook, RasterSurface};
use std::process::Command;
use std::time::Duration;

const PAPER: [f64; 3] = [255., 253., 248.];
const PAPER_R: f64 = 255.;
const INK_R: f64 = 32.;

fn chart(book: &FontBook, width: f64) -> FixtureChart {
    FixtureChart::new(&ChartConfig::bundled(width, 16.), book).expect("fixture lays out")
}

/// The chart's own ops: its last top-level save/restore block (the M4
/// gallery card before it is checked by `paths_check`).
fn ops(v: &dyn View) -> Vec<Op> {
    let mut s = Surface::default();
    v.render(&mut s.painter());
    let chart = top_level_blocks(&s.ops).pop().unwrap_or(0..s.ops.len());
    s.ops[chart].to_vec()
}

fn raster(c: &FixtureChart, scale: f64, book: &FontBook) -> stavro_graphics_skia::Pixels {
    let (w, h) = c.page_size();
    let o = c.transform().offset;
    let mut r = RasterSurface::new(
        ((w + 2. * o.0) * scale).ceil() as u32,
        ((h + 2. * o.1) * scale).ceil() as u32,
        scale,
    )
    .expect("surface");
    r.clear([255, 255, 255, 255]);
    {
        let mut p = r.painter(book);
        c.render(&mut p);
    }
    assert!(r.take_errors().is_empty());
    r.pixels()
}

/// Device pixel of a page point at a device scale (the chart sits at its view offset).
fn dev(c: &FixtureChart, scale: f64, p: Point) -> (f64, f64) {
    let v = c.transform().to_view(p);
    (v.0 * scale, v.1 * scale)
}

/// Ink coverage 0..1 of one pixel from its red channel (ink is dark, paper light).
fn cover(px: &stavro_graphics_skia::Pixels, x: u32, y: u32) -> f64 {
    ((PAPER_R - f64::from(px.get(x, y)[0])) / (PAPER_R - INK_R)).clamp(0., 1.)
}

#[test]
fn subtitle_and_styled_paragraphs_use_their_own_faces() {
    let book = bundled::book().unwrap();
    let c = chart(&book, 440.);
    let roles: Vec<(TextRole, &str)> = c
        .text_elements()
        .iter()
        .map(|e| (e.role, e.text.as_str()))
        .collect();
    assert!(roles.contains(&(
        TextRole::Subtitle,
        "An original chart written for Stavro Graphics"
    )));
    let italic: Vec<_> = roles
        .iter()
        .filter(|(r, t)| *r == TextRole::Paragraph && t.contains("house were still asleep"))
        .collect();
    assert!(!italic.is_empty());
    let faces: std::collections::BTreeSet<u32> = ops(&c)
        .iter()
        .filter_map(|o| match o {
            Op::Text(f, ..) => Some(f.0),
            _ => None,
        })
        .collect();
    // Regular, Korean fallback, Bravura, Bold and Italic are all drawn.
    for id in [0, 1, 2, 3, 4] {
        assert!(faces.contains(&id), "face {id} unused: {faces:?}");
    }
    // A paragraph wraps at a narrow width and keeps its words together.
    let paragraph_lines = c
        .text_elements()
        .iter()
        .filter(|e| e.role == TextRole::Paragraph)
        .count();
    assert!(
        paragraph_lines >= 3,
        "paragraphs wrapped to {paragraph_lines} lines"
    );
}

#[test]
fn lines_of_different_widths_cover_their_width_at_every_density() {
    let book = bundled::book().unwrap();
    let c = chart(&book, 440.);
    for scale in [1., 1.5, 2.] {
        let px = raster(&c, scale, &book);
        for (a, b, w) in &c.swatches().lines {
            let (x, ym) = dev(&c, scale, Point((a.0 + b.0) / 2., a.1));
            let (_, y0) = dev(&c, scale, Point(0., a.1 - 3.));
            let (_, y1) = dev(&c, scale, Point(0., a.1 + 3.));
            let _ = ym;
            let sum: f64 = (y0 as u32..y1 as u32)
                .map(|y| cover(&px, x as u32, y))
                .sum();
            let want = w * scale;
            assert!(
                (sum - want).abs() <= 0.25 + 0.05 * want,
                "scale {scale}: width {w} covers {sum:.2} device px, expected {want:.2}"
            );
        }
    }
}

#[test]
fn overlapping_translucent_rectangles_blend_to_the_standard_formula() {
    let book = bundled::book().unwrap();
    let c = chart(&book, 440.);
    let s = c.swatches();
    let px = raster(&c, 1., &book);
    let paper = PAPER;
    let over = |dst: [f64; 3], (_, rgba): (Rect, [u8; 4])| {
        let a = f64::from(rgba[3]) / 255.;
        [0, 1, 2].map(|i| dst[i] * (1. - a) + f64::from(rgba[i]) * a)
    };
    let [(ra, ca), (rb, cb)] = s.rects;
    let only_a = over(paper, (ra, ca));
    let only_b = over(paper, (rb, cb));
    let both = over(over(paper, (ra, ca)), (rb, cb));
    let at = |x: f64, y: f64| {
        let (x, y) = dev(&c, 1., Point(x, y));
        let p = px.get(x as u32, y as u32);
        [0, 1, 2].map(|i| f64::from(p[i]))
    };
    // A point in the overlap, one in A only, one in B only.
    let ov = at(rb.0 + 4., rb.1 + 4.);
    let a_only = at(ra.0 + 4., ra.1 + 4.);
    let b_only = at(rb.0 + rb.2 - 4., rb.1 + rb.3 - 4.);
    for (got, want, name) in [
        (ov, both, "overlap"),
        (a_only, only_a, "A"),
        (b_only, only_b, "B"),
    ] {
        for i in 0..3 {
            assert!(
                (got[i] - want[i]).abs() <= 3.,
                "{name}[{i}]: {got:?} vs {want:?}"
            );
        }
    }
    assert!(
        ov[0] < a_only[0] && ov[0] < b_only[0],
        "the overlap is darker than either alone"
    );
}

#[test]
fn the_clip_boundary_is_exact_at_every_density() {
    let book = bundled::book().unwrap();
    let c = chart(&book, 440.);
    let s = c.swatches();
    let (clip, (la, lb, _)) = (s.clip, s.clipped_line);
    assert!(
        la.0 < clip.0 && lb.0 > clip.0 + clip.2,
        "the line must cross both edges"
    );
    for scale in [1., 1.5, 2.] {
        let px = raster(&c, scale, &book);
        let (l, y) = dev(&c, scale, Point(clip.0, la.1));
        let (r, _) = dev(&c, scale, Point(clip.0 + clip.2, la.1));
        let y = y as u32;
        // Ink inside, paper outside, one device pixel away from either edge
        // (the edge pixel itself may be partly covered at fractional scales).
        assert!(
            cover(&px, (l + 2.) as u32, y) > 0.95,
            "scale {scale}: inside left"
        );
        assert!(
            cover(&px, (r - 3.) as u32, y) > 0.95,
            "scale {scale}: inside right"
        );
        assert!(
            cover(&px, (l - 2.) as u32, y) < 0.05,
            "scale {scale}: outside left"
        );
        assert!(
            cover(&px, (r + 2.) as u32, y) < 0.05,
            "scale {scale}: outside right"
        );
        // Edge position: coverage sum along the row crosses the boundary
        // within half a device pixel.
        let first = (l.floor() as u32 - 3..l.ceil() as u32 + 3)
            .map(|x| cover(&px, x, y))
            .sum::<f64>();
        assert!(
            (first - (l.ceil() + 3. - l)).abs() < 0.6,
            "scale {scale}: left edge at {l} covers {first}"
        );
    }
}

/// The same page measured at several densities: positions in logical units
/// scale back to the 100% positions.
#[test]
fn display_density_preserves_the_logical_layout() {
    let book = bundled::book().unwrap();
    let c = chart(&book, 440.);
    // Layout is computed in logical units; density is only a device mapping.
    assert_eq!(ops(&c), ops(&chart(&book, 440.)));
    let st = c.staff();
    let mid = (st.left + st.right) / 2.;
    let centroid = |scale: f64, line: usize| {
        let px = raster(&c, scale, &book);
        let y_page = st.top + st.space * line as f64;
        let (x, y0) = dev(&c, scale, Point(mid, y_page - 2.));
        let (_, y1) = dev(&c, scale, Point(mid, y_page + 2.));
        let (x, y0, y1) = (x as u32, y0 as u32, y1 as u32);
        let (mut m, mut w) = (0., 0.);
        for y in y0..y1 {
            let v = cover(&px, x, y);
            m += v * (f64::from(y) + 0.5);
            w += v;
        }
        assert!(w > 0.3, "staff line {line} not found at scale {scale}");
        m / w / scale - c.transform().offset.1
    };
    for line in 0..5 {
        let base = centroid(1., line);
        for scale in [1.5, 2.] {
            let got = centroid(scale, line);
            assert!(
                (got - base).abs() < 0.3,
                "staff line {line}: {got:.3} at {scale}x vs {base:.3} at 1x"
            );
        }
    }
    // Notehead ink centroid, solid and hollow, scales back within a quarter unit.
    for note in [&st.quarter, &st.half] {
        let region = Rect(
            note.origin.0 - 2.,
            note.origin.1 - st.space,
            st.space * 1.8,
            st.space * 2.,
        );
        let measure = |scale: f64| {
            let px = raster(&c, scale, &book);
            let (mut mx, mut my, mut w) = (0., 0., 0.);
            let (rx0, ry0) = dev(&c, scale, Point(region.0, region.1));
            let (rx1, ry1) = dev(&c, scale, Point(region.0 + region.2, region.1 + region.3));
            for y in ry0 as u32..ry1 as u32 {
                for x in rx0 as u32..rx1 as u32 {
                    let v = cover(&px, x, y);
                    mx += v * (f64::from(x) + 0.5);
                    my += v * (f64::from(y) + 0.5);
                    w += v;
                }
            }
            (
                mx / w / scale - c.transform().offset.0,
                my / w / scale - c.transform().offset.1,
                w / (scale * scale),
            )
        };
        let base = measure(1.);
        for scale in [1.5, 2.] {
            let got = measure(scale);
            assert!(
                (got.0 - base.0).abs() < 0.25 && (got.1 - base.1).abs() < 0.25,
                "{got:?} vs {base:?}"
            );
            assert!(
                (got.2 - base.2).abs() / base.2 < 0.2,
                "ink area {got:?} vs {base:?}"
            );
        }
    }
    // The solid quarter note has more ink than the hollow half note.
    let px = raster(&c, 2., &book);
    let ink = |n: &Note| {
        let r = Rect(
            n.origin.0,
            n.origin.1 - st.space,
            st.space * 1.3,
            st.space * 2.,
        );
        let mut w = 0.;
        let (x0, y0) = dev(&c, 2., Point(r.0, r.1));
        let (x1, y1) = dev(&c, 2., Point(r.0 + r.2, r.1 + r.3));
        for y in y0 as u32..y1 as u32 {
            for x in x0 as u32..x1 as u32 {
                w += cover(&px, x, y);
            }
        }
        w
    };
    assert!(
        ink(&st.quarter) > 1.2 * ink(&st.half),
        "quarter {} half {}",
        ink(&st.quarter),
        ink(&st.half)
    );
}

/// 100% and 125% differ only by the page transform: every run is drawn at
/// the same logical position, so line breaks, baselines, chord anchors,
/// notehead positions, stem joins and clip rectangles match.
#[test]
fn layout_at_125_percent_matches_100_percent_apart_from_the_transform() {
    let book = bundled::book().unwrap();
    for width in [440., 768., 1000.] {
        let at100 = chart(&book, width);
        let mut zoomed = chart(&book, width);
        zoomed.on_key("Z", Duration::ZERO);
        assert_eq!(zoomed.transform().scale, 1.25);
        let strip = |v: &[Op]| -> Vec<Op> {
            v.iter()
                .filter(|o| !matches!(o, Op::Map(_)))
                .cloned()
                .collect()
        };
        assert_eq!(strip(&ops(&at100)), strip(&ops(&zoomed)), "width {width}");
        let maps: Vec<_> = ops(&zoomed)
            .into_iter()
            .filter_map(|o| match o {
                Op::Map(t) => Some(t.scale),
                _ => None,
            })
            .collect();
        assert_eq!(maps, [1.25]);
        // Hit testing agrees through the transform.
        let mut at100 = at100;
        let w = at100.words()[3].clone();
        let p = Point(w.rects[0].0 + 1., w.rects[0].1 + 1.);
        let t = Duration::from_secs(1);
        at100.on_click(at100.transform().to_view(p), t);
        zoomed.on_click(zoomed.transform().to_view(p), t);
        at100.on_frame(t + Duration::from_millis(250));
        zoomed.on_frame(t + Duration::from_millis(250));
        assert_eq!(at100.selected_word(), zoomed.selected_word());
        assert_eq!(at100.selected_word().map(|s| s.text.clone()), Some(w.text));
    }
}

fn pgm(bytes: &[u8]) -> (usize, usize, Vec<u8>) {
    // "P5\n<w> <h>\n255\n" then the samples.
    let mut i = 0;
    let mut tok = || {
        while bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let s = i;
        while !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        std::str::from_utf8(&bytes[s..i]).unwrap().to_owned()
    };
    assert_eq!(tok(), "P5");
    let (w, h): (usize, usize) = (tok().parse().unwrap(), tok().parse().unwrap());
    assert_eq!(tok(), "255");
    (w, h, bytes[i + 1..].to_vec())
}

/// Screen and PDF at the same scale: render the Letter sheet through the CPU
/// raster surface at 2x and through poppler from the PDF at 144 dpi, then
/// compare darkness on a 6-pixel grid. Antialiasing differs, geometry must not.
#[test]
fn the_screen_sample_matches_the_pdf_sample_at_the_same_scale() {
    let book = bundled::book().unwrap();
    let sheet = print_sheet(&book).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-output/parity");
    std::fs::create_dir_all(&dir).unwrap();
    let pdf = dir.join("sheet.pdf");
    std::fs::write(&pdf, &sheet.pdf).unwrap();
    let out = Command::new("pdftoppm")
        .args(["-r", "144", "-gray", "-singlefile"])
        .arg(&pdf)
        .arg(dir.join("pdf"))
        .output()
        .expect("poppler-utils (pdftoppm) is required");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (pw, ph, pdf_px) = pgm(&std::fs::read(dir.join("pdf.pgm")).unwrap());
    let scale = 2.;
    let c = FixtureChart::new(&ChartConfig::bundled(PRINT.1, PRINT_LYRIC_SIZE), &book).unwrap();
    let (w, h) = (pw as u32, ph as u32);
    assert_eq!((w, h), ((SHEET.0 * scale) as u32, (SHEET.1 * scale) as u32));
    let mut r = RasterSurface::new(w, h, scale).unwrap();
    r.clear([255, 255, 255, 255]);
    {
        let mut p = r.painter(&book);
        c.render_print_sheet(PRINT_WORD, &mut p).unwrap();
    }
    assert!(r.take_errors().is_empty());
    let screen = r.pixels();
    let lum = |x: usize, y: usize| {
        let p = screen.get(x as u32, y as u32);
        0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2])
    };
    let cell = 6;
    let (mut diffs, mut n) = (Vec::new(), 0);
    let (mut sum_abs, mut dark_cells) = (0., 0);
    for cy in 0..ph / cell {
        for cx in 0..pw / cell {
            let (mut a, mut b) = (0., 0.);
            for y in 0..cell {
                for x in 0..cell {
                    a += lum(cx * cell + x, cy * cell + y);
                    b += f64::from(pdf_px[(cy * cell + y) * pw + cx * cell + x]);
                }
            }
            let (a, b) = (a / (cell * cell) as f64, b / (cell * cell) as f64);
            n += 1;
            if a < 240. || b < 240. {
                dark_cells += 1;
                sum_abs += (a - b).abs();
            }
            diffs.push((a - b).abs());
        }
    }
    assert!(
        dark_cells > 500,
        "only {dark_cells} inked cells; the sheet looks empty"
    );
    let mean = sum_abs / f64::from(dark_cells);
    diffs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p99 = diffs[n * 99 / 100];
    println!("screen-vs-pdf: {dark_cells} inked cells, mean diff {mean:.2}, 99th percentile {p99:.2} (0..255)");
    assert!(mean < 16., "mean cell difference {mean:.2}");
    assert!(p99 < 45., "99th percentile cell difference {p99:.2}");
}

/// Two idle seconds after the final repaint: simulated 60 Hz ticks deliver
/// nothing because the view requests no frame, and the host only calls
/// `frame` while `wants_frame` holds.
#[test]
fn no_frames_are_requested_during_two_idle_seconds_after_the_final_repaint() {
    let book = bundled::book().unwrap();
    let mut s = Session::new(&ChartConfig::bundled(440., 16.), &book).unwrap();
    let w = s
        .chart()
        .words()
        .iter()
        .find(|w| w.text == PRINT_WORD)
        .unwrap()
        .clone();
    let at = s
        .chart()
        .transform()
        .to_view(Point(w.rects[0].0 + 1., w.rects[0].1 + 1.));
    let mut now = Duration::from_secs(1);
    assert!(s.input(Event::Click(at), now).next_frame);
    // Run the fade to its final repaint.
    let mut ticks = 0;
    while s.wants_frame() {
        now += Duration::from_millis(16);
        s.frame(now);
        ticks += 1;
        assert!(ticks < 40, "fade did not finish");
    }
    assert!(s.take_redraw());
    let before = s.stats.frames_requested;
    assert!(before >= 10, "the fade took only {before} frames");
    let idle_end = now + Duration::from_secs(2);
    while now < idle_end {
        now += Duration::from_millis(16);
        // A well-behaved host does not call frame() without a request; a
        // stray call must also be harmless and uncounted.
        if s.wants_frame() {
            s.frame(now);
        } else {
            s.frame(now);
            assert!(!s.take_redraw());
        }
    }
    assert_eq!(
        s.stats.frames_requested, before,
        "frames were requested while idle"
    );
}

#[test]
fn font_ids_are_stable() {
    assert_eq!(bundled::BOLD, FontId(3));
    assert_eq!(bundled::ITALIC, FontId(4));
}
