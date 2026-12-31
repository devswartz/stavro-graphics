//! Face registry. Every face comes from bytes the application bundles.

use skia_safe::textlayout::{FontCollection, TypefaceFontProvider};
use skia_safe::{Data, Font, FontHinting, FontMgr, Typeface};
use stavro_graphics::{FontId, FontSetId, GlyphId, GlyphMetrics, Rect};

/// Why a face could not be added to a [FontBook].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontError {
    /// The bytes did not parse as a font.
    Unreadable {
        /// The label the caller gave the face.
        label: String,
    },
}

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FontError::Unreadable { label } => write!(f, "font {label:?} could not be loaded"),
        }
    }
}

impl std::error::Error for FontError {}

/// The slant of a face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FontSlant {
    /// Not slanted.
    #[default]
    Upright,
    /// A cursive design of its own.
    Italic,
    /// The upright design, slanted.
    Oblique,
}

/// The style of a face, or the one that is wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontStyle {
    /// 1 through 1000: 400 is regular, 700 is bold.
    pub weight: u16,
    /// Its slant.
    pub slant: FontSlant,
}

impl FontStyle {
    /// Weight 400, upright.
    pub const REGULAR: Self = Self::new(400, FontSlant::Upright);
    /// Weight 700, upright.
    pub const BOLD: Self = Self::new(700, FontSlant::Upright);
    /// Weight 400, italic.
    pub const ITALIC: Self = Self::new(400, FontSlant::Italic);

    /// A style of this weight and slant.
    pub const fn new(weight: u16, slant: FontSlant) -> Self {
        Self { weight, slant }
    }

    /// How far `have` is from this style; the smallest wins. The slant
    /// decides first, then the weight, in the order CSS Fonts 4 searches.
    fn distance(self, have: FontStyle) -> (u8, u8, u16) {
        use FontSlant::{Italic, Oblique, Upright};
        let slant = match (self.slant, have.slant) {
            (a, b) if a == b => 0,
            (Upright, Oblique) | (Italic, Oblique) | (Oblique, Italic) => 1,
            _ => 2,
        };
        let (want, w) = (self.weight, have.weight);
        let first = match want {
            400..=500 if w >= want => u8::from(w > 500) * 2,
            400..=500 => 1,
            0..=399 => u8::from(w > want),
            _ => u8::from(w < want),
        };
        (slant, first, want.abs_diff(w))
    }
}

impl Default for FontStyle {
    fn default() -> Self {
        Self::REGULAR
    }
}

/// One face of a [FontBook].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceInfo {
    /// The id to draw and measure with.
    pub id: FontId,
    /// The label it was loaded with.
    pub label: String,
    /// The family name stored in the font.
    pub family: String,
    /// The weight and slant stored in the font.
    pub style: FontStyle,
}

/// The face [FontBook::resolve] chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontMatch {
    /// The chosen face.
    pub font: FontId,
    /// The style asked for.
    pub requested: FontStyle,
    /// The style of the face. No bold or slant is imitated: the text looks
    /// like this.
    pub used: FontStyle,
}

impl FontMatch {
    /// Whether the family has the style that was asked for.
    pub fn is_exact(&self) -> bool {
        self.requested == self.used
    }
}

// What a worker thread can hand back. A [FontBook] itself stays in its thread.
const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<FontError>();
    shared::<FaceInfo>();
    shared::<FontMatch>();
    shared::<FontStyle>();
    shared::<crate::PaintError>();
    shared::<crate::Pixels>();
};

/// A key of `bytes`, 8 at a time. Not cryptographic.
fn content_key(bytes: &[u8]) -> u64 {
    let mut state = bytes.len() as u128;
    let (words, rest) = bytes.as_chunks::<8>();
    for word in words {
        state = mix(state, u64::from_le_bytes(*word));
    }
    let mut word = [0; 8];
    word[..rest.len()].copy_from_slice(rest);
    state = mix(state, u64::from_le_bytes(word));
    (state ^ (state >> 64)) as u64
}

