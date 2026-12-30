//! Fixture chart: the fixture chart under real shaping (SkParagraph through the
//! portable `TextMeasure`), with the recorder and the real raster renderer.
//! Public APIs only; no window or GPU.
#![forbid(unsafe_code)]

use stavro_application::{dispatch, Event, View};
use stavro_graphics::recording::{top_level_blocks, Op, Surface};
use stavro_graphics::{FontId, Point, Rect, TextError, TextLayout, TextMeasure, TextStyle};
use stavro_graphics_demo::chart::*;
use stavro_graphics_skia::{fonts::bundled, FontBook, RasterSurface};
use std::time::Duration;

const REFERENCE: f64 = 16.;

fn config(width: f64, lyric_size: f64) -> ChartConfig<'static> {
    ChartConfig::bundled(width, lyric_size)
}

fn chart(book: &FontBook, width: f64) -> FixtureChart {
    FixtureChart::new(&config(width, REFERENCE), book).expect("fixture lays out")
}

/// The chart's own ops: its last top-level save/restore block. The M4
/// gallery card drawn before it has its own checks (`paths_check`).
fn ops(v: &dyn View) -> Vec<Op> {
    let mut s = Surface::default();
    v.render(&mut s.painter());
    let chart = top_level_blocks(&s.ops).pop().unwrap_or(0..s.ops.len());
    s.ops[chart].to_vec()
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn style(size: f64) -> TextStyle<'static> {
    TextStyle {
        fonts: &bundled::TEXT_FALLBACK,
        size,
    }
}

fn centre(r: Rect) -> Point {
    Point(r.0 + r.2 / 2., r.1 + r.3 / 2.)
}

/// The glyph x of the cluster starting exactly at `byte`, found by scanning
/// the shaped glyphs rather than through `x_at`.
fn glyph_x(layout: &TextLayout, byte: usize) -> Option<(usize, f64)> {
    layout.lines.iter().enumerate().find_map(|(j, l)| {
        l.runs
            .iter()
            .flat_map(|r| &r.glyphs)
            .find(|g| g.cluster == byte)
            .map(|g| (j, g.x))
    })
}

#[test]
fn the_bundled_fixture_parses_into_the_expected_chart() {
    let book = bundled::book().unwrap();
    let c = chart(&book, IPAD_PORTRAIT.1);
    let lines: Vec<&str> = c.lyric_lines().iter().map(|l| l.text.as_str()).collect();
    assert_eq!(
        lines,
        [
            "Morning light on the kitchen floor,",
            "Coffee warm by the open door,",
            "Cantaré con júbilo, ¡qué alegría, Señor!",
            "Sing it out, sing it loud and long,",
            "주님의 사랑 노래해",
            "Every road we walk comes back to the table, where the lamp is lit for all",
        ]
    );
    assert_eq!(c.page_size().0, 768.);
    assert!(c.words().iter().any(|w| w.text == "Señor"));
    assert!(c.words().iter().any(|w| w.text == "사랑"));
}

#[test]
fn chords_sit_over_the_exact_syllable_under_real_shaping() {
    let book = bundled::book().unwrap();
    for (name, w) in [IPAD_PORTRAIT, MAC_WINDOW] {
        let c = chart(&book, w);
        assert_eq!(c.chords().len(), 19, "{name}: chord count");
        for chord in c.chords() {
            let line = &c.lyric_lines()[chord.line];
            let next = line.text[chord.byte..].chars().next().unwrap();
            // Independent of x_at: shape the whole lyric and take the glyph
            // that starts at this byte.
            let layout = book
                .layout(&line.text, style(REFERENCE), w - 2. * c.margin())
                .unwrap();
            let (_, gx) = glyph_x(&layout, chord.byte)
                .unwrap_or_else(|| panic!("{name}: no glyph starts at byte {}", chord.byte));
            assert!(
                (chord.at.0 - (c.margin() + gx)).abs() < 1e-6,
                "{name}: chord {} over {next:?}: x {} vs glyph {}",
                chord.name,
                chord.at.0,
                c.margin() + gx
            );
        }
    }
}

