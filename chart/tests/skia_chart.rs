//! The demo chart through the real Skia backend: shaping, nesting and the
//! PDF sheet. These use the chart, so they live with it; the backend's own
//! tests are in skia/tests.
#![forbid(unsafe_code)]
#[path = "../../skia/tests/common/mod.rs"]
mod common;

use common::*;
use stavro_application::{dispatch, Event, Reply, View};
use stavro_graphics::{Glyph, Painter, Point, Rect, Rgba, TextMeasure, TextStyle, Transform};
use stavro_graphics_chart::{ChartView, PRINT_SHEET_POINTS};
use stavro_graphics_skia::{fonts::bundled, PdfDocument, RasterSurface};
use std::path::Path;
use std::time::Duration;

const TEXT: TextStyle<'static> = TextStyle {
    fonts: &bundled::TEXT_FALLBACK,
    size: 19.,
};

#[test]
fn chart_view_with_real_shaping_anchors_chords_to_their_letters() {
    let b = book();
    let chart = ChartView::new(&bundled::TEXT_FALLBACK, &b).unwrap();
    let lyric = b
        .layout("We lift our voices together", TEXT, f64::INFINITY)
        .unwrap();
    let line = &lyric.lines[0];
    let mut s = stavro_graphics::recording::Surface::default();
    chart.render(&mut s.painter());
    let runs: Vec<&Vec<Glyph>> = s
        .ops
        .iter()
        .filter_map(|op| match op {
            stavro_graphics::recording::Op::Text(f, _, g, _) => {
                assert_eq!(*f, bundled::TEXT);
                Some(g)
            }
            _ => None,
        })
        .collect();
    let [run] = runs.as_slice() else {
        panic!("one merged run expected")
    };
    // G over W (byte 0) and C over v (byte 12): same x, chords at y = 88.
    assert_eq!(run[0].baseline, Point(48. + line.x_at(0), 88.));
    assert_eq!(run[1].baseline, Point(48. + line.x_at(12), 88.));
    let word = chart.word_bounds();
    assert_eq!(word.0, run[1].baseline.0);
    assert_eq!(word.0 + word.2, 48. + line.x_at(18));
    assert_eq!((word.1, word.3), (108., 32.));
    // Proportional: not the monospace fixture.
    assert_ne!(word, Rect(192., 108., 72., 32.));
    // The real word region is the hit region.
    let mut chart = chart;
    let centre = chart.transform().to_view(Point(word.0 + word.2 / 2., 124.));
    assert!(dispatch(&mut chart, Event::Click(centre), Duration::ZERO).handled);
    let left_out = chart.transform().to_view(Point(word.0 - 0.01, 124.));
    assert_eq!(
        dispatch(&mut chart, Event::Click(left_out), Duration::ZERO),
        Reply::default()
    );
}

const PARENT: Transform = Transform {
    offset: Point(10., 20.),
    scale: 2.,
};
const PORT: Rect = Rect(0., 0., 320., 200.);
const MARK: Rgba = [200, 20, 60, 255];
const RULE: Rgba = [147, 124, 92, 255];
const PAGE: Rgba = [255, 253, 248, 255];
const BACKDROP: Rgba = [128, 128, 128, 255];

struct Panel(ChartView);
impl View for Panel {
    fn render(&self, p: &mut dyn Painter) {
        p.save();
        p.transform(PARENT);
        p.clip(PORT);
        self.0.render(p);
        p.fill(Rect(319., 0., 10., 10.), MARK);
        p.restore();
    }
}

#[test]
fn nested_transform_and_clip_fixture_renders_with_skia() {
    let b = book();
    let mut chart = ChartView::new(&bundled::TEXT_FALLBACK, &b).unwrap();
    dispatch(&mut chart, Event::Key("Z"), Duration::ZERO);
    let panel = Panel(chart);
    let mut surface = RasterSurface::new(700, 450, 1.).unwrap();
    surface.clear(BACKDROP);
    panel.render(&mut surface.painter(&b));
    assert_eq!(surface.take_errors(), vec![]);
    std::fs::write(
        out_dir().join("nested-fixture.png"),
        surface.encode_png().unwrap(),
    )
    .unwrap();
    let px = surface.pixels();
    // Rule at y = 188 from x = 178 (child clip) to x = 650 (parent clip, excluded).
    assert_eq!(px.get(177, 188), PAGE);
    assert_eq!(px.get(178, 188), RULE);
    assert_eq!(px.get(400, 188), RULE);
    assert_eq!(px.get(649, 188), RULE);
    assert_eq!(px.get(650, 188), BACKDROP);
    // Above and below the 2.5-pixel stroke the page shows through the child.
    assert_eq!(px.get(400, 184), PAGE);
    assert_eq!(px.get(400, 192), PAGE);
    // After the child returns, the parent's clip still holds at x = 650.
    assert_eq!(px.get(649, 30), MARK);
    assert_eq!(px.get(650, 30), BACKDROP);
}

/// Binary PPM (P6) from pdftoppm.
struct Ppm {
    w: usize,
    h: usize,
    data: Vec<u8>,
}

impl Ppm {
    fn parse(bytes: &[u8]) -> Ppm {
        let mut fields = Vec::new();
        let mut i = 0;
        while fields.len() < 4 {
            while bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let start = i;
            while !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            fields.push(std::str::from_utf8(&bytes[start..i]).unwrap().to_owned());
        }
        assert_eq!(fields[0], "P6");
        let (w, h) = (fields[1].parse().unwrap(), fields[2].parse().unwrap());
        Ppm {
            w,
            h,
            data: bytes[i + 1..].to_vec(),
        }
    }
    fn get(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }
    fn count(
        &self,
        (x0, y0, x1, y1): (f64, f64, f64, f64),
        pred: impl Fn([u8; 3]) -> bool,
    ) -> usize {
        let mut n = 0;
        for y in y0 as usize..(y1 as usize).min(self.h) {
            for x in x0 as usize..(x1 as usize).min(self.w) {
                n += pred(self.get(x, y)) as usize;
            }
        }
        n
    }
}

