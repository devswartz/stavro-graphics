//! Face registry. Every face comes from bytes the application bundles.

use skia_safe::textlayout::{FontCollection, TypefaceFontProvider};
use skia_safe::{FontMgr, Typeface};
use stavro_graphics::FontId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontError {
    /// The bytes did not parse as a font.
    Unreadable { label: String },
}

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FontError::Unreadable { label } => write!(f, "font {label:?} could not be loaded"),
        }
    }
}

impl std::error::Error for FontError {}

pub(crate) struct Face {
    pub(crate) typeface: Typeface,
    /// Private family name registered with SkParagraph so a request names
    /// exactly this face.
    pub(crate) alias: String,
    pub(crate) label: String,
}

/// Faces loaded from bundled bytes, addressed by [FontId] (index order).
/// Shared by text measurement and painting so both see the same glyph IDs.
pub struct FontBook {
    pub(crate) faces: Vec<Face>,
    pub(crate) collection: FontCollection,
}

impl FontBook {
    /// Load faces from `(label, bytes)` pairs. The n-th face gets `FontId(n)`.
    pub fn from_bytes<'a>(
        faces: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    ) -> Result<Self, FontError> {
        // A font manager with no system fonts where available (FreeType
        // builds); elsewhere the platform manager is used only to parse bytes.
        let mgr = FontMgr::custom_empty().unwrap_or_default();
        let mut provider = TypefaceFontProvider::new();
        let mut out = Vec::new();
        for (i, (label, bytes)) in faces.into_iter().enumerate() {
            let typeface = mgr
                .new_from_data(skia_safe::Data::new_copy(bytes), None)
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
    use stavro_graphics::FontId;

    pub const BRAVURA: &[u8] = include_bytes!("../../assets/fonts/bravura/Bravura.otf");
    pub const NOTO_SANS: &[u8] =
        include_bytes!("../../assets/fonts/noto-sans/NotoSans-Regular-subset.ttf");
    pub const NOTO_SANS_KR: &[u8] =
        include_bytes!("../../assets/fonts/noto-sans-kr/NotoSansKR-Regular-subset.ttf");
    pub const NOTO_SANS_BOLD: &[u8] =
        include_bytes!("../../assets/fonts/noto-sans/NotoSans-Bold-subset.ttf");
    pub const NOTO_SANS_ITALIC: &[u8] =
        include_bytes!("../../assets/fonts/noto-sans/NotoSans-Italic-subset.ttf");
    /// SMuFL metadata for Bravura (anchors, bounding boxes, engraving defaults).
    pub const BRAVURA_METADATA: &str = include_str!("../../assets/fonts/bravura/Bravura.json");

    /// SHA-256 of each bundled file, as recorded in `assets/fonts/README.md`.
    pub const HASHES: [(&str, &str); 6] = [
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
    ];

    pub const TEXT: FontId = FontId(0);
    pub const KOREAN: FontId = FontId(1);
    pub const MUSIC: FontId = FontId(2);
    /// Styled paragraphs (appended after the original three so existing ids hold).
    pub const BOLD: FontId = FontId(3);
    pub const ITALIC: FontId = FontId(4);
    /// Fallback order for lyrics and chords: Noto Sans, then Noto Sans KR.
    pub const TEXT_FALLBACK: [FontId; 2] = [TEXT, KOREAN];
    /// Bold and italic Latin, then Hangul (Noto Sans KR has no bold or italic
    /// here, so Korean in a styled paragraph uses its Regular face).
    pub const BOLD_FALLBACK: [FontId; 2] = [BOLD, KOREAN];
    pub const ITALIC_FALLBACK: [FontId; 2] = [ITALIC, KOREAN];

    /// Load the bundled faces with the ids above.
    pub fn book() -> Result<FontBook, FontError> {
        FontBook::from_bytes([
            ("Noto Sans (subset)", NOTO_SANS),
            ("Noto Sans KR (subset)", NOTO_SANS_KR),
            ("Bravura", BRAVURA),
            ("Noto Sans Bold (subset)", NOTO_SANS_BOLD),
            ("Noto Sans Italic (subset)", NOTO_SANS_ITALIC),
        ])
    }
}
