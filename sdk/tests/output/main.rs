//! Output probe: one sheet of positioned content drawn to the screen path, to
//! raster pages and to PDF pages, with the same places at every resolution,
//! and the errors of an export that cannot be delivered.
//!
//! It uses only `stavro_graphics_sdk` and the fonts in it, so this folder can
//! be built unchanged against a packaged SDK.
#![forbid(unsafe_code)]

mod pdf;

use stavro_graphics_sdk::{
    fonts::bundled, image_from_rgba, print::mm, print::PageSize, Damage, Direction, FontBook,
    FontId, Glyph, Image, PaintError, Painter, Paragraph, PdfDocument, PdfError, PlacedRun, Point,
    RasterSurface, Rect, RetainedFrame, Rgba, TextMeasure, TextSpan, TextStyle,
};
use std::io::{self, Write};

const INK: Rgba = [0, 0, 0, 255];
const PAPER: Rgba = [255, 255, 255, 255];
const PAGES: [PageSize; 2] = [PageSize::LETTER, PageSize::A4];

const RULE: Rect = Rect(72., 72., mm(100.), 3.);
const TEXT_AT: Point = Point(72., 96.);
/// The top of the music's line; Bravura's ascent is several staff spaces.
const MUSIC_AT: Point = Point(72., 225.);
const CLIP: Rect = Rect(72., 350., 100., 40.);
/// Larger than the clip on every side.
const CLIPPED: Rect = Rect(52., 330., 140., 80.);
const PICTURE: Rect = Rect(300., 350., 48., 32.);
/// A stroke two points wide between these.
const STROKE: [Point; 2] = [Point(72., 430.), Point(372., 430.)];

const TEXT: &str = "The office shelf holds affine scores, a long ruler and שלום עולם \
                    beside the piano, ready to be printed at its true size.";

/// The sheet, measured once for every destination.
struct Sheet {
    paragraph: Paragraph,
    music: Vec<PlacedRun>,
    image: Image,
}

impl Sheet {
    fn new(book: &FontBook, width: f64) -> Self {
        let fonts: [FontId; 2] = [bundled::TEXT, bundled::HEBREW];
        let span = TextSpan {
            range: 0..TEXT.len(),
            style: TextStyle {
                fonts: &fonts,
                size: 16.,
            },
            color: INK,
        };
        // SMuFL noteheadBlack and noteheadHalf.
        let music = TextStyle {
            fonts: &[bundled::MUSIC],
            size: 40.,
        };
        Self {
            paragraph: book
                .paragraph(TEXT, &[span], Direction::Ltr, width)
                .unwrap(),
            music: book
                .layout("\u{E0A4}\u{E0A3}", music, f64::INFINITY)
                .unwrap()
                .place(MUSIC_AT),
            image: image_from_rgba(4, 4, &[0, 0, 0, 255].repeat(16), 1.).unwrap(),
        }
    }

    fn draw(&self, p: &mut dyn Painter) {
        p.fill(RULE, INK);
        self.paragraph.draw(p, TEXT_AT);
        self.music.iter().for_each(|run| run.draw(p, INK));
        p.save();
        p.clip(CLIP);
        p.fill(CLIPPED, INK);
        p.restore();
        p.draw_image(&self.image, Rect(0., 0., 4., 4.), PICTURE, 1.);
        p.line(STROKE[0], STROKE[1], 2., INK);
    }

    /// The glyphs of each line of text, one by one, then the music's.
    fn lines(&self) -> Vec<Vec<PlacedRun>> {
        let mut glyphs: Vec<PlacedRun> = Vec::new();
        for (run, _) in self.paragraph.placed(TEXT_AT) {
            glyphs.extend(run.glyphs.iter().map(|g| PlacedRun {
                glyphs: vec![*g],
                source: Default::default(),
                ..run.clone()
            }));
        }
        let mut lines = Vec::new();
        for line in &self.paragraph.lines {
            let baseline = TEXT_AT.1 + line.baseline;
            let on = |r: &PlacedRun| (r.glyphs[0].baseline.1 - baseline).abs() < 1.;
            let (of_line, rest) = glyphs.into_iter().partition(on);
            lines.push(of_line);
            glyphs = rest;
        }
        assert!(glyphs.is_empty(), "every glyph has its line");
        lines.push(self.music.clone());
        lines
    }