fn mix(state: u128, word: u64) -> u128 {
    // Odd, so no input is lost in the product.
    const K: u128 = 0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c835;
    let s = (state ^ u128::from(word)).wrapping_mul(K);
    s ^ (s >> 64)
}

/// The identity of faces with these keys, in this order.
fn set_id(keys: &[u64]) -> FontSetId {
    let s = keys.iter().fold(keys.len() as u128, |s, k| mix(s, *k));
    FontSetId::new((s ^ (s >> 64)) as u64)
}

#[derive(Clone)]
pub(crate) struct Face {
    pub(crate) typeface: Typeface,
    /// Private family name registered with SkParagraph so a request names
    /// exactly this face.
    pub(crate) alias: String,
    pub(crate) label: String,
}

/// Faces loaded from bundled bytes, addressed by [FontId] (index order).
/// Shared by text measurement and painting so both see the same glyph IDs.
///
/// A book belongs to the thread that made it. A worker thread makes its own
/// from the same bytes, in the same order; the layouts it measures can then be
/// drawn with the book of another thread, because both have the same
/// [FontBook::id].
#[derive(Clone)]
pub struct FontBook {
    pub(crate) faces: Vec<Face>,
    pub(crate) collection: FontCollection,
    id: FontSetId,
}

impl FontBook {
    /// Load faces from `(label, bytes)` pairs. The n-th face gets `FontId(n)`.
    pub fn from_bytes<'a>(
        faces: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    ) -> Result<Self, FontError> {
        Self::from_data(
            faces
                .into_iter()
                .map(|(l, b)| (l, Data::new_copy(b), content_key(b))),
        )
    }

    /// Load faces from `(label, bytes, content key)`.
    fn from_data<'a>(
        faces: impl IntoIterator<Item = (&'a str, Data, u64)>,
    ) -> Result<Self, FontError> {
        // A font manager with no system fonts where available (FreeType
        // builds); elsewhere the platform manager is used only to parse bytes.
        let mgr = FontMgr::custom_empty().unwrap_or_default();
        let mut provider = TypefaceFontProvider::new();
        let mut out = Vec::new();
        let mut keys = Vec::new();
        for (i, (label, data, key)) in faces.into_iter().enumerate() {
            let typeface = mgr
                .new_from_data(data, None)
                .ok_or_else(|| FontError::Unreadable {
                    label: label.to_owned(),
                })?;
            let alias = format!("stavro-face-{i}");
            provider.register_typeface(typeface.clone(), Some(alias.as_str()));
            keys.push(key);
            out.push(Face {
                typeface,
                alias,
                label: label.to_owned(),
            });
        }
        let mut collection = FontCollection::new();
        collection.set_asset_font_manager(Some(FontMgr::from(provider)));
        collection.disable_font_fallback();
        Ok(Self {
            faces: out,
            collection,
            id: set_id(&keys),
        })
    }

    pub(crate) fn face(&self, id: FontId) -> Option<&Face> {
        self.faces.get(id.0 as usize)
    }

    pub(crate) fn id_of(&self, typeface: &Typeface) -> Option<FontId> {
        let uid = typeface.unique_id();
        self.faces
            .iter()
            .position(|f| f.typeface.unique_id() == uid)
            .map(|i| FontId(i as u32))
    }

    /// The label a face was loaded with.
    pub fn label(&self, id: FontId) -> Option<&str> {
        self.face(id).map(|f| f.label.as_str())
    }

    /// The face's own family name, as stored in the font.
    pub fn family_name(&self, id: FontId) -> Option<String> {
        self.face(id).map(|f| f.typeface.family_name())
    }

    /// The identity of these faces: their bytes and order, not their labels.
    /// Every layout measured with this book carries it.
    pub fn id(&self) -> FontSetId {
        self.id
    }

    /// Every face, in the order of their ids.
    pub fn faces(&self) -> Vec<FaceInfo> {
        (0..self.faces.len() as u32)
            .filter_map(|i| {
                let face = self.face(FontId(i))?;
                Some(FaceInfo {
                    id: FontId(i),
                    label: face.label.clone(),
                    family: face.typeface.family_name(),
                    style: style_of(&face.typeface),
                })
            })
            .collect()
    }

    /// The family names, each once, in the order they were loaded.
    pub fn families(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for f in &self.faces {
            let name = f.typeface.family_name();
            if !out.contains(&name) {
                out.push(name);
            }
        }
        out
    }

    /// The face of `family` nearest to `style`: the slant decides first, then
    /// the weight, as in CSS. [FontMatch] says which style it really has.
    /// `None` when the book has no such family; another one is never used
    /// instead. Capitals (ASCII) do not matter; of two equal faces the
    /// first loaded wins, also when their widths differ.
    pub fn resolve(&self, family: &str, style: FontStyle) -> Option<FontMatch> {
        self.faces()
            .into_iter()
            .filter(|f| f.family.eq_ignore_ascii_case(family))
            .min_by_key(|f| style.distance(f.style))
            .map(|f| FontMatch {
                font: f.id,
                requested: style,
                used: f.style,
            })
    }

    /// See [stavro_graphics::TextMeasure::glyph_metrics].
    pub(crate) fn metrics_of(&self, font: FontId, size: f64, id: GlyphId) -> Option<GlyphMetrics> {
        let face = &self.face(font)?.typeface;
        if id == 0 || usize::from(id) >= face.count_glyphs() || !(size.is_finite() && size > 0.) {
            return None;
        }
        // One unit per font unit, so the numbers are the font's own.
        let upem = face.units_per_em().filter(|u| *u > 0)?;
        let mut f = Font::from_typeface(face.clone(), upem as f32);
        f.set_hinting(FontHinting::None);
        f.set_linear_metrics(true);
        f.set_subpixel(true);
        let (mut width, mut bounds) = ([0.], [skia_safe::Rect::default()]);
        f.get_widths_bounds(&[id], Some(&mut width), Some(&mut bounds), None);
        // The bounds above are rounded out; the outline is exact. A face
        // without outlines (bitmaps) has only those.
        let ink = f.get_path(id).map_or(bounds[0], |p| {
            if p.is_empty() {
                skia_safe::Rect::default()
            } else {
                p.compute_tight_bounds()
            }
        });
        let k = size / f64::from(upem);
        let unit = |v: f32| f64::from(v) * k;
        Some(GlyphMetrics {
            advance: f64::from(width[0]).round() * k,
            ink: (!ink.is_empty()).then(|| {
                Rect(
                    unit(ink.left),
                    unit(ink.top),
                    unit(ink.width()),
                    unit(ink.height()),
                )
            }),
        })
    }

    /// Number of glyphs in the face.
    pub fn glyph_count(&self, id: FontId) -> Option<usize> {
        self.face(id).map(|f| f.typeface.count_glyphs())
    }
}

