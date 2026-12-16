//! Real-render tests: the Skia raster surface, SkParagraph shaping and the
//! bundled fonts. No window or GPU.
#![forbid(unsafe_code)]
mod common;

use common::*;
use sha2::{Digest, Sha256};
use stavro_graphics::{
    dispatch, Event, FontId, Glyph, Painter, Point, Rect, Reply, Rgba, TextError, TextMeasure,
    TextStyle, Transform, View,
};
use stavro_graphics_demo::ChartView;
use stavro_graphics_skia::{fonts::bundled, PaintError, RasterSurface};
use std::time::Duration;

const TEXT: TextStyle<'static> = TextStyle {
    fonts: &bundled::TEXT_FALLBACK,
    size: 19.,
};

#[test]
fn bundled_font_hashes_match_readme() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/fonts");
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    let embedded: [(&str, &[u8]); 11] = [
        ("bravura/Bravura.otf", bundled::BRAVURA),
        ("bravura/Bravura.json", bundled::BRAVURA_METADATA.as_bytes()),
        ("noto-sans/NotoSans-Regular-subset.ttf", bundled::NOTO_SANS),
        (
            "noto-sans-kr/NotoSansKR-Regular-subset.ttf",
            bundled::NOTO_SANS_KR,
        ),
        (
            "noto-sans/NotoSans-Bold-subset.ttf",
            bundled::NOTO_SANS_BOLD,
        ),
        (
            "noto-sans/NotoSans-Italic-subset.ttf",
            bundled::NOTO_SANS_ITALIC,
        ),
        (
            "noto-sans-hebrew/NotoSansHebrew-Regular-subset.ttf",
            bundled::NOTO_SANS_HEBREW,
        ),
        (
            "noto-sans-arabic/NotoSansArabic-Regular-subset.ttf",
            bundled::NOTO_SANS_ARABIC,
        ),
        (
            "noto-sans-devanagari/NotoSansDevanagari-Regular-subset.ttf",
            bundled::NOTO_SANS_DEVANAGARI,
        ),
        (
            "noto-emoji/NotoEmoji-Regular-subset.ttf",
            bundled::NOTO_EMOJI,
        ),
        (
            "noto-serif/NotoSerif-Regular-subset.ttf",
            bundled::NOTO_SERIF,
        ),
    ];
    for ((path, bytes), (hpath, hash)) in embedded.iter().zip(bundled::HASHES) {
        assert_eq!(*path, hpath);
        let got = format!("{:x}", Sha256::digest(bytes));
        assert_eq!(got, hash, "{path} bytes changed");
        assert_eq!(
            format!(
                "{:x}",
                Sha256::digest(std::fs::read(root.join(path)).unwrap())
            ),
            hash
        );
        assert!(
            readme.contains(&format!("`{path}` | `{hash}`")),
            "README row for {path}"
        );
        let license = root.join(path).parent().unwrap().join("OFL.txt");
        assert!(std::fs::read_to_string(license)
            .unwrap()
            .contains("SIL Open Font License"));
    }
}

#[test]
fn bundled_faces_are_the_expected_families() {
    let b = book();
    assert_eq!(b.family_name(bundled::TEXT).as_deref(), Some("Noto Sans"));
    assert_eq!(
        b.family_name(bundled::HEBREW).as_deref(),
        Some("Noto Sans Hebrew")
    );
    assert_eq!(
        b.family_name(bundled::KOREAN).as_deref(),
        Some("Noto Sans KR")
    );
    assert_eq!(b.family_name(bundled::MUSIC).as_deref(), Some("Bravura"));
    assert_eq!(b.family_name(FontId(99)), None);
}

