#!/usr/bin/env bash
# macOS workflow for Stavro Graphics (M0 demo + M0 hosting: the native AppKit app).
#   ./scripts/macos.sh check     fmt, clippy -D warnings, FontMgr test FIRST,
#                                workspace tests, Swift bindings drift check
#   ./scripts/macos.sh build     XCFramework, xcodegen, unsigned macOS app
#   ./scripts/macos.sh package   build + tar.gz of the .app + the app's own
#                                headless PDF export, validated. CI runs it in
#                                .github/workflows/apple.yml (the only macOS
#                                CI); on macOS the AppKit app is the M0 acceptance
#                                target (docs/REVISIONS.md), the demo binary is
#                                the headless exporter.
#   ./scripts/macos.sh export    headless demo --export-pdf, validated
#   ./scripts/macos.sh smoke     M2-M9 headless checks (M9: --print-check to
#                                STAVRO_M9, default dist/macos/m9, validated
#                                with scripts/validate-print.py), then a
#                                scripted winit window run of the demo (--smoke):
#                                input replay, input-to-present latency, frame
#                                time, memory, frames requested in 2 idle seconds
#                                (JSON to STAVRO_SMOKE, default dist/macos/smoke.json)
#
# Environment:
#   STAVRO_APPLE_TARGETS  Rust targets for the XCFramework
#                         (default: this Mac's darwin target only; CI passes
#                         the darwin + iOS device + iOS simulator set)
#   STAVRO_PDF            PDF path   (default dist/macos/Stavro-Graphics-M0-macos-<arch>.pdf)
#   STAVRO_ARCHIVE        app tar.gz (default dist/macos/Stavro-Graphics-M0-macos-<arch>.tar.gz)
#   STAVRO_DERIVED_DATA   xcodebuild derived data (default target/xcode)
#
# Prerequisites: Xcode 26+, rustup with the Apple targets, xcodegen on PATH,
# python3, and poppler (pdfinfo, pdffonts, pdftotext, pdftoppm) for
# validation: `brew install poppler`, or prebuilt conda-forge binaries via
# micromamba on Macs where Homebrew builds from source.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