/// Weight and slant as the font's `OS/2` table has them, so that every system
/// gives the same answer; without that table, what the system says.
fn style_of(face: &Typeface) -> FontStyle {
    let table = face.copy_table_data(u32::from_be_bytes(*b"OS/2"));
    let u16_at = |at: usize| {
        let b = table.as_ref()?.as_bytes().get(at..at + 2)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    };
    // usWeightClass and fsSelection.
    if let (Some(weight), Some(selection)) = (u16_at(4), u16_at(62)) {
        let slant = if selection & (1 << 9) != 0 {
            FontSlant::Oblique
        } else if selection & 1 != 0 {
            FontSlant::Italic
        } else {
            FontSlant::Upright
        };
        return FontStyle::new(weight, slant);
    }
    let style = face.font_style();
    let slant = match style.slant() {
        skia_safe::font_style::Slant::Upright => FontSlant::Upright,
        skia_safe::font_style::Slant::Italic => FontSlant::Italic,
        skia_safe::font_style::Slant::Oblique => FontSlant::Oblique,
    };
    FontStyle::new((*style.weight()).clamp(1, 1000) as u16, slant)
}

/// The fonts shipped with Stavro Graphics (see `assets/fonts/README.md`).
pub mod bundled {
    use super::{FontBook, FontError};
    use skia_safe::Data;
    use stavro_graphics::FontId;

