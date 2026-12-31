//! The font list, style resolution and glyph metrics of a [FontBook], against
//! the font files' own tables.
#![forbid(unsafe_code)]
mod common;

use common::book;
use stavro_graphics::{FontId, Rect, TextMeasure};
use stavro_graphics_skia::{fonts::bundled, FontBook, FontError, FontSlant, FontStyle};

/// Big-endian reads from one table of a TrueType or OpenType file.
struct Table<'a>(&'a [u8]);

impl<'a> Table<'a> {
    fn of(file: &'a [u8], tag: &[u8; 4]) -> Self {
        let f = Table(file);
        let at = (0..f.u16(4))
            .map(|i| 12 + 16 * i)
            .find(|r| &file[*r..r + 4] == tag)
            .unwrap_or_else(|| panic!("no table {tag:?}"));
        let (start, len) = (f.u32(at + 8), f.u32(at + 12));
        Table(&file[start..start + len])
    }
    fn u16(&self, at: usize) -> usize {
        usize::from(u16::from_be_bytes([self.0[at], self.0[at + 1]]))
    }
    fn i16(&self, at: usize) -> f64 {
        f64::from(i16::from_be_bytes([self.0[at], self.0[at + 1]]))
    }
    fn u32(&self, at: usize) -> usize {
        self.u16(at) << 16 | self.u16(at + 2)
    }
}

/// Compare every glyph; `outlines` when the file has a `glyf` table.
fn compare(font: FontId, file: &[u8], outlines: bool) {
    let book = book();
    let (head, hhea, hmtx) = (
        Table::of(file, b"head"),
        Table::of(file, b"hhea"),
        Table::of(file, b"hmtx"),
    );
    let upem = head.u16(18) as f64;
    let wide = hhea.u16(34);
    let mut inked = 0;
    for id in 1..book.glyph_count(font).unwrap() {
        let m = book
            .glyph_metrics(font, upem, id as u16)
            .unwrap_or_else(|| panic!("{font:?} glyph {id}"));
        let advance = hmtx.u16(4 * id.min(wide - 1)) as f64;
        assert_eq!(m.advance, advance, "{font:?} glyph {id}");
        // Half the size, half the numbers.
        let half = book.glyph_metrics(font, upem / 2., id as u16).unwrap();
        assert_eq!(half.advance, advance / 2.);
        if !outlines {
            continue;
        }
        let (loca, glyf) = (Table::of(file, b"loca"), Table::of(file, b"glyf"));
        let at = |i: usize| match head.u16(50) {
            0 => 2 * loca.u16(2 * i),
            _ => loca.u32(4 * i),
        };
        if at(id) == at(id + 1) {
            assert_eq!(m.ink, None, "{font:?} glyph {id} is blank");
            assert_eq!((m.left_bearing(), m.right_bearing()), (None, None));
            continue;
        }
        inked += 1;
        let [x0, y0, x1, y1] = [2, 4, 6, 8].map(|o| glyf.i16(at(id) + o));
        let ink = m.ink.unwrap_or_else(|| panic!("{font:?} glyph {id}"));
        let Rect(x, y, w, h) = ink;
        for (got, want) in [(x, x0), (x + w, x1), (-y, y1), (-(y + h), y0)] {
            // The file's box holds the points of the curves; the outline
            // itself can stay a little inside it. 1000 units are one em.
            assert!(
                (got - want).abs() <= 15.,
                "{font:?} glyph {id}: {ink:?} for {x0} {y0} {x1} {y1}"
            );
        }
        assert!(
            x >= x0 - 0.5 && x + w <= x1 + 0.5 && -y <= y1 + 0.5 && -(y + h) >= y0 - 0.5,
            "{font:?} glyph {id}: {ink:?} reaches out of {x0} {y0} {x1} {y1}"
        );
        assert_eq!(m.left_bearing(), Some(x));
        assert_eq!(m.right_bearing(), Some(advance - (x + w)));
    }
    assert!(inked > 50 || !outlines, "{font:?}: {inked}");
}

