#!/usr/bin/env bash
# Rebuild the two Noto subsets in assets/fonts from upstream google/fonts sources.
# Needs fonttools (Debian: python3-fonttools). Bravura is shipped unmodified.
# Output bytes may differ from the committed files (fonttools version, timestamps);
# the committed files and their hashes in assets/fonts/README.md are canonical.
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
  --output-file="$root/assets/fonts/noto-sans/NotoSans-Regular-subset.ttf"
pyftsubset "$work/kr-i.ttf" --layout-features='*' \
  --unicodes="U+0020-007E,U+00A0-00FF,U+1100-11FF,U+3000-303F,U+3130-318F,U+AC00-D7A3,U+FF01-FF5E" \
  --output-file="$root/assets/fonts/noto-sans-kr/NotoSansKR-Regular-subset.ttf"
curl -sSfL -o "$work/it.ttf" "$gf/8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5/ofl/notosans/NotoSans-Italic%5Bwdth,wght%5D.ttf"
fonttools varLib.instancer -q --update-name-table -o "$work/ns-b.ttf" "$work/ns.ttf" wdth=100 wght=700
fonttools varLib.instancer -q --update-name-table -o "$work/it-i.ttf" "$work/it.ttf" wdth=100 wght=400
latin="U+0020-007E,U+00A0-024F,U+0300-036F,U+1E00-1EFF,U+2000-206F,U+20AC,U+2122,U+2190-2193,U+25CC"
pyftsubset "$work/ns-b.ttf" --layout-features='*' --unicodes="$latin" \
  --output-file="$root/assets/fonts/noto-sans/NotoSans-Bold-subset.ttf"
pyftsubset "$work/it-i.ttf" --layout-features='*' --unicodes="$latin" \
  --output-file="$root/assets/fonts/noto-sans/NotoSans-Italic-subset.ttf"
sha256sum "$root"/assets/fonts/*/*.ttf
