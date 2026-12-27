//! Face registry. Every face comes from bytes the application bundles.

use skia_safe::textlayout::{FontCollection, TypefaceFontProvider};
use skia_safe::{Data, FontMgr, Typeface};
use stavro_graphics::FontId;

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
#[derive(Clone)]
pub struct FontBook {
    pub(crate) faces: Vec<Face>,
    pub(crate) collection: FontCollection,
}

impl FontBook {
    /// Load faces from `(label, bytes)` pairs. The n-th face gets `FontId(n)`.
    pub fn from_bytes<'a>(
        faces: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    ) -> Result<Self, FontError> {
        Self::from_data(faces.into_iter().map(|(l, b)| (l, Data::new_copy(b))))
    }

    fn from_data<'a>(faces: impl IntoIterator<Item = (&'a str, Data)>) -> Result<Self, FontError> {
        // A font manager with no system fonts where available (FreeType
        // builds); elsewhere the platform manager is used only to parse bytes.
        let mgr = FontMgr::custom_empty().unwrap_or_default();
        let mut provider = TypefaceFontProvider::new();
        let mut out = Vec::new();
        for (i, (label, data)) in faces.into_iter().enumerate() {
            let typeface = mgr
                .new_from_data(data, None)
                .ok_or_else(|| FontError::Unreadable {
                    label: label.to_owned(),
                })?;
            let alias = format!("stavro-face-{i}");
            provider.register_typeface(typeface.clone(), Some(alias.as_str()));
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

    /// Number of glyphs in the face.
    pub fn glyph_count(&self, id: FontId) -> Option<usize> {
        self.face(id).map(|f| f.typeface.count_glyphs())
    }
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
        let faces: [(&str, &'static [u8]); 10] = [
            ("Noto Sans (subset)", NOTO_SANS),
            ("Noto Sans KR (subset)", NOTO_SANS_KR),
            ("Bravura", BRAVURA),
            ("Noto Sans Bold (subset)", NOTO_SANS_BOLD),
            ("Noto Sans Italic (subset)", NOTO_SANS_ITALIC),
            ("Noto Sans Hebrew (subset)", NOTO_SANS_HEBREW),
            ("Noto Sans Arabic (subset)", NOTO_SANS_ARABIC),
            ("Noto Sans Devanagari (subset)", NOTO_SANS_DEVANAGARI),
            ("Noto Emoji (subset)", NOTO_EMOJI),
            ("Noto Serif (subset)", NOTO_SERIF),
        ];
        FontBook::from_data(faces.map(|(label, bytes)| (label, in_place(bytes))))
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