#[test]
fn shaping_applies_kerning_and_falls_back_only_within_bundled_faces() {
    let b = book();
    let w = |t: &str| b.layout(t, TEXT, f64::INFINITY).unwrap().width;
    // Noto Sans kerns A–V; the pair is narrower than its parts.
    assert!(
        w("AV") < w("A") + w("V") - 0.5,
        "AV={} A+V={}",
        w("AV"),
        w("A") + w("V")
    );
    assert!(w("To") < w("T") + w("o") - 0.5);

    // Spanish stays in Noto Sans; Hangul falls back to Noto Sans KR only.
    let es = b.layout(SPANISH, TEXT, f64::INFINITY).unwrap();
    assert_eq!(font_ids(&es.place(Point(0., 0.))), vec![bundled::TEXT]);
    let mixed = b.layout("Señor 주님", TEXT, f64::INFINITY).unwrap();
    let runs = &mixed.lines[0].runs;
    assert_eq!(runs.first().unwrap().font, bundled::TEXT);
    assert_eq!(runs.last().unwrap().font, bundled::KOREAN);
    // Accented letters are their own glyphs, not the base letter.
    let ids = |t: &str| -> Vec<u16> {
        b.layout(t, TEXT, f64::INFINITY).unwrap().lines[0].runs[0]
            .glyphs
            .iter()
            .map(|g| g.id)
            .collect()
    };
    assert_ne!(ids("é"), ids("e"));
    assert_ne!(ids("ñ"), ids("n"));
    // Korean alone: every syllable in the KR face, clusters on syllable starts.
    let ko = b.layout(KOREAN, TEXT, f64::INFINITY).unwrap();
    let glyphs: Vec<_> = ko.lines[0]
        .runs
        .iter()
        .flat_map(|r| r.glyphs.iter().map(move |g| (r.font, g)))
        .collect();
    assert!(glyphs
        .iter()
        .filter(|(_, g)| KOREAN[g.cluster..].starts_with(|c: char| c != ' '))
        .all(|(f, _)| *f == bundled::KOREAN));
    assert_eq!(glyphs.len(), KOREAN.chars().count());

    // No system fallback: text outside the bundled faces is an error.
    assert_eq!(
        b.layout("Señor Ж", TEXT, f64::INFINITY).err(),
        Some(TextError::MissingGlyph { ch: 'Ж', byte: 7 })
    );
    assert_eq!(
        b.layout(
            "x",
            TextStyle {
                fonts: &[bundled::MUSIC],
                size: 19.
            },
            f64::INFINITY
        )
        .err(),
        Some(TextError::MissingGlyph { ch: 'x', byte: 0 })
    );
    assert_eq!(
        b.layout(
            "x",
            TextStyle {
                fonts: &[FontId(99)],
                size: 19.
            },
            f64::INFINITY
        )
        .err(),
        Some(TextError::UnknownFont(FontId(99)))
    );
    assert_eq!(
        b.layout("x", TextStyle { size: 0., ..TEXT }, 10.).err(),
        Some(TextError::InvalidStyle)
    );
}

#[test]
fn smufl_noteheads_resolve_to_distinct_bravura_glyphs() {
    let b = book();
    let music = TextStyle {
        fonts: &[bundled::MUSIC],
        size: 32.,
    };
    let id = |c: &str| b.layout(c, music, f64::INFINITY).unwrap().lines[0].runs[0].glyphs[0].id;
    let (black, half) = (id("\u{E0A4}"), id("\u{E0A3}"));
    assert!(black != 0 && half != 0 && black != half);
    // Width matches Bravura.json bBoxNE.x = 1.18 staff spaces (8 units at size 32).
    let w = b.layout("\u{E0A4}", music, f64::INFINITY).unwrap().width;
    assert!((w - 1.18 * 8.).abs() < 0.05, "{w}");
}

#[test]
fn line_wrapping_comes_from_the_paragraph_layout() {
    let b = book();
    let text = "Cantaré con júbilo y con amor, cantaré al Señor de mi corazón";
    let layout = b.layout(text, TEXT, 180.).unwrap();
    assert!(
        layout.lines.len() >= 3,
        "{:?}",
        layout
            .lines
            .iter()
            .map(|l| &text[l.range.clone()])
            .collect::<Vec<_>>()
    );
    let mut next = 0;
    let mut prev_baseline = f64::MIN;
    for line in &layout.lines {
        assert_eq!(line.range.start, next, "lines tile the text");
        next = line.range.end;
        assert!(line.width <= 180., "{} > 180", line.width);
        assert!(line.baseline > prev_baseline);
        prev_baseline = line.baseline;
        if line.range.end < text.len() {
            assert!(
                text[line.range.clone()].ends_with(' '),
                "breaks fall at spaces: {:?}",
                &text[line.range.clone()]
            );
        }
    }
    assert_eq!(next, text.len());
    // A chord anchor on a wrapped syllable: "Se" of "Señor" sits on a later line.
    let byte = text.find("Señor").unwrap();
    let at = layout.caret(byte).unwrap();
    assert!(at.1 > layout.lines[0].baseline);
    let line = layout.line_at(byte).unwrap();
    assert_eq!(
        line.runs
            .iter()
            .flat_map(|r| &r.glyphs)
            .find(|g| g.cluster == byte)
            .unwrap()
            .x,
        at.0
    );
}

/// Known gap, recorded rather than patched with a custom breaker: SkParagraph
/// uses ICU's default line breaking, which allows a break between any two
/// Hangul syllables. Korean lyrics usually want word-level breaks
/// (CSS `word-break: keep-all`), which SkParagraph does not offer.
#[test]
fn korean_wraps_within_width_using_icu_syllable_breaks() {
    let b = book();
    let text = "주님의 사랑 노래해 주님의 사랑 노래해";
    let layout = b.layout(text, TEXT, 100.).unwrap();
    assert!(layout.lines.len() >= 2);
    let mut next = 0;
    for line in &layout.lines {
        assert_eq!(line.range.start, next);
        assert!(line.width <= 100.);
        assert!(text.is_char_boundary(line.range.end));
        next = line.range.end;
    }
    assert_eq!(next, text.len());
    let mid_word = layout.lines[..layout.lines.len() - 1]
        .iter()
        .any(|l| !text[l.range.clone()].ends_with(' '));
    assert!(
        mid_word,
        "if ICU starts keeping Korean words whole, update the gap note"
    );
}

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