    /// A file's bytes as `&'static [u8]` at one address. A constant that owns
    /// its bytes is copied into every compilation unit that names it, which
    /// put Bravura's metadata into the demo 14 times; a static is not.
    macro_rules! embedded {
        ($file:literal) => {{
            static BYTES: [u8; include_bytes!($file).len()] = *include_bytes!($file);
            &BYTES
        }};
    }

    /// Bravura, the SMuFL music font.
    pub const BRAVURA: &[u8] = embedded!("../assets/fonts/bravura/Bravura.otf");
    /// Noto Sans Regular: Latin with accents.
    pub const NOTO_SANS: &[u8] = embedded!("../assets/fonts/noto-sans/NotoSans-Regular-subset.ttf");
    /// Noto Sans KR Regular: Hangul and Latin.
    pub const NOTO_SANS_KR: &[u8] =
        embedded!("../assets/fonts/noto-sans-kr/NotoSansKR-Regular-subset.ttf");
    /// Noto Sans Bold.
    pub const NOTO_SANS_BOLD: &[u8] =
        embedded!("../assets/fonts/noto-sans/NotoSans-Bold-subset.ttf");
    /// Noto Sans Italic.
    pub const NOTO_SANS_ITALIC: &[u8] =
        embedded!("../assets/fonts/noto-sans/NotoSans-Italic-subset.ttf");
    /// Noto Sans Hebrew Regular.
    pub const NOTO_SANS_HEBREW: &[u8] =
        embedded!("../assets/fonts/noto-sans-hebrew/NotoSansHebrew-Regular-subset.ttf");
    /// Noto Sans Arabic Regular.
    pub const NOTO_SANS_ARABIC: &[u8] =
        embedded!("../assets/fonts/noto-sans-arabic/NotoSansArabic-Regular-subset.ttf");
    /// Noto Sans Devanagari Regular.
    pub const NOTO_SANS_DEVANAGARI: &[u8] =
        embedded!("../assets/fonts/noto-sans-devanagari/NotoSansDevanagari-Regular-subset.ttf");
    /// Noto Emoji Regular, in one colour.
    pub const NOTO_EMOJI: &[u8] =
        embedded!("../assets/fonts/noto-emoji/NotoEmoji-Regular-subset.ttf");
    /// Noto Serif Regular.
    pub const NOTO_SERIF: &[u8] =
        embedded!("../assets/fonts/noto-serif/NotoSerif-Regular-subset.ttf");
    /// SMuFL metadata for Bravura (anchors, bounding boxes, engraving defaults).
    pub const BRAVURA_METADATA: &str = {
        const FILE: &[u8] = embedded!("../assets/fonts/bravura/Bravura.json");
        match std::str::from_utf8(FILE) {
            Ok(json) => json,
            Err(_) => panic!("Bravura.json is not UTF-8"),
        }
    };

    /// Bravura's anchors for the glyph with this SMuFL name
    /// (`noteheadBlack`): each anchor's name (`stemUpSE`) and its place,
    /// `[x, y]`, as the font's metadata has them. That is in staff spaces from
    /// the glyph's origin with **y up**; a staff space is a quarter of the font
    /// size, so the place in drawing units is `(x * size / 4, -y * size / 4)`.
    /// Empty for a glyph without anchors.
    ///
    /// This searches [BRAVURA_METADATA] each time: ask once and keep it.
    pub fn glyph_anchors(glyph: &str) -> Vec<(&'static str, [f64; 2])> {
        metadata_pairs("glyphsWithAnchors", glyph)
    }