#[test]
fn chord_names_and_target_characters_match_the_source() {
    let book = bundled::book().unwrap();
    let c = chart(&book, MAC_WINDOW.1);
    let got: Vec<(String, char)> = c
        .chords()
        .iter()
        .map(|p| {
            (
                p.name.clone(),
                c.lyric_lines()[p.line].text[p.byte..]
                    .chars()
                    .next()
                    .unwrap(),
            )
        })
        .collect();
    let want: Vec<(String, char)> = [
        ("G", 'M'),
        ("C", 'k'),
        ("Em", 'C'),
        ("D", 'o'),
        ("G", 'C'),
        ("C", 'j'),
        ("D", 'g'),
        ("G", 'ñ'),
        ("C", 'S'),
        ("G", 'o'),
        ("Am", 'l'),
        ("F", 'l'),
        ("G", '주'),
        ("C", '사'),
        ("D", '래'),
        ("C", 'E'),
        ("G", 'b'),
        ("Am", 'l'),
        ("F", 'a'),
    ]
    .iter()
    .map(|(n, ch)| (n.to_string(), *ch))
    .collect();
    assert_eq!(got.len(), want.len());
    // The Spanish line's last syllable and the Korean syllables are anchored
    // to the cluster they precede, not to a column.
    assert!(got.contains(&("G".into(), 'ñ')));
    assert!(got.contains(&("C".into(), '사')));
    assert_eq!(got, want);
}

const LONG: &str = "[C]Every road we walk comes [G]back to the table where the lamp is lit \
and the [Am]bread is shared with all who [F]come in from the cold and the rain and the long \
dark [C]night until the [G]morning breaks over the hills and the [Am]whole house is singing \
together in the [F]kitchen by the open door while the neighbours knock and the whole street comes in to sing";

fn long_source() -> String {
    format!("{{title: Wrap}}\n{{start_of_verse: Verse}}\n{LONG}\n{{end_of_verse}}\n")
}

fn visual_lines(c: &FixtureChart) -> usize {
    c.lyric_lines()[0].baselines.len()
}

#[test]
fn lines_wrap_to_the_available_width_and_chords_stay_attached() {
    let book = bundled::book().unwrap();
    let mut counts = Vec::new();
    for (name, w) in [IPAD_PORTRAIT, MAC_WINDOW] {
        let c = FixtureChart::from_source(&long_source(), &config(w, REFERENCE), &book).unwrap();
        let n = visual_lines(&c);
        assert!(n >= 2, "{name}: the long line should wrap, got {n} line(s)");
        counts.push(n);
        let line = &c.lyric_lines()[0];
        let layout = book
            .layout(&line.text, style(REFERENCE), w - 2. * c.margin())
            .unwrap();
        for l in &layout.lines {
            assert!(
                l.width <= w - 2. * c.margin() + 1e-6,
                "{name}: line wider than content"
            );
        }
        assert_eq!(layout.lines.len(), n);
        for chord in c.chords() {
            let (j, _) = glyph_x(&layout, chord.byte).unwrap();
            // The chord baseline lies between the previous lyric line's
            // baseline and its own line's baseline: it is in its own row.
            let own = line.baselines[j];
            assert!(
                chord.at.1 < own,
                "{name}: chord {} above its line",
                chord.name
            );
            if j > 0 {
                assert!(
                    chord.at.1 > line.baselines[j - 1],
                    "{name}: chord {} drifted into the previous line",
                    chord.name
                );
            }
        }
        // Chords that share a visual line never overlap.
        let mut by_row: Vec<Vec<&PlacedChord>> = vec![Vec::new(); n];
        for chord in c.chords() {
            let (j, _) = glyph_x(&layout, chord.byte).unwrap();
            by_row[j].push(chord);
        }
        for row in by_row {
            for pair in row.windows(2) {
                let w0 = book
                    .layout(&pair[0].name, style(12.), f64::INFINITY)
                    .unwrap()
                    .width;
                assert!(pair[1].at.0 >= pair[0].at.0 + w0, "{name}: chords overlap");
            }
        }
    }
    assert!(
        counts[0] > counts[1],
        "the narrower page wraps into more lines: {counts:?}"
    );
}

