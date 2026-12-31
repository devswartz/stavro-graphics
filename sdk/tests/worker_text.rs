//! Headless text probe: a worker thread measures while another consumer
//! draws, and what the worker measured is then compared with drawn pixels.
//!
//! It uses only `stavro_graphics_sdk` and the fonts in it, so this file can be
//! built unchanged against a packaged SDK.
#![forbid(unsafe_code)]

use stavro_graphics_sdk::{
    fonts::bundled, Direction, FontBook, FontError, FontId, FontStyle, Glyph, MetricsError,
    PaintError, Painter, Paragraph, PdfDocument, PlacedRun, Point, RasterSurface, Rect, Rgba,
    StaleFonts, TextError, TextLayout, TextMeasure, TextSpan, TextStyle,
};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{mpsc, Barrier};

const INK: Rgba = [0, 0, 0, 255];
const PAPER: Rgba = [255, 255, 255, 255];
const SIZE: f64 = 40.;
/// Pixels per logical unit.
const SCALE: f64 = 4.;
/// Glyphs stand on quarter pixels and their edges are smoothed: a drawn edge
/// can be this far (logical units) from the outline's.
const NEAR: f64 = 1.25 / SCALE;
/// Where a text is drawn.
const AT: Point = Point(20., 20.);

const LIGATURE: &str = "office shelf";
/// Two marks with no composed letter, which stay glyphs of their own, and one
/// (n with tilde) that the font composes.
const COMBINING: &str = "q\u{301}m\u{308} n\u{303}";
const MIXED: &str = "abc שלום עולם def مرحبا 123";
const FALLBACK: &str = "Sing 노래 now";
const TEXTS: [&str; 4] = [LIGATURE, COMBINING, MIXED, FALLBACK];
/// SMuFL noteheadBlack and noteheadHalf.
const MUSIC: &str = "\u{E0A4}\u{E0A3}";

/// The bundled fonts from their bytes, as an application loads its own;
/// `first` takes the place of the text face.
fn book_with(first: &[u8]) -> FontBook {
    FontBook::from_bytes([
        ("text", first),
        ("Korean", bundled::NOTO_SANS_KR),
        ("music", bundled::BRAVURA),
        ("bold", bundled::NOTO_SANS_BOLD),
        ("italic", bundled::NOTO_SANS_ITALIC),
        ("Hebrew", bundled::NOTO_SANS_HEBREW),
        ("Arabic", bundled::NOTO_SANS_ARABIC),
    ])
    .expect("the pinned fonts load")
}

fn book() -> FontBook {
    book_with(bundled::NOTO_SANS)
}

fn style(fonts: &[FontId]) -> TextStyle<'_> {
    TextStyle { fonts, size: SIZE }
}

const TEXT_FONTS: [FontId; 4] = [
    bundled::TEXT,
    bundled::KOREAN,
    bundled::HEBREW,
    bundled::ARABIC,
];

fn spans(text: &str) -> [TextSpan<'static>; 1] {
    [TextSpan {
        range: 0..text.len(),
        style: style(&TEXT_FONTS),
        color: INK,
    }]
}

/// Everything the worker hands over.
#[derive(Debug, Clone, PartialEq)]
struct Measured {
    texts: Vec<Paragraph>,
    music: TextLayout,
    /// The ink box of every text, from the worker's fonts.
    ink: Vec<Rect>,
}

fn measure(book: &FontBook) -> Measured {
    let texts: Vec<Paragraph> = TEXTS
        .iter()
        .map(|t| {
            book.paragraph(t, &spans(t), Direction::Ltr, 400.)
                .expect("every character has a font")
        })
        .collect();
    let ink = texts
        .iter()
        .map(|p| ink_of(book, &runs_of(p)).unwrap().unwrap())
        .collect();
    Measured {
        texts,
        music: book
            .layout(MUSIC, style(&[bundled::MUSIC]), f64::INFINITY)
            .unwrap(),
        ink,
    }
}