    /// Where each thing on the sheet is to be found, and the box of its ink.
    fn places(&self, book: &FontBook) -> Vec<(String, Rect, Rect)> {
        let mut places = vec![
            ("rule".into(), Rect(0., 60., 612., 30.), RULE),
            ("clip".into(), Rect(40., 320., 220., 100.), CLIP),
            ("image".into(), Rect(270., 320., 120., 100.), PICTURE),
            (
                "stroke".into(),
                Rect(0., 422., 612., 16.),
                Rect(STROKE[0].0, STROKE[0].1 - 1., STROKE[1].0 - STROKE[0].0, 2.),
            ),
        ];
        let lines = self.lines();
        for (i, runs) in lines.iter().enumerate() {
            let band = match self.paragraph.lines.get(i) {
                Some(l) => Rect(0., TEXT_AT.1 + l.top, 612., l.bottom - l.top),
                None => Rect(0., 280., 612., 40.),
            };
            let ink = runs
                .iter()
                .filter_map(|r| book.ink_bounds(r).unwrap())
                .reduce(union)
                .unwrap();
            places.push((format!("line {i}"), band, ink));
        }
        places
    }
}

fn union(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.0.min(b.0), a.1.min(b.1));
    let (r, l) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
    Rect(x, y, r - x, l - y)
}

/// A drawn page: opaque RGBA pixels at `scale` pixels a point.
struct Drawn {
    data: Vec<u8>,
    width: u32,
    scale: f64,
}

/// What a raster page of `size` shows.
fn raster(book: &FontBook, sheet: &Sheet, size: PageSize, dpi: f64) -> Drawn {
    let mut surface = RasterSurface::page(size, dpi).unwrap();
    surface.clear(PAPER);
    sheet.draw(&mut surface.painter(book));
    assert_eq!(surface.take_errors(), []);
    Drawn {
        width: surface.width(),
        data: surface.pixels().data,
        scale: dpi / 72.,
    }
}

/// What a window of a Letter page's size presents at `scale`.
fn screen(book: &FontBook, sheet: &Sheet, scale: f64) -> Drawn {
    let size = ((612. * scale) as u32, (792. * scale) as u32);
    let mut frame = RetainedFrame::default();
    frame
        .paint(size, scale, PAPER, book, Damage::NONE, |p| sheet.draw(p))
        .unwrap();
    Drawn {
        data: frame.data().to_vec(),
        width: size.0,
        scale,
    }
}

/// What differs between the pixels and the places: a thing whose ink is not
/// where it should be, or ink that belongs to nothing. Edges are smoothed and
/// glyphs stand on quarter pixels, so an edge may be 1.25 pixels off.
fn wrong(drawn: &Drawn, places: &[(String, Rect, Rect)]) -> Vec<String> {
    let near = 1.25 / drawn.scale;
    let mut found: Vec<Option<Rect>> = vec![None; places.len()];
    let mut stray = 0;
    for (i, p) in drawn.data.as_chunks::<4>().0.iter().enumerate() {
        if *p == PAPER {
            continue;
        }
        let (x, y) = (i as u32 % drawn.width, i as u32 / drawn.width);
        let pixel = Rect(
            f64::from(x) / drawn.scale,
            f64::from(y) / drawn.scale,
            1. / drawn.scale,
            1. / drawn.scale,
        );
        let (cx, cy) = (pixel.0 + pixel.2 / 2., pixel.1 + pixel.3 / 2.);
        let inside = |b: Rect| b.0 <= cx && cx < b.0 + b.2 && b.1 <= cy && cy < b.1 + b.3;
        match places.iter().position(|(_, band, _)| inside(*band)) {
            Some(n) => found[n] = Some(found[n].map_or(pixel, |f| union(f, pixel))),
            None => stray += 1,
        }
    }
    let edges = |r: Rect| [r.0, r.1, r.0 + r.2, r.1 + r.3];
    let mut wrong: Vec<String> = places
        .iter()
        .zip(found)
        .filter(|((_, _, ink), found)| {
            found.is_none_or(|f| {
                let pairs = edges(*ink).into_iter().zip(edges(f));
                pairs.into_iter().any(|(a, b)| (a - b).abs() > near)
            })
        })
        .map(|((name, _, ink), found)| format!("{name}: {ink:?} drawn as {found:?}"))
        .collect();
    if stray > 0 {
        wrong.push(format!("{stray} pixels belong to nothing"));
    }
    wrong
}