#[test]
fn the_fixture_itself_wraps_on_a_narrow_page_without_detaching_chords() {
    let book = bundled::book().unwrap();
    let c = FixtureChart::new(&config(300., REFERENCE), &book).unwrap();
    let last = c.lyric_lines().last().unwrap();
    assert!(last.baselines.len() >= 2, "{:?}", last.baselines);
    let layout = book
        .layout(&last.text, style(REFERENCE), 300. - 2. * c.margin())
        .unwrap();
    for chord in c
        .chords()
        .iter()
        .filter(|p| p.line == c.lyric_lines().len() - 1)
    {
        let (j, gx) = glyph_x(&layout, chord.byte).unwrap();
        assert!((chord.at.0 - (c.margin() + gx)).abs() < 1e-6);
        assert!(chord.at.1 < last.baselines[j]);
        if j > 0 {
            assert!(chord.at.1 > last.baselines[j - 1]);
        }
    }
}

#[test]
fn clicking_a_real_word_selects_it_with_a_200_ms_fade() {
    let book = bundled::book().unwrap();
    let mut c = chart(&book, IPAD_PORTRAIT.1);
    let word = c.words().iter().find(|w| w.text == "lamp").unwrap().clone();
    let rect = word.rects[0];
    let view_at = |c: &FixtureChart, p: Point| c.transform().to_view(p);

    // Outside any word: unhandled, nothing selected.
    let blank = view_at(&c, Point(5., 5.));
    assert!(!dispatch(&mut c, Event::Click(blank), ms(0)).handled);
    assert!(c.selected_word().is_none());

    // The word's right and bottom edges are excluded; its left/top are in.
    let just_out = view_at(&c, Point(rect.0 + rect.2, rect.1 + rect.3 / 2.));
    assert!(!dispatch(&mut c, Event::Click(just_out), ms(0)).handled);

    let hit = view_at(&c, centre(rect));
    let r = dispatch(&mut c, Event::Click(hit), ms(1000));
    assert_eq!(
        (r.handled, r.redraw, r.next_frame),
        (true, true, true),
        "{r:?}"
    );
    assert_eq!(c.selected_word().map(|w| w.text.as_str()), Some("lamp"));

    let alpha = |c: &FixtureChart| {
        ops(c).iter().find_map(|op| match op {
            Op::Fill(r, rgba) if *r == rect => Some(rgba[3]),
            _ => None,
        })
    };
    assert_eq!(alpha(&c), None, "no highlight at 0%");
    for (t, want) in [(100, 48), (200, 96)] {
        dispatch(&mut c, Event::Frame, ms(1000 + t));
        assert_eq!(alpha(&c), Some(want), "at {t} ms");
    }
    // Settled: further frames request nothing.
    let idle = dispatch(&mut c, Event::Frame, ms(1300));
    assert_eq!((idle.redraw, idle.next_frame), (false, false));
    assert!(!c.animating());

    // Click again to fade out; reversal mid-fade starts from the current value.
    dispatch(&mut c, Event::Click(hit), ms(2000));
    dispatch(&mut c, Event::Frame, ms(2100));
    assert_eq!(alpha(&c), Some(48));
    dispatch(&mut c, Event::Click(hit), ms(2100));
    dispatch(&mut c, Event::Frame, ms(2200));
    assert_eq!(alpha(&c), Some(72), "back up from 50% toward 100%");
    dispatch(&mut c, Event::Frame, ms(2400));
    assert_eq!(alpha(&c), Some(96));
}

#[test]
fn z_toggles_zoom_with_the_origin_fixed_and_hits_follow() {
    let book = bundled::book().unwrap();
    let mut c = chart(&book, IPAD_PORTRAIT.1);
    let origin = c.transform().offset;
    let rect = c.words().iter().find(|w| w.text == "Señor").unwrap().rects[0];
    for expect_scale in [1.25, 1.] {
        let r = dispatch(&mut c, Event::Key("z"), ms(0));
        assert!(r.handled && r.redraw && !r.next_frame);
        assert_eq!(c.transform().scale, expect_scale);
        assert_eq!(c.transform().offset, origin, "page origin stays put");
        let hit = c.transform().to_view(centre(rect));
        assert!(dispatch(&mut c, Event::Click(hit), ms(0)).handled);
        assert_eq!(c.selected_word().unwrap().text, "Señor");
        // The highlight stays attached: it is drawn in page units under the
        // same transform.
        let t = ops(&c)
            .into_iter()
            .find_map(|op| match op {
                Op::Map(t) => Some(t),
                _ => None,
            })
            .unwrap();
        assert_eq!(t, c.transform());
        dispatch(&mut c, Event::Click(hit), ms(0)); // deselect for the next round
        dispatch(&mut c, Event::Frame, ms(500));
        dispatch(&mut c, Event::Frame, ms(900));
    }
    assert!(!dispatch(&mut c, Event::Key("x"), ms(0)).handled);
}