fn dark(p: [u8; 3]) -> bool {
    p.iter().map(|&c| c as u32).sum::<u32>() < 300
}

fn highlight(p: [u8; 3]) -> bool {
    p[0] > 235 && (200..235).contains(&p[1]) && (150..195).contains(&p[2])
}

#[test]
fn pdf_is_written_reopened_and_shows_the_same_view_with_embedded_fonts() {
    let b = book();
    let (pw, ph) = (
        f64::from(PRINT_SHEET_POINTS.0),
        f64::from(PRINT_SHEET_POINTS.1),
    );
    let mut bytes = Vec::new();
    let mut doc = PdfDocument::new(&mut bytes);
    {
        let mut page = doc.page(pw, ph);
        let chart = ChartView::new(&bundled::TEXT_FALLBACK, &b).unwrap();
        chart.render_print_sheet(&mut page.painter(&b));
    }
    {
        let mut page = doc.page(pw, ph);
        let mut p = page.painter(&b);
        p.save();
        p.transform(Transform {
            offset: Point(96., 114.),
            scale: 1.,
        });
        LanguageAndMusic::new(&b).render(&mut p);
        p.restore();
    }
    doc.finish().expect("no paint errors");
    assert!(bytes.starts_with(b"%PDF-"));
    assert!(bytes.windows(5).any(|w| w == b"%%EOF"));
    let path = out_dir().join("backend-test.pdf");
    std::fs::write(&path, &bytes).unwrap();
    let path = path.to_str().unwrap();

    let Some(info) = tool("pdfinfo", &[path]) else {
        return;
    };
    let info = String::from_utf8(info).unwrap();
    let field = |k: &str| {
        info.lines()
            .find_map(|l| l.strip_prefix(k))
            .map(str::trim)
            .unwrap_or_default()
    };
    assert_eq!(field("Pages:"), "2", "{info}");
    assert_eq!(field("Page size:"), "612 x 792 pts (letter)", "{info}");

    let fonts = String::from_utf8(tool("pdffonts", &[path]).unwrap()).unwrap();
    for family in ["NotoSans-Regular", "NotoSansKR-Regular", "Bravura"] {
        let row = fonts
            .lines()
            .find(|l| l.contains(&format!("+{family} ")) || l.contains(&format!("+{family}\t")))
            .unwrap_or_else(|| panic!("{family} missing from\n{fonts}"));
        // Columns: name type encoding emb sub uni object ID. Embedded and subset.
        let cols: Vec<&str> = row.split_whitespace().collect();
        let n = cols.len();
        assert_eq!((cols[n - 5], cols[n - 4]), ("yes", "yes"), "{row}");
    }

    let text1 =
        String::from_utf8(tool("pdftotext", &["-f", "1", "-l", "1", path, "-"]).unwrap()).unwrap();
    assert_eq!(
        text1.matches("We lift our voices together").count(),
        2,
        "{text1}"
    );
    let text2 =
        String::from_utf8(tool("pdftotext", &["-f", "2", "-l", "2", path, "-"]).unwrap()).unwrap();
    assert!(text2.contains(SPANISH), "{text2}");
    assert!(text2.contains(KOREAN), "{text2}");

    let dir = out_dir();
    let prefix = dir.join("backend-test");
    tool("pdftoppm", &["-r", "72", path, prefix.to_str().unwrap()]).unwrap();
    let page = |n: u32| {
        Ppm::parse(&std::fs::read(Path::new(&format!("{}-{n}.ppm", prefix.display()))).unwrap())
    };
    let p1 = page(1);
    assert_eq!((p1.w, p1.h), (612, 792));
    let upper = (96., 114., 516., 314.);
    let lower = (43.5, 428., 568.5, 678.);
    assert!(p1.count(upper, dark) > 500, "upper sample has ink");
    assert!(p1.count(lower, dark) > 800, "lower sample has ink");
    assert_eq!(
        p1.count((0., 0., 612., 110.), dark),
        0,
        "nothing above the upper sample"
    );
    assert_eq!(
        p1.count((0., 682., 612., 792.), dark),
        0,
        "nothing below the lower sample"
    );
    assert_eq!(p1.count(upper, highlight), 0, "upper sample unselected");
    assert!(p1.count(lower, highlight) > 500, "lower sample selected");
    // Clipped rule: upper sample rule at y = 114 + 48 between x = 96+48 and 96+372.
    let rule = |x: f64| {
        let p = p1.get(x as usize, 162);
        p[0] < 230
    };
    assert!(!rule(96. + 40.) && rule(96. + 50.) && rule(96. + 370.) && !rule(96. + 380.));

    let p2 = page(2);
    // Staff of the language/music sample, five lines at 114 + 152..184.
    let staff_rows = (266..=300)
        .filter(|&y| p2.get(300, y) != [255, 255, 255] && p2.get(300, y)[0] < 200)
        .count();
    assert!(staff_rows >= 5, "{staff_rows}");
    assert!(
        dark(p2.get((96. + 144. + 0.59 * 8.) as usize, 114 + 180)),
        "filled notehead in PDF"
    );
    assert!(
        !dark(p2.get((96. + 264. + 0.59 * 8.) as usize, 114 + 156)),
        "hollow half notehead in PDF"
    );
}