    /// The `"name": [x, y]` pairs of one glyph in one section of the
    /// metadata. The file is part of this crate and its layout is fixed: four
    /// spaces per level, one value per line.
    pub(super) fn metadata_pairs(section: &str, glyph: &str) -> Vec<(&'static str, [f64; 2])> {
        let find = || {
            let open = |text: &'static str, indent: &str, key: &str, close: &str| {
                let head = format!("\n{indent}\"{key}\": {{");
                let rest = &text[text.find(&head)? + head.len()..];
                rest.find(close).map(|end| &rest[..end])
            };
            let section = open(BRAVURA_METADATA, "    ", section, "\n    }")?;
            open(section, "        ", glyph, "\n        }")
        };
        let mut out = Vec::new();
        for pair in find().unwrap_or_default().split(']') {
            let Some((name, value)) = pair.split_once(": [") else {
                continue;
            };
            let mut numbers = value.split(',').map(|n| n.trim().parse());
            if let (Some(name), Some(Ok(x)), Some(Ok(y))) =
                (name.split('"').nth(1), numbers.next(), numbers.next())
            {
                out.push((name, [x, y]));
            }
        }
        out
    }

    /// SHA-256 of each bundled file, as recorded in `assets/fonts/README.md`.
    pub const HASHES: [(&str, &str); 11] = [
        (
            "bravura/Bravura.otf",
            "cdf0f893ee1fdb64b7f6713d71ee0dcfc349c0ac01429a8e451b01a9e79f5f3b",
        ),
        (
            "bravura/Bravura.json",
            "489fb4d734fc0b72a3cc601b50ebdf0bf8c57802ab9893e52ce030b86bf2ce11",
        ),
        (
            "noto-sans/NotoSans-Regular-subset.ttf",
            "75c2e0e5a1fdec8594e1daa45bcf2cc1ff29c17e9cd642574e52b91731b6cbaa",
        ),
        (
            "noto-sans-kr/NotoSansKR-Regular-subset.ttf",
            "7360cd4076fedd651c7206a54875c968253c1ced02c602009149a2131d67591c",
        ),
        (
            "noto-sans/NotoSans-Bold-subset.ttf",
            "ccbea4ea0581b47d4a7c44d75541e6e6ebafe2f73aa876248dc731c2eec3d705",
        ),
        (
            "noto-sans/NotoSans-Italic-subset.ttf",
            "4046d4b0bddbb1dd5326955b446c9a8124667fbac6616852af8417134b0993ed",
        ),
        (
            "noto-sans-hebrew/NotoSansHebrew-Regular-subset.ttf",
            "16f04c16df019d24389f3ec02d20cb48a8efb0ad1bc8c7df1a72331cf2c00b3e",
        ),
        (
            "noto-sans-arabic/NotoSansArabic-Regular-subset.ttf",
            "39cf7d8dd937b763e280786db1bc9e297576488b72eca914731e08ba8052ec83",
        ),
        (
            "noto-sans-devanagari/NotoSansDevanagari-Regular-subset.ttf",
            "367ede7e976a162b5cf0fecb2eb0581edf46ad997e8368992dbc0be931122498",
        ),
        (
            "noto-emoji/NotoEmoji-Regular-subset.ttf",
            "dde0eeb81b1c144d114dfaba2228f27d0de6ecd7c688402ca8bd8ec349268c00",
        ),
        (
            "noto-serif/NotoSerif-Regular-subset.ttf",
            "7ceb3882a533b0c9b376cb450d1df6009cd6ea6dbe8ae57c193b44ea2bc10be9",
        ),
    ];

    /// Noto Sans, the default text face.
    pub const TEXT: FontId = FontId(0);
    /// Noto Sans KR.
    pub const KOREAN: FontId = FontId(1);
    /// Bravura.
    pub const MUSIC: FontId = FontId(2);
    /// Styled paragraphs (appended after the original three so existing ids hold).
    pub const BOLD: FontId = FontId(3);
    /// Noto Sans Italic.
    pub const ITALIC: FontId = FontId(4);
    /// Fallback order for lyrics and chords: Noto Sans, then Noto Sans KR.
    pub const TEXT_FALLBACK: [FontId; 2] = [TEXT, KOREAN];
    /// Bold and italic Latin, then Hangul (Noto Sans KR has no bold or italic
    /// here, so Korean in a styled paragraph uses its Regular face).
    pub const BOLD_FALLBACK: [FontId; 2] = [BOLD, KOREAN];
    /// See [BOLD_FALLBACK].
    pub const ITALIC_FALLBACK: [FontId; 2] = [ITALIC, KOREAN];
    /// Noto Sans Hebrew (this and the later ids are appended, so earlier ones hold).
    pub const HEBREW: FontId = FontId(5);
    /// Noto Sans Arabic.
    pub const ARABIC: FontId = FontId(6);
    /// Noto Sans Devanagari.
    pub const DEVANAGARI: FontId = FontId(7);
    /// Noto Emoji.
    pub const EMOJI: FontId = FontId(8);
    /// Noto Serif.
    pub const SERIF: FontId = FontId(9);
    /// Every script the bundle covers, Latin first: a span in this order
    /// shapes Latin, Hangul, Hebrew, Arabic, Devanagari and emoji with
    /// font fallback, never a system face.
    pub const ALL_SCRIPTS: [FontId; 6] = [TEXT, KOREAN, HEBREW, ARABIC, DEVANAGARI, EMOJI];
    /// The same with the serif face first.
    pub const SERIF_ALL_SCRIPTS: [FontId; 7] =
        [SERIF, TEXT, KOREAN, HEBREW, ARABIC, DEVANAGARI, EMOJI];

    thread_local! {
        /// The bundled faces, loaded once per thread (see [book]).
        static BOOK: std::cell::OnceCell<FontBook> = const { std::cell::OnceCell::new() };
    }

    /// The bundled faces with the ids above.
    ///
    /// Loaded once per thread and cloned after that (a clone shares the
    /// typefaces and the paragraph font collection). The typefaces read the font bytes
    /// where they lie in the program, without a copy. Each fresh load still
    /// makes new typefaces, and Skia's HarfBuzz shaper keeps a process-wide
    /// cache of up to 100 faces keyed by typeface id after their book is
    /// dropped: a host that loaded a book per drawing area retained one book
    /// per closed area until that cache filled (M11).
    pub fn book() -> Result<FontBook, FontError> {
        BOOK.with(|cell| {
            if let Some(book) = cell.get() {
                return Ok(book.clone());
            }
            let book = load()?;
            Ok(cell.get_or_init(|| book).clone())
        })
    }

    /// Load a fresh, unshared copy of the bundled faces (new typeface ids).
    /// Prefer [book].
    pub fn load() -> Result<FontBook, FontError> {
        // With the content key of each, checked by a test: computing them here
        // would read every page of the fonts into memory.
        let faces: [(&str, &'static [u8], u64); 10] = [
            ("Noto Sans (subset)", NOTO_SANS, 0xdca8_bbb3_e343_e42e),
            ("Noto Sans KR (subset)", NOTO_SANS_KR, 0x3389_2bdf_c4cf_7c5a),
            ("Bravura", BRAVURA, 0x01e4_b4d0_4577_3daf),
            (
                "Noto Sans Bold (subset)",
                NOTO_SANS_BOLD,
                0x58fa_4981_20ee_60ab,
            ),
            (
                "Noto Sans Italic (subset)",
                NOTO_SANS_ITALIC,
                0x6dcd_1a59_1700_9f10,
            ),
            (
                "Noto Sans Hebrew (subset)",
                NOTO_SANS_HEBREW,
                0xfdac_3d34_0a10_4d51,
            ),
            (
                "Noto Sans Arabic (subset)",
                NOTO_SANS_ARABIC,
                0x320b_5567_2546_f2e4,
            ),
            (
                "Noto Sans Devanagari (subset)",
                NOTO_SANS_DEVANAGARI,
                0x7336_a0d1_a12f_d632,
            ),
            ("Noto Emoji (subset)", NOTO_EMOJI, 0xc958_2bf1_79b5_6825),
            ("Noto Serif (subset)", NOTO_SERIF, 0x38b9_8bce_eff8_e56a),
        ];
        FontBook::from_data(faces.map(|(label, bytes, key)| (label, in_place(bytes), key)))
    }

    /// Skia's handle to bytes that live as long as the program; no copy.
    pub(super) fn in_place(bytes: &'static [u8]) -> Data {
        Data::new_with_owner(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::bundled;

    #[test]
    fn the_bundled_identity_is_that_of_the_bytes() {
        let bytes = [
            bundled::NOTO_SANS,
            bundled::NOTO_SANS_KR,
            bundled::BRAVURA,
            bundled::NOTO_SANS_BOLD,
            bundled::NOTO_SANS_ITALIC,
            bundled::NOTO_SANS_HEBREW,
            bundled::NOTO_SANS_ARABIC,
            bundled::NOTO_SANS_DEVANAGARI,
            bundled::NOTO_EMOJI,
            bundled::NOTO_SERIF,
        ];
        let keys = bytes.map(super::content_key);
        assert_eq!(
            bundled::load().unwrap().id(),
            super::set_id(&keys),
            "the keys in load() should be {keys:#x?}"
        );
        let copied = super::FontBook::from_bytes(bytes.map(|b| ("copied", b))).unwrap();
        assert_eq!(copied.id(), bundled::book().unwrap().id());
    }

    /// The glyph for a character of the bundled music font, and its box and
    /// advance as the font's published metadata has them.
    #[test]
    fn music_glyphs_have_the_published_metrics() {
        use stavro_graphics::{Rect, TextMeasure, TextStyle};
        let book = bundled::book().unwrap();
        for (name, code, advance) in [
            ("noteheadBlack", '\u{E0A4}', 1.18),
            ("noteheadHalf", '\u{E0A3}', 1.18),
            ("accidentalSharp", '\u{E262}', 0.996),
            ("gClef", '\u{E050}', 2.684),
        ] {
            let style = TextStyle {
                fonts: &[bundled::MUSIC],
                size: 4.,
            };
            let l = book
                .layout(&code.to_string(), style, f64::INFINITY)
                .unwrap();
            let m = book
                .glyph_metrics(bundled::MUSIC, 4., l.lines[0].runs[0].glyphs[0].id)
                .unwrap();
            let published = bundled::metadata_pairs("glyphBBoxes", name);
            let [("bBoxNE", ne), ("bBoxSW", sw)] = published[..] else {
                panic!("{name}: {published:?}");
            };
            let Rect(x, y, w, h) = m.ink.unwrap();
            for (got, want) in [
                (m.advance, advance),
                (x, sw[0]),
                (x + w, ne[0]),
                (-y, ne[1]),
                (-(y + h), sw[1]),
            ] {
                // One font unit is 0.004 staff spaces.
                assert!((got - want).abs() <= 0.0041, "{name}: {got} for {want}");
            }
        }
    }

    #[test]
    fn bundled_fonts_are_not_copied() {
        let at = bundled::NOTO_SANS_KR.as_ptr();
        assert_eq!(bundled::in_place(bundled::NOTO_SANS_KR).as_ptr(), at);
        // The control: this is what a copy looks like.
        assert_ne!(
            skia_safe::Data::new_copy(bundled::NOTO_SANS_KR).as_ptr(),
            at
        );
    }

    #[test]
    fn bundled_book_is_loaded_once_per_thread() {
        // A second call shares the typefaces (same ids), so dropping an
        // area's book leaves nothing behind in Skia's shaper cache.
        let a = bundled::book().unwrap();
        let b = bundled::book().unwrap();
        assert_eq!(a.faces.len(), b.faces.len());
        for (x, y) in a.faces.iter().zip(&b.faces) {
            assert_eq!(x.typeface.unique_id(), y.typeface.unique_id());
        }
        let fresh = bundled::load().unwrap();
        assert_ne!(
            fresh.faces[0].typeface.unique_id(),
            a.faces[0].typeface.unique_id()
        );
    }
}