/// Logs each zoom callback, then delegates to the real chart.
struct Trace {
    chart: FixtureChart,
    log: Vec<(f64, Point, Duration)>,
}

impl View for Trace {
    fn render(&self, p: &mut dyn stavro_graphics::Painter) {
        self.chart.render(p)
    }
    fn on_zoom(&mut self, anchor: Point, factor: f64, now: Duration) -> stavro_application::Reply {
        self.log.push((factor, anchor, now));
        self.chart.on_zoom(anchor, factor, now)
    }
    fn on_frame(&mut self, now: Duration) -> stavro_application::Reply {
        self.chart.on_frame(now)
    }
}

#[test]
fn zoom_samples_arrive_in_order_and_keep_the_anchor_fixed() {
    let book = bundled::book().unwrap();
    let mut t = Trace {
        chart: chart(&book, IPAD_PORTRAIT.1),
        log: Vec::new(),
    };
    let anchor = Point(252.5, 148.25);
    let page = t.chart.transform().to_page(anchor);
    let samples = [
        (250u64, 0.5),
        (1500, 1.5),
        (4125, -0.25),
        (4125, 1.25),
        (13375, 2.),
    ];
    for (us, steps) in samples {
        dispatch(
            &mut t,
            Event::Zoom {
                anchor,
                factor: 1.1_f64.powf(steps),
            },
            Duration::from_micros(us),
        );
    }
    let times: Vec<u128> = t.log.iter().map(|l| l.2.as_micros()).collect();
    assert_eq!(times, [250, 1500, 4125, 4125, 13375]);
    for ((f, a, _), (_, steps)) in t.log.iter().zip(samples) {
        assert_eq!(*f, 1.1_f64.powf(steps));
        assert_eq!(*a, anchor);
    }
    // M3: each sample eases over 200 ms about its own anchor; the anchor's
    // page point stays put meanwhile and all five land 200 ms after the last.
    dispatch(&mut t, Event::Frame, Duration::from_micros(100_000));
    let mid = t.chart.transform();
    assert!(mid.scale > 1. && mid.scale < 1.61051);
    let back = mid.to_page(anchor);
    assert!((back.0 - page.0).abs() < 1e-9 && (back.1 - page.1).abs() < 1e-9);
    dispatch(&mut t, Event::Frame, Duration::from_micros(213_375));
    let tx = t.chart.transform();
    assert!((tx.scale - 1.61051).abs() < 1e-9, "{}", tx.scale);
    let back = tx.to_page(anchor);
    assert!((back.0 - page.0).abs() < 1e-9 && (back.1 - page.1).abs() < 1e-9);
    // Invalid factors are ignored.
    let before = t.chart.transform();
    assert!(!dispatch(&mut t, Event::Zoom { anchor, factor: 0. }, ms(1)).handled);
    assert!(
        !dispatch(
            &mut t,
            Event::Zoom {
                anchor,
                factor: f64::NAN
            },
            ms(1)
        )
        .handled
    );
    assert_eq!(t.chart.transform(), before);
}

#[test]
fn a_chart_with_no_interaction_requests_no_frames() {
    let book = bundled::book().unwrap();
    let mut c = chart(&book, MAC_WINDOW.1);
    for t in [0, 500, 2000] {
        let r = dispatch(&mut c, Event::Frame, ms(t));
        assert_eq!((r.handled, r.redraw, r.next_frame), (false, false, false));
    }
}

