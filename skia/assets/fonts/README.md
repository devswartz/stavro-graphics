# Bundled fonts

Stavro Graphics never falls back to system fonts. Every face used by the demo
and the tests is compiled into the binary from the bytes below
(`stavro-graphics-skia`, module `fonts`), and the hashes are re-checked by the
test `bundled_font_hashes_match_readme`.

| Role | File | SHA-256 | Source | License |
| --- | --- | --- | --- | --- |
| Music (SMuFL) | `bravura/Bravura.otf` | `cdf0f893ee1fdb64b7f6713d71ee0dcfc349c0ac01429a8e451b01a9e79f5f3b` | [steinbergmedia/bravura](https://github.com/steinbergmedia/bravura) tag `bravura-1.482`, `redist/otf/Bravura.otf`, unmodified | OFL 1.1, RFN "Bravura" (`bravura/OFL.txt`) |
| SMuFL metadata | `bravura/Bravura.json` | `489fb4d734fc0b72a3cc601b50ebdf0bf8c57802ab9893e52ce030b86bf2ce11` | same tag, `redist/Bravura.json`, unmodified | OFL 1.1 |
| Text (Latin, accents) | `noto-sans/NotoSans-Regular-subset.ttf` | `75c2e0e5a1fdec8594e1daa45bcf2cc1ff29c17e9cd642574e52b91731b6cbaa` | google/fonts `8b0a1d0f`, `ofl/notosans/NotoSans[wdth,wght].ttf` (sha256 `bfb7bb69…6b3d`) | OFL 1.1 (`noto-sans/OFL.txt`) |
| Text (Korean + Latin) | `noto-sans-kr/NotoSansKR-Regular-subset.ttf` | `7360cd4076fedd651c7206a54875c968253c1ced02c602009149a2131d67591c` | google/fonts `b38c5c93`, `ofl/notosanskr/NotoSansKR[wght].ttf` (sha256 `194018e6…e252`) | OFL 1.1 (`noto-sans-kr/OFL.txt`) |
| Text (Latin bold) | `noto-sans/NotoSans-Bold-subset.ttf` | `ccbea4ea0581b47d4a7c44d75541e6e6ebafe2f73aa876248dc731c2eec3d705` | google/fonts `8b0a1d0f`, `ofl/notosans/NotoSans[wdth,wght].ttf`, instance wght 700 | OFL 1.1 (`noto-sans/OFL.txt`) |
| Text (Latin italic) | `noto-sans/NotoSans-Italic-subset.ttf` | `4046d4b0bddbb1dd5326955b446c9a8124667fbac6616852af8417134b0993ed` | google/fonts `8b0a1d0f`, `ofl/notosans/NotoSans-Italic[wdth,wght].ttf` (sha256 `58e6e0eb…b291`), instance wght 400 | OFL 1.1 (`noto-sans/OFL.txt`) |
| Text (Hebrew, M8) | `noto-sans-hebrew/NotoSansHebrew-Regular-subset.ttf` | `16f04c16df019d24389f3ec02d20cb48a8efb0ad1bc8c7df1a72331cf2c00b3e` | google/fonts `99c71a05`, `ofl/notosanshebrew/NotoSansHebrew[wdth,wght].ttf` (sha256 `7ef36a2c…de88`), instance wght 400 | OFL 1.1 (`noto-sans-hebrew/OFL.txt`) |
| Text (Arabic, M8) | `noto-sans-arabic/NotoSansArabic-Regular-subset.ttf` | `39cf7d8dd937b763e280786db1bc9e297576488b72eca914731e08ba8052ec83` | google/fonts `99c71a05`, `ofl/notosansarabic/NotoSansArabic[wdth,wght].ttf` (sha256 `63111b5b…869e`), instance wght 400 | OFL 1.1 (`noto-sans-arabic/OFL.txt`) |
| Text (Devanagari, M8) | `noto-sans-devanagari/NotoSansDevanagari-Regular-subset.ttf` | `367ede7e976a162b5cf0fecb2eb0581edf46ad997e8368992dbc0be931122498` | google/fonts `99c71a05`, `ofl/notosansdevanagari/NotoSansDevanagari[wdth,wght].ttf` (sha256 `14ec4af4…853e`), instance wght 400 | OFL 1.1 (`noto-sans-devanagari/OFL.txt`) |
| Emoji (monochrome, M8) | `noto-emoji/NotoEmoji-Regular-subset.ttf` | `dde0eeb81b1c144d114dfaba2228f27d0de6ecd7c688402ca8bd8ec349268c00` | google/fonts `99c71a05`, `ofl/notoemoji/NotoEmoji[wght].ttf` (sha256 `de6c1883…7551`), instance wght 400 | OFL 1.1 (`noto-emoji/OFL.txt`) |
| Text (Latin serif, M8) | `noto-serif/NotoSerif-Regular-subset.ttf` | `7ceb3882a533b0c9b376cb450d1df6009cd6ea6dbe8ae57c193b44ea2bc10be9` | google/fonts `99c71a05`, `ofl/notoserif/NotoSerif[wdth,wght].ttf` (sha256 `4d8e6761…2713`), instance wght 400 | OFL 1.1 (`noto-serif/OFL.txt`) |

## Subsets

The Noto faces are static instances (Regular and Italic at wght 400, Bold at wght 700, all wdth 100) cut from the
upstream variable fonts with fonttools 4.57 and subset with all OpenType layout
features kept (kerning, marks, ligatures). `tools/subset-fonts.sh` reproduces
them. Family names are unchanged ("Noto Sans", "Noto Sans KR"); neither uses
a Reserved Font Name (the KR face reserves only "Source").

- **Noto Sans** subset: Basic Latin, Latin-1, Latin Extended-A/B, combining
  diacritics, Latin Extended Additional, general punctuation, €, ™, arrows,
  dotted circle (U+25CC, used by the shaper for stray marks). 124 KB.
- **Noto Sans KR** subset: Basic Latin, Latin-1, all 11 172 precomposed Hangul
  syllables, Hangul Jamo and compatibility Jamo, CJK punctuation, full-width
  ASCII. 2.8 MB (upstream variable font: 10.4 MB).

- **M8 faces** (static wght 400 instances, all layout features kept): Noto Sans
  Hebrew (Hebrew block and presentation forms), Noto Sans Arabic (Arabic,
  Arabic Supplement and both presentation-form blocks), Noto Sans Devanagari
  (Devanagari and Devanagari Extended), Noto Emoji (the monochrome face: a few
  music and people emoji, skin tones, ZWJ and VS16, so its ZWJ family
  ligatures survive) and Noto Serif (the Noto Sans Latin ranges). Each also
  keeps space, no-break space, ZWNJ/ZWJ (and LRM/RLM for the RTL faces) and
  the dotted circle.

Text outside these ranges is reported as a missing glyph, never substituted.
