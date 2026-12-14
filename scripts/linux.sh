#!/usr/bin/env bash
# Linux workflow for Stavro Graphics M0 (Ubuntu/Debian).
#   ./scripts/linux.sh check    fmt check, clippy -D warnings, locked build, tests
#   ./scripts/linux.sh export   write dist/linux/Stavro-Graphics-M0-linux.pdf and validate it
#   ./scripts/linux.sh package  release build, tar.gz ($STAVRO_ARCHIVE), run the extracted binary
#                               from an unrelated cwd, export + validate the PDF ($STAVRO_PDF)
# Prerequisites: Rust (rustup), a C/C++ toolchain, clang, and poppler-utils
# (pdfinfo, pdffonts, pdftotext, pdftoppm) plus python3 for validation.
# Skia is downloaded as a prebuilt binary by skia-bindings on first build.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

pdf="${STAVRO_PDF:-$root/dist/linux/Stavro-Graphics-M0-linux.pdf}"

check() {
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets --locked -- -D warnings
  cargo build --workspace --locked
  cargo test --workspace --locked
}

export_pdf() {
  cargo build --release --locked -p stavro-graphics-demo
  mkdir -p "$(dirname "$pdf")"
  rm -f "$pdf"
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  # Run from an unrelated directory: fonts are embedded, nothing is read from cwd.
  (cd "$tmp" && "$root/target/release/stavro-graphics-demo" --export-pdf "$pdf" >"$tmp/placements.json")
  python3 -I "$root/scripts/validate-pdf.py" "$pdf" "$tmp/placements.json"
  echo "PDF: $pdf"
}

package() {
  archive="${STAVRO_ARCHIVE:-dist/linux/stavro-graphics-demo-linux-x86_64.tar.gz}"
  case "$archive" in /*) ;; *) archive="$root/$archive" ;; esac
  case "$pdf" in /*) ;; *) pdf="$root/$pdf" ;; esac
  cargo build --release --locked -p stavro-graphics-demo
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  name=stavro-graphics-demo
  stage="$work/stage/$name"
  mkdir -p "$stage" "$(dirname "$archive")" "$(dirname "$pdf")"
  cp target/release/stavro-graphics-demo "$stage/"
  # Fonts are embedded in the binary; ship them and their licences alongside for redistribution.
  cp -R assets/fonts "$stage/fonts"
  [ ! -f LICENSE ] || cp LICENSE "$stage/"
  rm -f "$archive" "$pdf"
  tar -C "$work/stage" -czf "$archive" "$name"
  # Extract outside the checkout and run from an unrelated cwd.
  mkdir -p "$work/extract" "$work/cwd"
  tar -C "$work/extract" -xzf "$archive"
  (cd "$work/cwd" && "$work/extract/$name/stavro-graphics-demo" --export-pdf "$pdf" >"$work/placements.json")
  python3 -I "$root/scripts/validate-pdf.py" "$pdf" "$work/placements.json"
  test -s "$archive" && test -s "$pdf"
  echo "Archive: $archive"
  echo "PDF: $pdf"
}

case "${1:-}" in
  check) check ;;
  export) export_pdf ;;
  package) package ;;
  *) echo "usage: $0 {check|export|package}" >&2; exit 2 ;;
esac
