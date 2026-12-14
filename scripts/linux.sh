#!/usr/bin/env bash
# Linux workflow for Stavro Graphics M0 (Ubuntu/Debian).
#   ./scripts/linux.sh check    fmt check, clippy -D warnings, locked build, tests
#   ./scripts/linux.sh export   write dist/linux/Stavro-Graphics-M0-linux.pdf and validate it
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

case "${1:-}" in
  check) check ;;
  export) export_pdf ;;
  *) echo "usage: $0 {check|export}" >&2; exit 2 ;;
esac