#[test]
fn screen_and_raster_show_the_same_places_at_every_resolution() {
    let book = bundled::book().unwrap();
    let sheet = Sheet::new(&book, 300.);
    assert!(sheet.paragraph.lines.len() >= 3, "the text wraps");
    let places = sheet.places(&book);
    for dpi in [72., 96., 144., 300.] {
        for size in PAGES {
            let drawn = raster(&book, &sheet, size, dpi);
            assert_eq!(wrong(&drawn, &places), [""; 0], "raster at {dpi} dpi");
        }
    }
    for scale in [1., 1.25, 2.] {
        let drawn = screen(&book, &sheet, scale);
        assert_eq!(wrong(&drawn, &places), [""; 0], "screen at {scale}");
    }
    // Controls: lines broken elsewhere and a rule two points off are seen.
    let other = Sheet::new(&book, 270.);
    assert!(!wrong(&raster(&book, &other, PageSize::LETTER, 72.), &places).is_empty());
    let mut moved = places.clone();
    moved[0].2 .0 += 2.;
    let said = wrong(&screen(&book, &sheet, 1.), &moved);
    assert!(said.len() == 1 && said[0].starts_with("rule"), "{said:?}");
}

fn export(book: &FontBook, sheet: &Sheet, out: &mut dyn Write) -> Result<(), PdfError> {
    PdfDocument::write_to(out, |pdf| {
        for size in PAGES {
            sheet.draw(&mut pdf.page_sized(size).painter(book));
        }
    })
}

fn near(found: &[[f64; 4]], want: &[[f64; 4]]) -> bool {
    found.len() == want.len()
        && found
            .iter()
            .flatten()
            .zip(want.iter().flatten())
            .all(|(a, b)| (a - b).abs() < 0.01)
}

/// Whether the page shows exactly the sheet's glyphs, each string where its
/// first glyph was measured, with the same glyphs on each baseline.
fn same_text(page: &pdf::Page, sheet: &Sheet) -> bool {
    let measured: Vec<Glyph> = sheet
        .lines()
        .iter()
        .flatten()
        .flat_map(|r| r.glyphs.clone())
        .collect();
    let at = |g: &Glyph, p: (f64, f64)| {
        (g.baseline.0 - p.0).abs() < 0.01 && (g.baseline.1 - p.1).abs() < 0.01
    };
    let placed = page.text.iter().all(|(origin, ids)| {
        let first = |g: &Glyph| g.id == ids[0] && at(g, *origin);
        measured.iter().any(first)
    });
    let key = |y: f64, id: u16| ((y * 10.).round() as i64, id);
    let mut shown: Vec<_> = page
        .text
        .iter()
        .flat_map(|(origin, ids)| ids.iter().map(move |id| key(origin.1, *id)))
        .collect();
    let mut wanted: Vec<_> = measured.iter().map(|g| key(g.baseline.1, g.id)).collect();
    shown.sort_unstable();
    wanted.sort_unstable();
    placed && shown == wanted
}

#[test]
fn a_pdf_puts_the_same_things_in_the_same_places() {
    let book = bundled::book().unwrap();
    let sheet = Sheet::new(&book, 300.);
    let mut bytes = Vec::new();
    export(&book, &sheet, &mut bytes).unwrap();
    let pages = pdf::pages(&bytes);
    assert_eq!(pages.len(), 2);
    let r = |r: Rect| [r.0, r.1, r.2, r.3];
    for (page, size) in pages.iter().zip(PAGES) {
        let (w, h) = page.size;
        // The renderer puts a page on a grid of quarter points (A4 becomes
        // 595.25 x 842); the content below is exact.
        for (got, want) in [(w, size.width), (h, size.height)] {
            assert!(
                (got - want).abs() <= 0.125 && (got * 4.).fract() == 0.,
                "{got}"
            );
        }
        // Vectors and text, and the one image: nothing else is on the page.
        assert!(
            near(&page.fills, &[r(RULE), r(CLIPPED)]),
            "{:?}",
            page.fills
        );
        assert!(near(&page.clips, &[r(CLIP)]), "{:?}", page.clips);
        assert!(near(&page.images, &[r(PICTURE)]), "{:?}", page.images);
        let stroke = [STROKE[0].0, STROKE[0].1, STROKE[1].0, STROKE[1].1];
        assert!(near(&page.lines, &[stroke]), "{:?}", page.lines);
        assert!(same_text(page, &sheet), "{:?}", page.text);
        // Control: other line endings are seen.
        assert!(!same_text(page, &Sheet::new(&book, 270.)));
    }
    let count = |what: &str| {
        bytes
            .windows(what.len())
            .filter(|w| *w == what.as_bytes())
            .count()
    };
    // The opaque picture, stored once for both pages; no page is a picture.
    assert_eq!((count("/Subtype /Image"), count("/Width 4\n")), (1, 1));
    // Subsets of the TrueType faces, and outlines for the music face.
    assert!(count("/FontFile2") >= 2 && count("/Subtype /Type3") >= 1);
    assert!(count("+NotoSans-Regular") > 0 && count("+Bravura") > 0);
}

