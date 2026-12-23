#!/usr/bin/env bash
# Rebuild the two Noto subsets in skia/assets/fonts from upstream google/fonts sources.
# Needs fonttools (Debian: python3-fonttools). Bravura is shipped unmodified.
# Output bytes may differ from the committed files (fonttools version, timestamps);
# the committed files and their hashes in skia/assets/fonts/README.md are canonical.
set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$(cd "$(dirname "$0")/.." && pwd)
gf=https://github.com/google/fonts/raw
curl -sSfL -o "$work/ns.ttf" "$gf/8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5/ofl/notosans/NotoSans%5Bwdth,wght%5D.ttf"
curl -sSfL -o "$work/kr.ttf" "$gf/b38c5c93af322c45f633e17ac440ec1e6c94d489/ofl/notosanskr/NotoSansKR%5Bwght%5D.ttf"
fonttools varLib.instancer -q --update-name-table -o "$work/ns-i.ttf" "$work/ns.ttf" wdth=100 wght=400
fonttools varLib.instancer -q --update-name-table -o "$work/kr-i.ttf" "$work/kr.ttf" wght=400
pyftsubset "$work/ns-i.ttf" --layout-features='*' \
  --unicodes="U+0020-007E,U+00A0-024F,U+0300-036F,U+1E00-1EFF,U+2000-206F,U+20AC,U+2122,U+2190-2193,U+25CC" \
  --output-file="$root/skia/assets/fonts/noto-sans/NotoSans-Regular-subset.ttf"
pyftsubset "$work/kr-i.ttf" --layout-features='*' \
  --unicodes="U+0020-007E,U+00A0-00FF,U+1100-11FF,U+3000-303F,U+3130-318F,U+AC00-D7A3,U+FF01-FF5E" \
  --output-file="$root/skia/assets/fonts/noto-sans-kr/NotoSansKR-Regular-subset.ttf"
curl -sSfL -o "$work/it.ttf" "$gf/8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5/ofl/notosans/NotoSans-Italic%5Bwdth,wght%5D.ttf"
fonttools varLib.instancer -q --update-name-table -o "$work/ns-b.ttf" "$work/ns.ttf" wdth=100 wght=700
fonttools varLib.instancer -q --update-name-table -o "$work/it-i.ttf" "$work/it.ttf" wdth=100 wght=400
latin="U+0020-007E,U+00A0-024F,U+0300-036F,U+1E00-1EFF,U+2000-206F,U+20AC,U+2122,U+2190-2193,U+25CC"
pyftsubset "$work/ns-b.ttf" --layout-features='*' --unicodes="$latin" \
  --output-file="$root/skia/assets/fonts/noto-sans/NotoSans-Bold-subset.ttf"
pyftsubset "$work/it-i.ttf" --layout-features='*' --unicodes="$latin" \
  --output-file="$root/skia/assets/fonts/noto-sans/NotoSans-Italic-subset.ttf"
sha256sum "$root"/skia/assets/fonts/*/*.ttf
# M8 faces (google/fonts 99c71a05): Hebrew, Arabic, Devanagari, monochrome emoji, serif.
gf8="$gf/99c71a05dd6b9e1224bd42d3ecef52ad91f72f65/ofl"
curl -sSfL -o "$work/he.ttf" "$gf8/notosanshebrew/NotoSansHebrew%5Bwdth,wght%5D.ttf"
curl -sSfL -o "$work/ar.ttf" "$gf8/notosansarabic/NotoSansArabic%5Bwdth,wght%5D.ttf"
curl -sSfL -o "$work/dv.ttf" "$gf8/notosansdevanagari/NotoSansDevanagari%5Bwdth,wght%5D.ttf"
curl -sSfL -o "$work/em.ttf" "$gf8/notoemoji/NotoEmoji%5Bwght%5D.ttf"
curl -sSfL -o "$work/se.ttf" "$gf8/notoserif/NotoSerif%5Bwdth,wght%5D.ttf"
for f in he ar dv se; do
  fonttools varLib.instancer -q --update-name-table -o "$work/$f-i.ttf" "$work/$f.ttf" wdth=100 wght=400
done
fonttools varLib.instancer -q --update-name-table -o "$work/em-i.ttf" "$work/em.ttf" wght=400
fa="$root/skia/assets/fonts"
pyftsubset "$work/he-i.ttf" --layout-features='*' --unicodes="U+0020,U+00A0,U+0590-05FF,U+200C-200F,U+25CC,U+FB1D-FB4F" \
  --output-file="$fa/noto-sans-hebrew/NotoSansHebrew-Regular-subset.ttf"
pyftsubset "$work/ar-i.ttf" --layout-features='*' --unicodes="U+0020,U+00A0,U+0600-06FF,U+0750-077F,U+200C-200F,U+25CC,U+FB50-FDFF,U+FE70-FEFF" \
  --output-file="$fa/noto-sans-arabic/NotoSansArabic-Regular-subset.ttf"
pyftsubset "$work/dv-i.ttf" --layout-features='*' --unicodes="U+0020,U+00A0,U+0900-097F,U+200C-200D,U+25CC,U+A8E0-A8FF" \
  --output-file="$fa/noto-sans-devanagari/NotoSansDevanagari-Regular-subset.ttf"
pyftsubset "$work/em-i.ttf" --layout-features='*' --unicodes="U+0020,U+200D,U+FE0F,U+2764,U+1F3A4,U+1F3B5,U+1F3B6,U+1F3B8,U+1F3B9,U+1F3FB-1F3FF,U+1F44D,U+1F466-1F469,U+1F91D,U+1F9D1" \
  --output-file="$fa/noto-emoji/NotoEmoji-Regular-subset.ttf"
pyftsubset "$work/se-i.ttf" --layout-features='*' --unicodes="$latin" \
  --output-file="$fa/noto-serif/NotoSerif-Regular-subset.ttf"
sha256sum "$fa"/noto-*/*.ttf
