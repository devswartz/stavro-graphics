#![allow(dead_code)]
use stavro_graphics::{FontId, Painter, Point, Rect, Rgba, TextMeasure, TextStyle, View};
use stavro_graphics_skia::{fonts::bundled, FontBook, Pixels};
use std::path::PathBuf;

pub const INK: Rgba = [32, 39, 47, 255];

/// Where tests leave PNG/PDF files for a human to inspect.
pub fn out_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/test-output");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn book() -> FontBook {
    bundled::book().expect("bundled fonts load")
}

/// Pixels in `r` (pixel units) that differ from `bg` by more than a small tolerance.
pub fn ink(px: &Pixels, (x0, y0, x1, y1): (u32, u32, u32, u32), bg: Rgba) -> usize {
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

/// Multilingual lines written for this test (not quoted from any song).
pub const SPANISH: &str = "Cantaré con júbilo: ¡qué alegría, Señor!";
pub const KOREAN: &str = "주님의 사랑 노래해";

/// A test-only sample on one painter: two text lines, a five-line staff and
/// two Bravura noteheads with stems, switching faces between runs.
pub struct LanguageAndMusic {
    runs: Vec<stavro_graphics::PlacedRun>,
    heads: Vec<stavro_graphics::PlacedRun>,
}

pub const STAFF_TOP: f64 = 152.;
pub const SPACE: f64 = 8.;

impl LanguageAndMusic {
    pub fn new(m: &dyn TextMeasure) -> Self {
        let style = TextStyle {
            fonts: &bundled::TEXT_FALLBACK,
            size: 19.,
        };
        let mut runs = Vec::new();
        let spanish = m.layout(SPANISH, style, f64::INFINITY).unwrap();
        spanish.lines[0].place_into(Point(48., 70.), &mut runs);
        let korean = m.layout(KOREAN, style, f64::INFINITY).unwrap();
        korean.lines[0].place_into(Point(48., 120.), &mut runs);
        // SMuFL: the em is four staff spaces.
        let music = TextStyle {
            fonts: &[bundled::MUSIC],
            size: 4. * SPACE,
        };
        let mut heads = Vec::new();
        for (ch, at) in [
            ("\u{E0A4}", Point(144., 180.)),
            ("\u{E0A3}", Point(264., 156.)),
        ] {
            let l = m.layout(ch, music, f64::INFINITY).unwrap();
            l.lines[0].place_into(at, &mut heads);
        }
        Self { runs, heads }
    }
}

impl View for LanguageAndMusic {
    fn render(&self, p: &mut dyn Painter) {
        p.save();
        p.fill(Rect(0., 0., 420., 200.), [255, 253, 248, 255]);
        for r in &self.runs {
            r.draw(p, INK);
        }
        for i in 0..5 {
            let y = STAFF_TOP + SPACE * i as f64;
            p.line(Point(48., y), Point(372., y), 0.13 * SPACE, INK);
        }
        for r in &self.heads {
            r.draw(p, INK);
        }
        // Bravura stem anchors: noteheadBlack stemUpSE (1.18, 0.168),
        // noteheadHalf stemDownNW (0.0, -0.168), in staff spaces, y up.
        let stem = 0.12 * SPACE;
        let (ux, uy) = (144. + 1.18 * SPACE, 180. - 0.168 * SPACE);
        p.fill(Rect(ux - stem, uy - 3.5 * SPACE, stem, 3.5 * SPACE), INK);
        let (dx, dy) = (264., 156. + 0.168 * SPACE);
        p.fill(Rect(dx, dy, stem, 3.5 * SPACE), INK);
        p.restore();
    }
}

pub fn font_ids(runs: &[stavro_graphics::PlacedRun]) -> Vec<FontId> {
    runs.iter().map(|r| r.font).collect()
}

/// Run a poppler tool and return its output. A missing tool fails the test
/// unless `STAVRO_ALLOW_NO_POPPLER` is set.
pub fn tool(name: &str, args: &[&str]) -> Option<Vec<u8>> {
    match std::process::Command::new(name).args(args).output() {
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