#[test]
fn device_scale_multiplies_logical_geometry() {
    let b = book();
    let mut s = RasterSurface::new(100, 100, 2.).unwrap();
    s.clear([255; 4]);
    s.painter(&b).fill(Rect(10., 10., 5., 5.), [0, 0, 0, 255]);
    let px = s.pixels();
    assert_eq!(px.get(19, 25), [255; 4]);
    assert_eq!(px.get(20, 20), [0, 0, 0, 255]);
    assert_eq!(px.get(29, 29), [0, 0, 0, 255]);
    assert_eq!(px.get(30, 29), [255; 4]);
}

#[test]
fn spanish_korean_and_music_render_to_raster() {
    let b = book();
    let view = LanguageAndMusic::new(&b);
    for scale in [1., 2.] {
        let (w, h) = ((420. * scale) as u32, (200. * scale) as u32);
        let mut s = RasterSurface::new(w, h, scale).unwrap();
        s.clear([255; 4]);
        view.render(&mut s.painter(&b));
        assert_eq!(s.take_errors(), vec![]);
        std::fs::write(
            out_dir().join(format!("languages-music@{scale}x.png")),
            s.encode_png().unwrap(),
        )
        .unwrap();
        let px = s.pixels();
        let r = |x0: f64, y0: f64, x1: f64, y1: f64| {
            (
                (x0 * scale) as u32,
                (y0 * scale) as u32,
                (x1 * scale) as u32,
                (y1 * scale) as u32,
            )
        };
        let es = b.layout(SPANISH, TEXT, f64::INFINITY).unwrap().width;
        let ko = b.layout(KOREAN, TEXT, f64::INFINITY).unwrap().width;
        // Ink inside each line's box and nothing to the right of it.
        assert!(ink(&px, r(48., 50., 48. + es, 76.), PAGE) as f64 > 400. * scale * scale);
        assert_eq!(ink(&px, r(48. + es + 2., 50., 420., 76.), PAGE), 0);
        assert!(ink(&px, r(48., 100., 48. + ko, 126.), PAGE) as f64 > 300. * scale * scale);
        assert_eq!(ink(&px, r(48. + ko + 2., 100., 420., 126.), PAGE), 0);
        // Accent marks rise above the x-height: ink over "é" in "Cantaré"
        // between cap height and x-height where a bare "e" would have none.
        let line = &b.layout(SPANISH, TEXT, f64::INFINITY).unwrap().lines[0];
        let (ex0, ex1) = (48. + line.x_at(6), 48. + line.x_at(8)); // "é" is bytes 6..8
        assert!(
            ink(&px, r(ex0, 56., ex1, 60.), PAGE) > 0,
            "acute accent visible"
        );
        // Filled head is solid at its centre; open head is hollow.
        let dark = |x: f64, y: f64| px.get((x * scale) as u32, (y * scale) as u32)[0] < 100;
        assert!(dark(144. + 0.59 * 8., 180.), "black notehead filled");
        assert!(!dark(264. + 0.59 * 8., 156.), "half notehead hollow");
        assert!(dark(264. + 0.1 * 8., 156.), "half notehead outline");
        // Stems meet their heads: continuous ink from the head into the stem.
        assert!(
            dark(144. + 1.18 * 8. - 0.5, 180. - 0.168 * 8. - 1.),
            "up-stem joins head"
        );
        assert!(
            dark(264. + 0.5, 156. + 0.168 * 8. + 1.),
            "down-stem joins head"
        );
    }
}

#[test]
fn painter_reports_bad_fonts_glyphs_and_unbalanced_state() {
    let b = book();
    let mut s = RasterSurface::new(10, 10, 1.).unwrap();
    {
        let mut p = s.painter(&b);
        p.glyphs(
            FontId(42),
            10.,
            &[Glyph {
                id: 5,
                baseline: Point(0., 5.),
            }],
            INK,
        );
        p.glyphs(
            bundled::TEXT,
            10.,
            &[Glyph {
                id: 0,
                baseline: Point(0., 5.),
            }],
            INK,
        );
        p.glyphs(
            bundled::TEXT,
            10.,
            &[Glyph {
                id: 60000,
                baseline: Point(0., 5.),
            }],
            INK,
        );
        p.fill(Rect(f64::NAN, 0., 1., 1.), INK);
        p.restore();
        p.save();
    }
    assert_eq!(
        s.take_errors(),
        vec![
            PaintError::UnknownFont(FontId(42)),
            PaintError::InvalidGlyph {
                font: bundled::TEXT,
                id: 0
            },
            PaintError::InvalidGlyph {
                font: bundled::TEXT,
                id: 60000
            },
            PaintError::NonFinite("fill"),
            PaintError::UnbalancedRestore,
            PaintError::UnbalancedSave(1),
        ]
    );
    // The surface's own state survived the unbalanced pass.
    s.clear([255; 4]);
    s.painter(&b).fill(Rect(0., 0., 10., 10.), [0, 0, 0, 255]);
    assert_eq!(s.pixels().get(9, 9), [0, 0, 0, 255]);
    assert_eq!(s.take_errors(), vec![]);
}