/// A writer that takes `room` bytes and then fails.
struct Failing {
    taken: Vec<u8>,
    room: usize,
    flushes: bool,
}

impl Write for Failing {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = bytes.len().min(self.room - self.taken.len());
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::StorageFull, "full"));
        }
        self.taken.extend_from_slice(&bytes[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.flushes {
            Ok(())
        } else {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "gone"))
        }
    }
}

#[test]
fn a_writer_that_fails_is_reported() {
    let book = bundled::book().unwrap();
    let sheet = Sheet::new(&book, 300.);
    let mut whole = Vec::new();
    export(&book, &sheet, &mut whole).unwrap();
    assert!(whole.starts_with(b"%PDF-") && whole.trim_ascii_end().ends_with(b"%%EOF"));
    let writer = |room, flushes| Failing {
        taken: Vec::new(),
        room,
        flushes,
    };
    let mut good = writer(usize::MAX, true);
    export(&book, &sheet, &mut good).unwrap();
    assert_eq!(good.taken, whole);
    for (room, flushes, kind) in [
        (0, true, io::ErrorKind::StorageFull),
        (whole.len() / 2, true, io::ErrorKind::StorageFull),
        (whole.len() - 1, true, io::ErrorKind::StorageFull),
        (usize::MAX, false, io::ErrorKind::BrokenPipe),
    ] {
        let mut out = writer(room, flushes);
        match export(&book, &sheet, &mut out) {
            Err(PdfError::Write(e)) => assert_eq!(e.kind(), kind),
            other => panic!("room {room}: {other:?}"),
        }
        assert_eq!(out.taken.len(), room.min(whole.len()));
    }
}

#[test]
fn what_is_missing_is_an_error_and_writes_nothing() {
    let book = bundled::book().unwrap();
    let refused = |draw: &dyn Fn(&mut PdfDocument<'_>)| {
        let mut out = Vec::new();
        let error = PdfDocument::write_to(&mut out, |pdf| draw(pdf)).unwrap_err();
        assert!(out.is_empty(), "{error}");
        error
    };
    let paint = |draw: &dyn Fn(&mut dyn Painter)| match refused(&|pdf| {
        draw(&mut pdf.page(100., 100.).painter(&book))
    }) {
        PdfError::Paint(errors) => errors,
        other => panic!("{other:?}"),
    };
    let glyph = Glyph {
        id: 36,
        baseline: Point(10., 50.),
    };
    let none = FontId(99);
    assert_eq!(
        paint(&|p| p.glyphs(none, 12., &[glyph], INK)),
        [PaintError::UnknownFont(none)]
    );
    // An image that the SDK did not make.
    let image = Image::new(1, 1, 1., ());
    let one = Rect(0., 0., 1., 1.);
    assert_eq!(
        paint(&|p| p.draw_image(&image, one, one, 1.)),
        [PaintError::ForeignImage]
    );
    for (w, h) in [
        (0., 100.),
        (100., -1.),
        (f64::NAN, 100.),
        (100., f64::INFINITY),
    ] {
        match refused(&|pdf| drop(pdf.page(w, h))) {
            PdfError::Paint(e) => assert_eq!(e, [PaintError::NonFinite("page size")]),
            other => panic!("{w} x {h}: {other:?}"),
        }
    }
    assert!(matches!(refused(&|_| {}), PdfError::NoPages));
}
