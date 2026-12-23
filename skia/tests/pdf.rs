//! SkPDF surface: write a PDF, then reopen it with poppler and check pages,
//! embedded fonts, extracted text and rasterised content.
//!
//! Needs poppler-utils (`pdfinfo`, `pdffonts`, `pdftoppm`, `pdftotext`) on
//! PATH. Missing tools fail the test; set `STAVRO_ALLOW_NO_POPPLER=1` to run
//! only the structural checks on a machine without poppler.
#![forbid(unsafe_code)]
mod common;

use common::*;
use stavro_graphics::{Painter, Point, Transform, View};
use stavro_graphics_demo::{ChartView, PRINT_SHEET_POINTS};
use stavro_graphics_skia::{fonts::bundled, PdfDocument};
use std::path::Path;
use std::process::Command;

fn tool(name: &str, args: &[&str]) -> Option<Vec<u8>> {
    match Command::new(name).args(args).output() {
        Ok(out) => {
            assert!(
                out.status.success(),
                "{name} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            Some(out.stdout)
        }
        Err(e) if std::env::var_os("STAVRO_ALLOW_NO_POPPLER").is_some() => {
            eprintln!("SKIPPED poppler check, {name} unavailable: {e}");
            None
        }
        Err(e) => panic!(
            "{name} not runnable ({e}); install poppler-utils or set STAVRO_ALLOW_NO_POPPLER=1"
        ),
    }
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

/// Extracted text without layout: poppler adds bidi controls and line ends.
fn squeeze(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(*c, '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect()
}

#[test]
fn extracted_text_is_the_source_text() {
    use stavro_graphics::{Direction, TextMeasure, TextSpan, TextStyle};
    let b = book();
    // One page each: ligatures, shaped scripts, marks and a wrapped line
    // whose break falls after a ligature.
    let cases = [
        (
            "Coffee on the kitchen floor, an official affluent flight",
            1e4,
        ),
        ("off\nstaff fly", 1e4),
        ("Coffee office floor offline shuffle", 90.),
        ("한글 끝말잇기 가사", 1e4),
        ("e\u{301}t\u{65}\u{301}, cre\u{300}me", 1e4),
        ("कि क्षत्रिय हिन्दी", 1e4),
        ("👩\u{200d}👩\u{200d}👧\u{200d}👦 👍🏽", 1e4),
        ("שלום עולם", 400.),
        ("السلام عليكم لا إله", 400.),
    ];
    let mut bytes = Vec::new();
    let mut doc = PdfDocument::new(&mut bytes);
    for (text, width) in cases {
        let span = TextSpan {
            range: 0..text.len(),
            style: TextStyle {
                fonts: &bundled::ALL_SCRIPTS,
                size: 18.,
            },
            color: [0, 0, 0, 255],
        };
        let rtl = matches!(text.chars().next(), Some('\u{590}'..='\u{6ff}'));
        let base = if rtl { Direction::Rtl } else { Direction::Ltr };
        let para = b.paragraph(text, &[span], base, width).unwrap();
        let mut page = doc.page(612., 200.);
        let x = 40.;
        para.draw(&mut page.painter(&b), Point(x, 40.));
    }
    // The plain layout path carries its text too.
    {
        let style = TextStyle {
            fonts: &bundled::TEXT_FALLBACK,
            size: 18.,
        };
        let l = b.layout("Offscreen floor", style, 1e4).unwrap();
        let mut page = doc.page(612., 200.);
        for run in l.place(Point(40., 40.)) {
            run.draw(&mut page.painter(&b), [0, 0, 0, 255]);
        }
    }
    doc.finish().unwrap();
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("source-text.pdf");
    std::fs::write(&path, &bytes).unwrap();
    let Some(out) = tool("pdftotext", &["-enc", "UTF-8", path.to_str().unwrap(), "-"]) else {
        return;
    };
    let out = String::from_utf8(out).unwrap();
    let pages: Vec<&str> = out.split('\u{c}').collect();
    let sources = cases.iter().map(|c| c.0).chain(["Offscreen floor"]);
    let mut wrong = Vec::new();
    for (text, page) in sources.zip(&pages) {
        if squeeze(page) != squeeze(text) {
            wrong.push(format!("{text:?} extracted as {page:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