fn runs_of(p: &Paragraph) -> Vec<PlacedRun> {
    p.placed(AT).into_iter().map(|(run, _)| run).collect()
}

fn ink_of(book: &FontBook, runs: &[PlacedRun]) -> Result<Option<Rect>, MetricsError> {
    let mut all: Option<Rect> = None;
    for run in runs {
        if let Some(b) = book.ink_bounds(run)? {
            all = Some(match all {
                None => b,
                Some(a) => {
                    let (x, y) = (a.0.min(b.0), a.1.min(b.1));
                    let (r, l) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
                    Rect(x, y, r - x, l - y)
                }
            });
        }
    }
    Ok(all)
}

/// Draw on paper; give the pixels and what went wrong.
fn drawn(book: &FontBook, draw: impl FnOnce(&mut dyn Painter)) -> (Vec<u8>, Vec<PaintError>) {
    let mut surface = RasterSurface::new(W, H, SCALE).unwrap();
    surface.clear(PAPER);
    draw(&mut surface.painter(book));
    let errors = surface.take_errors();
    (surface.pixels().data, errors)
}

const W: u32 = 1800;
const H: u32 = 720;

/// The box of every pixel that is not paper, in logical units.
fn pixel_box(data: &[u8]) -> Option<Rect> {
    let (mut l, mut t, mut r, mut b) = (W, H, 0, 0);
    for (i, p) in data.as_chunks::<4>().0.iter().enumerate() {
        if *p != PAPER {
            let (x, y) = (i as u32 % W, i as u32 / W);
            (l, t) = (l.min(x), t.min(y));
            (r, b) = (r.max(x + 1), b.max(y + 1));
        }
    }
    let u = |v: u32| f64::from(v) / SCALE;
    (r > 0).then(|| Rect(u(l), u(t), u(r - l), u(b - t)))
}

fn assert_near(measured: Rect, pixels: Rect, what: &str) {
    let edges = |r: Rect| [r.0, r.1, r.0 + r.2, r.1 + r.3];
    for (m, p) in edges(measured).into_iter().zip(edges(pixels)) {
        assert!(
            (m - p).abs() <= NEAR,
            "{what}: measured {measured:?}, drawn {pixels:?}"
        );
    }
}