#[test]
fn glyph_metrics_are_the_fonts_own() {
    for (font, file) in [
        (bundled::TEXT, bundled::NOTO_SANS),
        (bundled::KOREAN, bundled::NOTO_SANS_KR),
        (bundled::ITALIC, bundled::NOTO_SANS_ITALIC),
        (bundled::HEBREW, bundled::NOTO_SANS_HEBREW),
        (bundled::ARABIC, bundled::NOTO_SANS_ARABIC),
        (bundled::DEVANAGARI, bundled::NOTO_SANS_DEVANAGARI),
    ] {
        compare(font, file, true);
    }
    compare(bundled::MUSIC, bundled::BRAVURA, false);
}

#[test]
fn glyphs_and_sizes_that_do_not_exist_have_no_metrics() {
    let b = book();
    let count = b.glyph_count(bundled::TEXT).unwrap() as u16;
    assert!(b.glyph_metrics(bundled::TEXT, 12., 1).is_some());
    for (font, size, id) in [
        (bundled::TEXT, 12., 0),
        (bundled::TEXT, 12., count),
        (bundled::TEXT, 0., 1),
        (bundled::TEXT, f64::NAN, 1),
        (FontId(99), 12., 1),
    ] {
        assert_eq!(
            b.glyph_metrics(font, size, id),
            None,
            "{font:?} {size} {id}"
        );
    }
}

#[test]
fn families_and_styles_resolve_like_css() {
    let b = book();
    let families = b.families();
    assert_eq!(families.len(), 8, "{families:?}");
    assert_eq!(families[0], "Noto Sans");
    assert_eq!(b.faces().len(), 10);
    assert_eq!(b.faces()[3].style, FontStyle::BOLD);
    assert_eq!(b.faces()[4].style, FontStyle::ITALIC);

    let pick = |family: &str, style| b.resolve(family, style).map(|m| (m.font, m.is_exact()));
    let at = FontStyle::new;
    use FontSlant::*;
    for (style, want) in [
        (FontStyle::REGULAR, (bundled::TEXT, true)),
        (FontStyle::BOLD, (bundled::BOLD, true)),
        (FontStyle::ITALIC, (bundled::ITALIC, true)),
        (at(500, Upright), (bundled::TEXT, false)),
        (at(600, Upright), (bundled::BOLD, false)),
        (at(300, Upright), (bundled::TEXT, false)),
        // The slant decides before the weight.
        (at(700, Italic), (bundled::ITALIC, false)),
        (at(400, Oblique), (bundled::ITALIC, false)),
    ] {
        assert_eq!(pick("noto sans", style), Some(want), "{style:?}");
    }
    let m = b.resolve(&families[1], FontStyle::BOLD).unwrap();
    assert_eq!((m.font, m.used), (bundled::KOREAN, FontStyle::REGULAR));
    assert_eq!(b.resolve("Helvetica", FontStyle::REGULAR), None);
}

#[test]
fn the_identity_is_the_bytes_and_their_order() {
    let id = |faces: &[(&str, &[u8])]| FontBook::from_bytes(faces.iter().copied()).unwrap().id();
    let (a, b) = (bundled::NOTO_SANS, bundled::NOTO_SERIF);
    let one = id(&[("a", a), ("b", b)]);
    assert_eq!(one, id(&[("other", a), ("labels", b)]));
    assert_ne!(one, id(&[("b", b), ("a", a)]));
    assert_ne!(one, id(&[("a", a)]));
    let mut changed = b.to_vec();
    *changed.last_mut().unwrap() ^= 1;
    assert_ne!(one, id(&[("a", a), ("b", &changed)]));
    assert_eq!(
        FontBook::from_bytes([("bad", &b"no font"[..])]).err(),
        Some(FontError::Unreadable {
            label: "bad".into()
        })
    );
}

#[test]
fn music_anchors_are_the_published_ones() {
    assert_eq!(
        bundled::glyph_anchors("noteheadBlack")
            .into_iter()
            .filter(|(name, _)| name.starts_with("stem"))
            .collect::<Vec<_>>(),
        [("stemDownNW", [0., -0.168]), ("stemUpSE", [1.18, 0.168])]
    );
    assert_eq!(
        bundled::glyph_anchors("accidental1CommaSharp"),
        [
            ("cutOutNW", [0.896, 1.512]),
            ("cutOutSE", [1.088, 0.888]),
            ("cutOutSW", [0.112, -0.928])
        ]
    );
    // A glyph with a box but no anchors, and no glyph at all.
    assert_eq!(bundled::glyph_anchors("gClef"), []);
    assert_eq!(bundled::glyph_anchors("nothing"), []);
}
