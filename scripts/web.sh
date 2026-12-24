#!/usr/bin/env bash
# Web workflow for Stavro Graphics M0 (wasm32-unknown-emscripten, Linux host).
#   ./scripts/web.sh build     build the wasm host and stage the site in dist/web/site
#   ./scripts/web.sh test      build, then run the parity test and the browser smoke
#                              test in headless Chromium (Playwright)
#   ./scripts/web.sh package   test, then zip the site ($STAVRO_WEB_ZIP) and check the zip
# Prerequisites: Rust with the wasm32-unknown-emscripten target, the Emscripten
# SDK ($EMSDK_VERSION, activated: emcc on PATH), python3, clang, libclang 19+,
# Node.js 20+, npm and poppler (pdfinfo, pdffonts, pdfimages, pdftotext,
# pdftoppm) for the M9 print validation. The first build compiles Skia from source for wasm
# (about 25 CPU-minutes); later builds reuse target/web. See docs/WEB.md.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

EMSDK_VERSION="${EMSDK_VERSION:-6.0.9}"
target=wasm32-unknown-emscripten
out="$root/target/web/$target/release"
site="$root/dist/web/site"
zip="${STAVRO_WEB_ZIP:-$root/dist/web/stavro-graphics-web.zip}"
case "$zip" in /*) ;; *) zip="$root/$zip" ;; esac
report="$root/dist/web/parity"

wasm_env() {
  command -v emcc >/dev/null || { echo "emcc not found: activate the Emscripten SDK $EMSDK_VERSION" >&2; exit 1; }
  # skia-bindings has no prebuilt wasm archive that links with Rust's
  # wasm-exceptions std, so Skia is built from source with wasm EH and
  # wasm setjmp/longjmp (docs/WEB.md).
  export FORCE_SKIA_BUILD=1
  export EMCC_CFLAGS="-sSUPPORT_LONGJMP=wasm -fwasm-exceptions"
  # libclang older than 20 lacks the __INT8_C-style macros the Emscripten
  # sysroot headers use; define them for bindgen only.
  export BINDGEN_EXTRA_CLANG_ARGS_wasm32_unknown_emscripten='-D__INT8_C(c)=c -D__INT16_C(c)=c -D__INT32_C(c)=c -D__INT64_C(c)=c##LL -D__INTMAX_C(c)=c##LL -D__UINT8_C(c)=c -D__UINT16_C(c)=c -D__UINT32_C(c)=c##U -D__UINT64_C(c)=c##ULL -D__UINTMAX_C(c)=c##ULL'
  export CARGO_TARGET_DIR="$root/target/web"
}

build() {
  (
    wasm_env
    cargo build --locked --release -p stavro-graphics-web --target "$target"
  )
  rm -rf "$site"
  mkdir -p "$site"
  cp web/static/index.html web/static/app.js web/static/device-check.js web/static/parity.html "$site/"
  cp "$out/stavro-graphics-web.js" "$out/stavro_graphics_web.wasm" "$site/"
  # Fonts are embedded in the wasm; ship their licences for redistribution.
  mkdir -p "$site/fonts"
  cp skia/assets/fonts/README.md "$site/fonts/"
  (cd skia/assets/fonts && find . -mindepth 2 -type f -name '*.txt' -exec cp --parents {} "$site/fonts/" \;)
  cp LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES "$site/"
  echo "Serve this folder over HTTP and open index.html, e.g. 'python3 -m http.server 8000' here, then http://localhost:8000/ (browsers will not load the wasm from file://)." > "$site/README.txt"
  echo "Site: $site"
}

parity() {
  mkdir -p "$report"
  # The desktop reference: the same dump from a native build (recorder Surface,
  # prebuilt desktop Skia, default target dir).
  cargo run --locked --release -q -p stavro-graphics-web -- --parity > "$report/desktop.json"
  (cd web/parity && npm ci --no-audit --no-fund >/dev/null)
  if [ "${STAVRO_INSTALL_BROWSER:-0}" = 1 ]; then
    (cd web/parity && npx playwright install --with-deps chromium)
  fi
  node web/parity/run.mjs "$site" "$report/web.json" "$report"
  node web/parity/diff.mjs "$report/desktop.json" "$report/web.json" "$report/parity-report.json"
  # M9: the files the wasm print suite exported in the browser, reopened and
  # measured by the same poppler validator every native target runs.
  python3 -I scripts/validate-print.py "$report/m9" "$report/m9/poppler-check.json"
}

package() {
  build
  parity
  rm -f "$zip"
  mkdir -p "$(dirname "$zip")"
  (cd "$site" && python3 -I -m zipfile -c "$zip" .)
  # Check the zip: extract it elsewhere and confirm every file is present.
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  python3 -I -m zipfile -e "$zip" "$work/x"
  for f in index.html app.js device-check.js stavro-graphics-web.js stavro_graphics_web.wasm README.txt \
    LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES fonts/noto-sans/OFL.txt; do
    test -s "$work/x/$f" || { echo "zip is missing $f" >&2; exit 1; }
  done
  echo "Zip: $zip"
}

case "${1:-}" in
  build) build ;;
  test) build && parity ;;
  package) package ;;
  *) sed -n '2,10p' "$0" >&2; exit 2 ;;
esac