arch="$(uname -m)"
case "$arch" in arm64) rust_arch=aarch64 ;; *) rust_arch="$arch" ;; esac
pdf="${STAVRO_PDF:-$root/dist/macos/Stavro-Graphics-M0-macos-$arch.pdf}"
archive="${STAVRO_ARCHIVE:-$root/dist/macos/Stavro-Graphics-M0-macos-$arch.tar.gz}"
# Overrides may be relative; the export runs from a temp dir, so anchor them.
case "$pdf" in /*) ;; *) pdf="$root/$pdf" ;; esac
case "$archive" in /*) ;; *) archive="$root/$archive" ;; esac
dd="${STAVRO_DERIVED_DATA:-$root/target/xcode}"
app="$dd/Build/Products/Release/Stavro Graphics M0.app"
export STAVRO_APPLE_TARGETS="${STAVRO_APPLE_TARGETS:-$rust_arch-apple-darwin}"

# need <command> <hint> [brew formula]: on CI runners (CI=true) a missing
# tool with a formula is brew-installed (bottled on GitHub's arm64 images);
# locally it is an error with the hint, never a silent install.
need() {
  command -v "$1" >/dev/null && return 0
  if [ "${CI:-}" = true ] && [ -n "${3:-}" ] && command -v brew >/dev/null; then
    echo "== installing $3 with Homebrew (CI)"
    brew install "$3"
    command -v "$1" >/dev/null && return 0
  fi
  echo "error: $1 not found on PATH. $2" >&2
  exit 1
}

check() {
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets --locked -- -D warnings
  # FontMgr first: on Apple, FontBook parses the bundled fonts with the
  # CoreText FontMgr (FontMgr::custom_empty is Linux/Android only). If this
  # fails, nothing else about text can be trusted.
  cargo test --locked -p stavro-graphics-skia --test fontmgr -- --nocapture
  cargo test --workspace --locked
  ./scripts/gen-swift-bindings.sh --check
}

validate() { # pdf placements.json
  need pdfinfo "Install poppler (brew install poppler)." poppler
  python3 -I "$root/scripts/validate-pdf.py" "$1" "$2"
}

build() {
  need xcodebuild "Install Xcode 26 or later."
  need xcodegen "Install XcodeGen (release binary or brew install xcodegen)." xcodegen
  ./scripts/apple-xcframework.sh
  (cd apple && xcodegen generate)
  xcodebuild -project apple/StavroGraphicsM0.xcodeproj -scheme StavroGraphicsM0Mac \
    -configuration Release -destination "generic/platform=macOS" -derivedDataPath "$dd" \
    ARCHS="$arch" ONLY_ACTIVE_ARCH=NO CODE_SIGNING_ALLOWED=NO build
  [ -x "$app/Contents/MacOS/Stavro Graphics M0" ] || { echo "error: $app not built" >&2; exit 1; }
  echo "App: $app"
}

package() {
  build
  mkdir -p "$(dirname "$archive")" "$(dirname "$pdf")"
  rm -f "$archive" "$pdf"
  # Licences for redistribution, inside the bundle so they travel with the app
  # (before signing, which seals Resources).
  licences="$app/Contents/Resources/Licences"
  rm -rf "$licences"
  mkdir -p "$licences/fonts"
  cp LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES "$licences/"
  cp skia/assets/fonts/README.md "$licences/fonts/"
  for f in skia/assets/fonts/*/OFL.txt; do
    face="$(basename "$(dirname "$f")")"
    mkdir -p "$licences/fonts/$face"
    cp "$f" "$licences/fonts/$face/"
  done
  # Unsigned prototype: ad-hoc sign so it launches on Apple silicon after
  # the tester removes the quarantine flag (see apple/README.md).
  codesign --force --deep --sign - "$app"
  tar -C "$(dirname "$app")" -czf "$archive" "$(basename "$app")"
  list="$(tar -tzf "$archive")"
  for f in LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES fonts/noto-sans/OFL.txt; do
    grep -qF "Contents/Resources/Licences/$f" <<<"$list" || { echo "archive is missing $f" >&2; exit 1; }
  done
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  # M1: the bundled ink recordings, replayed through the app's own engine.
  "$app/Contents/MacOS/Stavro Graphics M0" --replay-check
  # M2: the animation checks, run through the app's own engine.
  "$app/Contents/MacOS/Stavro Graphics M0" --motion-check
  # M3: the viewport checks, run through the app's own engine.
  "$app/Contents/MacOS/Stavro Graphics M0" --viewport-check
  # M4: the vector path checks, run through the app's own engine.
  "$app/Contents/MacOS/Stavro Graphics M0" --paths-check
  # M5: the image and offscreen checks, run through the app's own engine.
  "$app/Contents/MacOS/Stavro Graphics M0" --images-check
  # M6: the nested-view checks, run through the app's own engine.
  "$app/Contents/MacOS/Stavro Graphics M0" --nested-check
  # M7: the page curl checks, run through the app's own engine.
  "$app/Contents/MacOS/Stavro Graphics M0" --curl-check
  # M8: the rich text checks, run through the app's own engine (ffi); its
  # paragraph geometry goes beside the demo binary's for the exact diff.
  m8_app_dir="${STAVRO_M8_APP:-$root/dist/macos/m8/app}"
  case "$m8_app_dir" in /*) ;; *) m8_app_dir="$root/$m8_app_dir" ;; esac
  "$app/Contents/MacOS/Stavro Graphics M0" --text-check "$m8_app_dir" >/dev/null
  # M9: the print checks, run through the app's own engine (ffi); its PDFs,
  # PNGs and recorded draw ops go beside the demo binary's (smoke compares
  # the ops exactly and validates both sets with poppler).
  m9_app_dir="${STAVRO_M9_APP:-$root/dist/macos/m9/app}"
  case "$m9_app_dir" in /*) ;; *) m9_app_dir="$root/$m9_app_dir" ;; esac
  "$app/Contents/MacOS/Stavro Graphics M0" --print-check "$m9_app_dir" >/dev/null
  python3 -I "$root/scripts/validate-print.py" "$m9_app_dir" "$m9_app_dir/poppler-check.json"
  (cd "$tmp" && "$app/Contents/MacOS/Stavro Graphics M0" --export-pdf "$pdf" >"$tmp/placements.json")
  validate "$pdf" "$tmp/placements.json"
  echo "Archive: $archive"
  echo "PDF: $pdf"
}

# The demo has a Cargo profile of its own (Cargo.toml); its program then goes to
# target/release, where everything here and in CI expects it.
build_demo() {
  cargo build --profile demo --locked -p stavro-graphics-demo
  local target="${CARGO_TARGET_DIR:-$root/target}"
  mkdir -p "$target/release"
  rm -f "$target/release/stavro-graphics-demo"
  cp "$target/demo/stavro-graphics-demo" "$target/release/"
}

export_pdf() {
  build_demo
  mkdir -p "$(dirname "$pdf")"
  rm -f "$pdf"
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  # Run from an unrelated directory: fonts are embedded, nothing is read from cwd.
  target_dir="${CARGO_TARGET_DIR:-$root/target}"
  (cd "$tmp" && "$target_dir/release/stavro-graphics-demo" --export-pdf "$pdf" >"$tmp/placements.json")
  validate "$pdf" "$tmp/placements.json"
  echo "PDF: $pdf"
}

smoke() {
  build_demo
  smoke_json="${STAVRO_SMOKE:-$root/dist/macos/smoke.json}"
  case "$smoke_json" in /*) ;; *) smoke_json="$root/$smoke_json" ;; esac
  mkdir -p "$(dirname "$smoke_json")"
  target_dir="${CARGO_TARGET_DIR:-$root/target}"
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  # The bundled ink fixtures, replayed headless.
  (cd "$tmp" && "$target_dir/release/stavro-graphics-demo" --replay-check)
  (cd "$tmp" && "$target_dir/release/stavro-graphics-demo" --motion-check)
  (cd "$tmp" && "$target_dir/release/stavro-graphics-demo" --viewport-check)
  # M4: the vector path checks; saves this runner's gallery capture and report.
  m4_dir="${STAVRO_M4:-$root/dist/macos/m4}"
  case "$m4_dir" in /*) ;; *) m4_dir="$root/$m4_dir" ;; esac
  (cd "$tmp" && "$target_dir/release/stavro-graphics-demo" --paths-check "$m4_dir")
  # M5: the image and offscreen checks; saves the board capture and report.
  m5_dir="${STAVRO_M5:-$root/dist/macos/m5}"
  case "$m5_dir" in /*) ;; *) m5_dir="$root/$m5_dir" ;; esac
  (cd "$tmp" && "$target_dir/release/stavro-graphics-demo" --images-check "$m5_dir")
  # M6: the nested-view checks; saves the desk capture and report.
  m6_dir="${STAVRO_M6:-$root/dist/macos/m6}"
  case "$m6_dir" in /*) ;; *) m6_dir="$root/$m6_dir" ;; esac
  (cd "$tmp" && "$target_dir/release/stavro-graphics-demo" --nested-check "$m6_dir")
  # M7: the page curl checks; saves the curl captures and report.
  m7_dir="${STAVRO_M7:-$root/dist/macos/m7}"
  case "$m7_dir" in /*) ;; *) m7_dir="$root/$m7_dir" ;; esac
  (cd "$tmp" && "$target_dir/release/stavro-graphics-demo" --curl-check "$m7_dir")
  # M8: the rich text checks; saves the text captures, report and geometry.
  m8_dir="${STAVRO_M8:-$root/dist/macos/m8}"
  case "$m8_dir" in /*) ;; *) m8_dir="$root/$m8_dir" ;; esac
  (cd "$tmp" && "$target_dir/release/stavro-graphics-demo" --text-check "$m8_dir")
  # The app (ffi) and the demo binary must agree exactly on the geometry.
  if [ -f "$m8_dir/app/m8-geometry.json" ]; then
    cmp "$m8_dir/m8-geometry.json" "$m8_dir/app/m8-geometry.json"
  fi
  # M9: the print checks; saves the PDFs, PNGs, ops and report, then the
  # same poppler validator every target runs reopens and measures them.
  m9_dir="${STAVRO_M9:-$root/dist/macos/m9}"
  case "$m9_dir" in /*) ;; *) m9_dir="$root/$m9_dir" ;; esac
  (cd "$tmp" && "$target_dir/release/stavro-graphics-demo" --print-check "$m9_dir" >/dev/null)
  python3 -I "$root/scripts/validate-print.py" "$m9_dir" "$m9_dir/poppler-check.json"
  # The app (ffi) and the demo binary must record the same drawing exactly.
  for paper in letter a4; do
    if [ -f "$m9_dir/app/m9-page-ops-$paper.txt" ]; then
      cmp "$m9_dir/m9-page-ops-$paper.txt" "$m9_dir/app/m9-page-ops-$paper.txt"
    fi
  done
  # Fails (non-zero) if the script's checks fail (including the ink fixture
  # replay through the window) or the app requested any idle frame.
  (cd "$tmp" && "$target_dir/release/stavro-graphics-demo" --smoke) | tee "$smoke_json"
  test -s "$smoke_json"
}

case "${1:-}" in
  check) check ;;
  build) build ;;
  package) package ;;
  export) export_pdf ;;
  smoke) smoke ;;
  *) echo "usage: $0 {check|build|package|export|smoke}" >&2; exit 2 ;;
esac