#[test]
fn the_staff_has_five_lines_and_two_bravura_noteheads_with_stems_at_their_anchors() {
    let book = bundled::book().unwrap();
    let c = chart(&book, IPAD_PORTRAIT.1);
    let s = c.staff().clone();
    let all = ops(&c);

    // Five staff lines, one space apart, spanning the content width.
    let lines: Vec<_> = all
        .iter()
        .filter_map(|op| match op {
            Op::Line(a, b, w, _) if a.1 >= s.top && a.1 < s.top + 5. * s.space => {
                Some((*a, *b, *w))
            }
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 5, "{lines:?}");
    for (i, (a, b, w)) in lines.iter().enumerate() {
        assert_eq!(*a, Point(s.left, s.top + s.space * i as f64));
        assert_eq!(*b, Point(s.right, a.1));
        assert!(
            (*w - 0.13 * s.space).abs() < 1e-9,
            "Bravura staffLineThickness"
        );
    }

    // Noteheads: right face, right glyph, right place.
    let id_of = |ch: char| {
        let l = book
            .layout(
                &ch.to_string(),
                TextStyle {
                    fonts: &[bundled::MUSIC],
                    size: 4. * s.space,
                },
                f64::INFINITY,
            )
            .unwrap();
        l.lines[0].runs[0].glyphs[0].id
    };
    let (black, half) = (id_of('\u{E0A4}'), id_of('\u{E0A3}'));
    assert_ne!(black, half);
    let music: Vec<_> = all
        .iter()
        .filter_map(|op| match op {
            Op::Text(f, size, g, _) if *f == bundled::MUSIC => Some((*size, g.clone())),
            _ => None,
        })
        .collect();
    let heads: Vec<_> = music.iter().flat_map(|(_, g)| g.iter()).collect();
    assert_eq!(heads.len(), 2);
    assert_eq!((heads[0].id, heads[0].baseline), (black, s.quarter.origin));
    assert_eq!((heads[1].id, heads[1].baseline), (half, s.half.origin));
    assert_eq!(
        music[0].0,
        4. * s.space,
        "the SMuFL em is four staff spaces"
    );
    // Bottom space centre, and top space centre.
    assert!((s.quarter.origin.1 - (s.top + 3.5 * s.space)).abs() < 1e-9);
    assert!((s.half.origin.1 - (s.top + 0.5 * s.space)).abs() < 1e-9);

    // Stems from Bravura.json: noteheadBlack stemUpSE (1.18, 0.168) and
    // noteheadHalf stemDownNW (0.0, -0.168), staff spaces, y up.
    let t = 0.12 * s.space;
    let up = s.quarter.stem;
    assert!(
        (up.0 + up.2 - (s.quarter.origin.0 + 1.18 * s.space)).abs() < 1e-9,
        "up stem is on the right"
    );
    assert!(
        (up.1 + up.3 - (s.quarter.origin.1 - 0.168 * s.space)).abs() < 1e-9,
        "joins the head edge"
    );
    assert!(up.2 - t < 1e-9 && up.3 > 3. * s.space);
    let down = s.half.stem;
    assert!(
        (down.0 - s.half.origin.0).abs() < 1e-9,
        "down stem is on the left"
    );
    assert!((down.1 - (s.half.origin.1 + 0.168 * s.space)).abs() < 1e-9);
    assert!(down.1 + down.3 > s.top + 4. * s.space - 1.);
    assert!(all
        .iter()
        .any(|op| matches!(op, Op::Fill(r, _) if *r == up)));
    assert!(all
        .iter()
        .any(|op| matches!(op, Op::Fill(r, _) if *r == down)));

    // Selection changes leave the music drawing unchanged.
    let music_ops = |v: &FixtureChart| -> Vec<Op> {
        ops(v)
            .into_iter()
            .filter(|op| match op {
                Op::Text(f, ..) => *f == bundled::MUSIC,
                Op::Fill(r, _) => *r == up || *r == down,
                Op::Line(a, ..) => a.1 >= up.1.min(s.top),
                _ => false,
            })
            .collect()
    };
    let before = music_ops(&c);
    let mut c = c;
    let word = c.words()[3].rects[0];
    let hit = c.transform().to_view(centre(word));
    dispatch(&mut c, Event::Click(hit), ms(0));
    dispatch(&mut c, Event::Frame, ms(300));
    assert!(c.selected_word().is_some());
    assert_eq!(music_ops(&c), before);
}

#[test]
fn spanish_and_korean_render_with_the_right_faces_and_no_missing_glyph() {
    let book = bundled::book().unwrap();
    let c = chart(&book, IPAD_PORTRAIT.1);
    // Recorder: Latin text in Noto Sans, Hangul in Noto Sans KR, notes in Bravura.
    let fonts: std::collections::BTreeSet<FontId> = ops(&c)
        .iter()
        .filter_map(|op| match op {
            Op::Text(f, ..) => Some(*f),
            _ => None,
        })
        .collect();
    assert_eq!(
        fonts,
        [
            bundled::TEXT,
            bundled::KOREAN,
            bundled::MUSIC,
            bundled::BOLD,
            bundled::ITALIC
        ]
        .into_iter()
        .collect()
    );

    // Real renderer: no paint errors, and ink on the Spanish and Korean rows.
    let (w, h) = c.page_size();
    let mut surface = RasterSurface::new(w as u32 + 48, h as u32 + 48, 1.).unwrap();
    surface.clear([200, 200, 200, 255]);
    {
        let mut p = surface.painter(&book);
        c.render(&mut p);
    }
    assert_eq!(surface.take_errors(), vec![]);
    let px = surface.pixels();
    let region = |line: usize| {
        let base = c.lyric_lines()[line].baselines[0];
        let (x0, y0) = (
            c.transform().offset.0 + 24.,
            c.transform().offset.1 + base - 14.,
        );
        (x0 as u32, y0 as u32, x0 as u32 + 300, y0 as u32 + 18)
    };
    let paper = [255, 253, 248, 255];
    for (name, line) in [("Spanish", 2), ("Korean", 4)] {
        let n = ink(&px, region(line), paper);
        assert!(n > 250, "{name} line has ink, got {n}");
    }
    // A blank band between sections has none.
    assert_eq!(ink(&px, (60, 24 + 6, 300, 24 + 12), paper), 0);

    // Positive control for the "no MissingGlyph" claim: a character no
    // bundled face covers is reported, not substituted.
    let bad = "{title: T}\n[C]Ça va 日本\n";
    match FixtureChart::from_source(bad, &config(500., REFERENCE), &book) {
        Err(stavro_graphics_demo::chart::ChartError::Text(TextError::MissingGlyph {
            ch: '日',
            ..
        })) => {}
        Err(e) => panic!("wrong error: {e}"),
        Ok(_) => panic!("日 must be reported as a missing glyph"),
    }
}

fn ink(
    px: &stavro_graphics_skia::Pixels,
    (x0, y0, x1, y1): (u32, u32, u32, u32),
    bg: [u8; 4],
) -> usize {
    let mut n = 0;
    for y in y0..y1.min(px.height) {
        for x in x0..x1.min(px.width) {
            let p = px.get(x, y);
            if (0..3).any(|i| p[i].abs_diff(bg[i]) > 24) {
                n += 1;
            }
        }
    }
    n
}

/// Writes the review PNGs (target/review/chart-<width>.png) and checks each
/// is non-blank. Both named widths, plus the print width.
#[test]
fn both_named_widths_render_to_review_images() {
    let book = bundled::book().unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/review");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, w, size) in [
        (IPAD_PORTRAIT.0, IPAD_PORTRAIT.1, REFERENCE),
        (MAC_WINDOW.0, MAC_WINDOW.1, REFERENCE),
        (PRINT.0, PRINT.1, PRINT_LYRIC_SIZE),
    ] {
        let c = FixtureChart::new(&config(w, size), &book).unwrap();
        let (pw, ph) = c.page_size();
        let mut s = RasterSurface::new((pw as u32 + 48) * 2, (ph as u32 + 48) * 2, 2.).unwrap();
        s.clear([200, 200, 200, 255]);
        {
            let mut p = s.painter(&book);
            c.render(&mut p);
        }
        assert_eq!(s.take_errors(), vec![], "{name}");
        let px = s.pixels();
        assert!(
            ink(&px, (0, 0, px.width, px.height), [200, 200, 200, 255]) > 100_000,
            "{name}"
        );
        std::fs::write(
            dir.join(format!("chart-{name}.png")),
            s.encode_png().unwrap(),
        )
        .unwrap();
    }
}