/// Measure on a worker, with its own fonts, while this thread draws with its
/// own. Each goes on until the other has done three rounds, so they overlap.
fn measure_while_drawing() -> Measured {
    let (rounds, frames) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let start = Barrier::new(2);
    let (send, receive) = mpsc::channel();
    std::thread::scope(|s| {
        s.spawn(|| {
            // Dropped at the end or by a panic, which ends the loop below.
            let send = send;
            let book = book();
            start.wait();
            while rounds.load(SeqCst) < 3 || frames.load(SeqCst) < 3 {
                send.send(measure(&book)).expect("the drawer listens");
                rounds.fetch_add(1, SeqCst);
            }
        });
        let book = book();
        let page = measure(&book);
        let frame = || {
            drawn(&book, |p| {
                for (i, t) in page.texts.iter().enumerate() {
                    t.draw(p, Point(5., 5. + 30. * i as f64));
                }
            })
        };
        let first = frame();
        assert_eq!(first.1, []);
        assert!(pixel_box(&first.0).is_some());
        let mut results: Vec<Measured> = Vec::new();
        start.wait();
        loop {
            assert!(frame() == first, "a frame changed while a worker measured");
            frames.fetch_add(1, SeqCst);
            match receive.try_recv() {
                Ok(m) => results.push(m),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
        assert!(results.len() >= 3, "the worker measured");
        for r in &results {
            assert!(*r == page, "both threads measure the same");
        }
        results.swap_remove(0)
    })
}

#[test]
fn a_worker_measures_what_another_thread_draws() {
    let m = measure_while_drawing();
    let book = book();
    for (text, (p, ink)) in TEXTS.iter().zip(m.texts.iter().zip(&m.ink)) {
        assert_eq!(p.fonts(), Some(book.id()));
        let (pixels, errors) = drawn(&book, |painter| p.draw(painter, AT));
        assert_eq!(errors, [], "{text}");
        assert_near(*ink, pixel_box(&pixels).unwrap(), text);
        glyphs_stand_between_their_carets(&book, text, p);
        carets_come_back(text, p);
    }
    ligature(&book, &m.texts[0]);
    combining(&m.texts[1]);
    mixed(&m.texts[2]);
    fallback(&book, &m.texts[3]);
    music(&book, &m.music);
}

/// Every glyph alone: its box is where its pixels are, inside its line, and
/// over the caret stops of the text it stands for.
fn glyphs_stand_between_their_carets(book: &FontBook, text: &str, p: &Paragraph) {
    for (index, line) in p.lines.iter().enumerate() {
        assert!(line.ascent > 0. && line.descent > 0.);
        for run in &line.runs {
            for g in &run.glyphs {
                let alone = PlacedRun {
                    font: run.font,
                    size: run.size,
                    glyphs: vec![Glyph {
                        id: g.id,
                        baseline: Point(AT.0 + g.x, AT.1 + line.baseline + g.y),
                    }],
                    source: Default::default(),
                    fonts: line.fonts,
                };
                let what = format!("{text:?}, glyph {} at byte {}", g.id, g.cluster);
                let (pixels, errors) = drawn(book, |p| alone.draw(p, INK));
                assert_eq!(errors, [], "{what}");
                let (ink, pixels) = (book.ink_bounds(&alone).unwrap(), pixel_box(&pixels));
                let (Some(ink), Some(px)) = (ink, pixels) else {
                    assert_eq!(ink, pixels, "{what}");
                    assert_eq!(&text[g.cluster..=g.cluster], " ", "{what}");
                    continue;
                };
                assert_near(ink, px, &what);
                let (top, bottom) = (px.1 - AT.1, px.1 + px.3 - AT.1);
                assert!(
                    top >= line.baseline - line.ascent - NEAR
                        && bottom <= line.baseline + line.descent + NEAR,
                    "{what}: {px:?} outside {line:?}"
                );
                let middle = px.0 + px.2 / 2. - AT.0;
                let over = p
                    .graphemes
                    .iter()
                    .find(|gr| gr.line == index && gr.x0 <= middle && middle <= gr.x1)
                    .unwrap_or_else(|| panic!("{what}: no caret stops around {middle}"));
                assert_eq!(over.rtl, run.direction == Direction::Rtl, "{what}");
                // A ligature is over any of its letters.
                assert!(
                    over.range.start < g.cluster + source_len(run, g.cluster)
                        && g.cluster < over.range.end,
                    "{what}: drawn over {:?}",
                    &text[over.range.clone()]
                );
            }
        }
    }
}

/// Bytes of text that the glyphs of the cluster at `byte` spell.
fn source_len(run: &stavro_graphics_sdk::ShapedRun, byte: usize) -> usize {
    let glyphs = run.glyphs.iter().enumerate();
    glyphs
        .filter(|(_, g)| g.cluster == byte)
        .map(|(i, _)| run.source.cluster(i).len())
        .sum()
}

/// Each caret stop is a place on the screen that gives the same place back.
fn carets_come_back(text: &str, p: &Paragraph) {
    let carets = p.carets();
    assert!(carets.len() > p.graphemes.len());
    for c in carets {
        assert!(text.is_char_boundary(c.offset));
        let r = p.caret_rect(c).unwrap();
        let hit = p.hit(Point(r.x, (r.top + r.bottom) / 2.));
        assert_eq!(p.caret_rect(hit), Some(r), "{text:?} {c:?}");
    }
}

/// The left edges of the graphemes of `range`, in text order.
fn stops(p: &Paragraph, range: std::ops::Range<usize>) -> Vec<f64> {
    let inside = p
        .graphemes
        .iter()
        .filter(|g| range.contains(&g.range.start));
    inside.map(|g| g.x0).collect()
}

fn ligature(book: &FontBook, p: &Paragraph) {
    let run = &p.lines[0].runs[0];
    let at = LIGATURE.find("ffi").unwrap();
    let glyphs: Vec<_> = run
        .glyphs
        .iter()
        .filter(|g| (at..at + 3).contains(&g.cluster))
        .collect();
    let [one] = glyphs[..] else {
        panic!("ffi is one glyph: {glyphs:?}");
    };
    // A stop before each letter, inside the glyph's ink after the first.
    let x = stops(p, at..at + 3);
    let ink = book.glyph_metrics(run.font, SIZE, one.id).unwrap();
    let Rect(left, _, width, _) = ink.ink.unwrap();
    assert_eq!(x[0], one.x);
    assert!(x[0] < x[1] && x[1] < x[2], "{x:?}");
    assert!(x[1] > one.x + left && x[2] < one.x + left + width);
    assert!((one.x + ink.advance - stops(p, at + 3..at + 4)[0]).abs() < 1e-3);
}

fn combining(p: &Paragraph) {
    let run = &p.lines[0].runs[0];
    // One caret stop for each letter with its mark, however many glyphs.
    for (letter, end, glyphs) in [(0, 3, 2), (3, 6, 2), (7, 10, 1)] {
        let range = letter..end;
        assert_eq!(
            run.glyphs
                .iter()
                .filter(|g| range.contains(&g.cluster))
                .count(),
            glyphs,
            "{run:?}"
        );
        assert_eq!(stops(p, range).len(), 1);
        assert!(!p.is_boundary(letter + 1));
    }
}

fn mixed(p: &Paragraph) {
    // Long enough to wrap, so this looks at both lines.
    assert_eq!(p.lines.len(), 2);
    let runs: Vec<_> = p.lines.iter().flat_map(|l| &l.runs).collect();
    for (word, rtl) in [
        ("abc", false),
        ("שלום", true),
        ("def", false),
        ("مرحبا", true),
    ] {
        let at = MIXED.find(word).unwrap();
        let run = runs
            .iter()
            .find(|r| r.glyphs.iter().any(|g| g.cluster == at))
            .unwrap();
        assert_eq!(run.direction == Direction::Rtl, rtl, "{word}");
        let x = stops(p, at..at + word.len());
        assert!(x.is_sorted_by(|a, b| (a < b) != rtl), "{word}: {x:?}");
    }
}

fn fallback(book: &FontBook, p: &Paragraph) {
    let at = FALLBACK.find("노래").unwrap();
    let range = at..at + "노래".len();
    let [s] = &p.substitutions(&spans(FALLBACK))[..] else {
        panic!("one word needs another font");
    };
    assert_eq!(
        (s.range.clone(), s.requested, s.used),
        (range, bundled::TEXT, bundled::KOREAN)
    );
    let one_style = style(&TEXT_FONTS);
    let line = book.layout(FALLBACK, one_style, f64::INFINITY).unwrap();
    assert_eq!(line.substitutions(one_style), std::slice::from_ref(s));
    let plain = book.layout(LIGATURE, one_style, f64::INFINITY).unwrap();
    assert_eq!(plain.substitutions(one_style), []);
}

/// Noteheads: the font's metadata, the measured box and the pixels agree on
/// where a stem goes.
fn music(book: &FontBook, l: &TextLayout) {
    let runs = l.place(AT);
    let space = SIZE / 4.;
    for (i, name) in ["noteheadBlack", "noteheadHalf"].into_iter().enumerate() {
        let alone = PlacedRun {
            glyphs: vec![runs[0].glyphs[i]],
            ..runs[0].clone()
        };
        let (pixels, errors) = drawn(book, |p| {
            p.glyph_run(&alone, INK);
        });
        assert_eq!(errors, []);
        let px = pixel_box(&pixels).unwrap();
        assert_near(book.ink_bounds(&alone).unwrap().unwrap(), px, name);
        let anchors = bundled::glyph_anchors(name);
        let anchor = |want: &str| {
            let (_, [x, y]) = anchors.iter().find(|(n, _)| *n == want).unwrap();
            let Point(gx, gy) = alone.glyphs[0].baseline;
            Point(gx + x * space, gy - y * space)
        };
        let (up, down) = (anchor("stemUpSE"), anchor("stemDownNW"));
        assert!(
            (up.0 - (px.0 + px.2)).abs() <= NEAR,
            "{name}: {up:?} {px:?}"
        );
        assert!((down.0 - px.0).abs() <= NEAR, "{name}: {down:?} {px:?}");
        assert!(px.1 < up.1 && up.1 < down.1 && down.1 < px.1 + px.3);
    }
}

#[test]
fn a_result_for_other_fonts_is_refused() {
    let m = measure_while_drawing();
    // The application changes its text face while the result is on its way.
    let (old, new) = (book(), book_with(bundled::NOTO_SERIF));
    let stale = StaleFonts {
        measured: old.id(),
        current: new.id(),
    };
    assert_ne!(old.id(), new.id());
    let runs = runs_of(&m.texts[0]);
    assert_eq!(new.check_fonts(m.texts[0].fonts()), Err(stale));
    assert_eq!(new.check_fonts(m.music.fonts()), Err(stale));
    assert_eq!(ink_of(&new, &runs), Err(MetricsError::StaleFonts(stale)));

    let refused = vec![PaintError::StaleFonts(stale); runs.len()];
    let (pixels, errors) = drawn(&new, |p| m.texts[0].draw(p, AT));
    assert_eq!(errors, refused);
    assert_eq!(pixel_box(&pixels), None, "nothing is drawn");
    let mut bytes = Vec::new();
    let mut pdf = PdfDocument::new(&mut bytes);
    m.texts[0].draw(&mut pdf.page(400., 200.).painter(&new), AT);
    assert_eq!(pdf.finish(), Err(refused));

    // Measured again it is drawn, in the other face.
    let again = measure(&new);
    let (after, errors) = drawn(&new, |p| again.texts[0].draw(p, AT));
    assert_eq!(errors, []);
    assert_near(again.ink[0], pixel_box(&after).unwrap(), "measured again");
    let (before, _) = drawn(&old, |p| m.texts[0].draw(p, AT));
    assert!(before != after);
}

#[test]
fn a_pdf_takes_the_same_measurement() {
    let m = measure_while_drawing();
    let mut bytes = Vec::new();
    let mut pdf = PdfDocument::new(&mut bytes);
    for p in &m.texts {
        p.draw(&mut pdf.page(450., 130.).painter(&book()), AT);
    }
    assert_eq!(pdf.finish(), Ok(()));
    assert!(bytes.starts_with(b"%PDF-"));
}

#[test]
fn a_missing_font_is_an_error() {
    let book = book();
    let none = FontId(99);
    let text = |fonts: &[FontId]| book.layout(FALLBACK, style(fonts), f64::INFINITY).err();
    assert_eq!(text(&[none]), Some(TextError::UnknownFont(none)));
    let byte = FALLBACK.find('노').unwrap();
    assert_eq!(
        text(&[bundled::TEXT]),
        Some(TextError::MissingGlyph { ch: '노', byte })
    );
    assert_eq!(book.resolve("No Such Family", FontStyle::REGULAR), None);
    let family = &book.families()[0];
    assert_eq!(
        book.resolve(family, FontStyle::BOLD).unwrap().font,
        bundled::BOLD
    );
    assert_eq!(
        FontBook::from_bytes([("broken", &b"not a font"[..])]).err(),
        Some(FontError::Unreadable {
            label: "broken".into()
        })
    );
    let glyph = Glyph {
        id: 1,
        baseline: AT,
    };
    let (pixels, errors) = drawn(&book, |p| p.glyphs(none, SIZE, &[glyph], INK));
    assert_eq!(errors, [PaintError::UnknownFont(none)]);
    assert_eq!(pixel_box(&pixels), None);
}
