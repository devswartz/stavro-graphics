//! The font-manager risk, isolated so CI can run it FIRST on each OS:
//! `cargo test -p stavro-graphics-skia --test fontmgr`.
//!
//! `FontBook` asks Skia for an empty custom font manager (FreeType, no
//! system fonts). Skia only builds that on FreeType platforms (Linux). On
//! macOS, iOS and Windows `FontMgr::custom_empty()` is `None`, and
//! `FontBook` falls back to the platform manager (CoreText on Apple,
//! DirectWrite on Windows) **only to parse the bundled bytes**. These tests
//! prove, on whichever platform runs them, that this path:
//! - parses all three bundled faces with their real family names,
//! - resolves the fixture's Latin, Spanish, Korean and SMuFL text to
//!   bundled faces only (no system fallback leaks in through CoreText),
//! - still reports text outside the bundled faces as an error,
//! - draws real pixels through a raster surface.
#![forbid(unsafe_code)]

use stavro_graphics::{FontId, Point, TextError, TextMeasure, TextStyle};
use stavro_graphics_skia::skia_safe::FontMgr;
use stavro_graphics_skia::{fonts::bundled, RasterSurface};

const TEXT: TextStyle<'static> = TextStyle {
    fonts: &bundled::TEXT_FALLBACK,
    size: 16.,
};

#[test]
fn fontmgr_path_matches_the_platform() {
    let custom = FontMgr::custom_empty();
    let freetype = cfg!(any(target_os = "linux", target_os = "android"));
    assert_eq!(
        custom.is_some(),
        freetype,
        "custom_empty() availability changed on this platform; review FontBook::from_bytes"
    );
    if !freetype {
        // The platform manager the fallback uses must exist and parse bytes.
        let mgr = FontMgr::default();
        let face = mgr
            .new_from_data(
                stavro_graphics_skia::skia_safe::Data::new_copy(bundled::BRAVURA),
                None,
            )
            .expect("the platform FontMgr parses bundled Bravura bytes");
        assert_eq!(face.family_name(), "Bravura");
    }
    eprintln!(
        "fontmgr: {} on {}",
        if freetype {
            "custom empty (FreeType)"
        } else {
            "platform manager, parse-only"
        },
        std::env::consts::OS
    );
}

#[test]
fn fontmgr_bundled_faces_parse_with_their_family_names() {
    let b = bundled::book().expect("bundled fonts load through this platform's FontMgr");
    let got: Vec<_> = [bundled::TEXT, bundled::KOREAN, bundled::MUSIC]
        .into_iter()
        .map(|id| (b.family_name(id).unwrap(), b.glyph_count(id).unwrap() > 10))
        .collect();
    assert_eq!(
        got,
        [
            ("Noto Sans".to_owned(), true),
            ("Noto Sans KR".to_owned(), true),
            ("Bravura".to_owned(), true)
        ]
    );
}

#[test]
fn fontmgr_resolves_only_bundled_faces_and_never_system_fallback() {
    let b = bundled::book().unwrap();
    for (text, expect) in [
        ("We lift our voices", vec![bundled::TEXT]),
        ("Cantaré con júbilo, Señor", vec![bundled::TEXT]),
        ("주님의 사랑", vec![bundled::KOREAN]),
    ] {
        let l = b.layout(text, TEXT, f64::INFINITY).unwrap();
        // Spaces between Hangul can come from the Latin face; ignore runs
        // that are only spaces.
        let fonts: Vec<FontId> = l.lines[0]
            .runs
            .iter()
            .filter(|r| r.glyphs.iter().any(|g| !text[g.cluster..].starts_with(' ')))
            .map(|r| r.font)
            .fold(Vec::new(), |mut v, f| {
                if v.last() != Some(&f) {
                    v.push(f)
                }
                v
            });
        assert_eq!(fonts, expect, "{text}");
        assert!(l.lines[0]
            .runs
            .iter()
            .flat_map(|r| &r.glyphs)
            .all(|g| g.id != 0));
    }
    let music = TextStyle {
        fonts: &[bundled::MUSIC],
        size: 28.,
    };
    for ch in ['\u{E0A4}', '\u{E0A3}'] {
        let l = b.layout(&ch.to_string(), music, f64::INFINITY).unwrap();
        assert_eq!(l.lines[0].runs[0].font, bundled::MUSIC);
        assert_ne!(l.lines[0].runs[0].glyphs[0].id, 0);
    }
    // Cyrillic and Thai exist in every macOS system font set; they must
    // still be errors here, not silently drawn from a system face.
    for (text, ch, byte) in [("Señor Ж", 'Ж', 7), ("ok ไ", 'ไ', 3)] {
        assert_eq!(
            b.layout(text, TEXT, f64::INFINITY).err(),
            Some(TextError::MissingGlyph { ch, byte }),
            "{text}"
        );
    }
}

#[test]
fn fontmgr_faces_draw_pixels() {
    let b = bundled::book().unwrap();
    let mut s = RasterSurface::new(200, 60, 2.).unwrap();
    s.clear([255, 255, 255, 255]);
    {
        let mut p = s.painter(&b);
        let l = b.layout("Señor 주님", TEXT, f64::INFINITY).unwrap();
        for run in l.place(Point(4., 20.)) {
            run.draw(&mut p, [0, 0, 0, 255]);
        }
    }
    assert!(s.take_errors().is_empty());
    let px = s.pixels();
    // Ten glyphs at 16 pt and 2x: well over 100 solidly dark pixels.
    let dark = px.data.chunks(4).filter(|p| p[0] < 128).count();
    assert!(dark > 100, "only {dark} dark pixels");
}
