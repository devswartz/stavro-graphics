#!/usr/bin/env bash
# Linux workflow for Stavro Graphics M0 (Ubuntu/Debian).
#   ./scripts/linux.sh check    fmt check, clippy -D warnings, locked build, tests
#   ./scripts/linux.sh export   write dist/linux/Stavro-Graphics-M0-linux.pdf and validate it
#   ./scripts/linux.sh package  release build, tar.gz ($STAVRO_ARCHIVE), run the extracted binary
#                               from an unrelated cwd, export + validate the PDF ($STAVRO_PDF),
#                               replay the ink fixtures, run the M2 motion, M3 viewport and M4
#                               path checks (gallery capture + report to $STAVRO_M4, default
#                               dist/linux/m4) and the M5 image checks (board capture + report
#                               to $STAVRO_M5, default dist/linux/m5),
#                               then run the scripted window (--smoke) under a virtual display
#                               on the GPU (--renderer=gpu: Skia Ganesh over GL, Mesa llvmpipe
#                               without a GPU) and on the CPU (--renderer=cpu), and once with GL
#                               broken (GALLIUM_DRIVER=none) to prove the automatic CPU fallback;
#                               saves the GPU run to $STAVRO_SMOKE and the others beside it
#                               (smoke-cpu.json, smoke-fallback.json)
# Prerequisites: Rust (rustup), a C/C++ toolchain, clang, and poppler-utils
# (pdfinfo, pdffonts, pdftotext, pdftoppm) plus python3 for validation.
# The smoke run needs a display: an existing $DISPLAY, or xvfb-run (xvfb + xauth),
# and for the GPU run an OpenGL driver (Mesa: libgl1-mesa-dri, libegl1, libglx-mesa0).
# Set STAVRO_SMOKE_GPU=0 to skip the GPU run on a machine without GL.
# Skia is downloaded as a prebuilt binary by skia-bindings on first build.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

pdf="${STAVRO_PDF:-$root/dist/linux/Stavro-Graphics-M0-linux.pdf}"
smoke_json="${STAVRO_SMOKE:-$root/dist/linux/smoke.json}"
m4_dir="${STAVRO_M4:-$root/dist/linux/m4}"
case "$m4_dir" in /*) ;; *) m4_dir="$root/$m4_dir" ;; esac
m5_dir="${STAVRO_M5:-$root/dist/linux/m5}"
case "$m5_dir" in /*) ;; *) m5_dir="$root/$m5_dir" ;; esac

# Run the scripted window (input replay, two idle seconds, timings) with the
# renderer $3 (gpu, cpu or auto). Prints the JSON lines, writes them to $2, and
# fails if the run fails (any idle frame, a parity miss, an interactive GPU
# readback) or if the renderer that ran is not $4.
smoke() {
  bin="$1"; out="$2"; renderer="$3"; expect="$4"
  mkdir -p "$(dirname "$out")"
  if [ -n "${DISPLAY:-}" ]; then
    run=("$bin" --smoke "--renderer=$renderer")
  elif command -v xvfb-run >/dev/null; then
    run=(xvfb-run -a -s "-screen 0 1280x800x24" "$bin" --smoke "--renderer=$renderer")
  else
    echo "smoke: no display and no xvfb-run (apt install xvfb xauth)" >&2; return 1
  fi
  "${run[@]}" | tee "$out"
  test -s "$out"
  grep -q "^{\"host\": .*\"renderer\": \"$expect\"" "$out" || {
    echo "smoke: expected the $expect renderer (--renderer=$renderer)" >&2; return 1
  }
}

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
  cat >"$stage/README.txt" <<'RUNEOF'
Stavro Graphics M0 demo (Linux, x86_64)

Run it (no Rust, no build, no fonts to install):

    ./stavro-graphics-demo                  open the window
    ./stavro-graphics-demo --smoke          scripted window run, prints timings
    ./stavro-graphics-demo --export-pdf out.pdf    write the Letter print sheet
    ./stavro-graphics-demo --motion-check   the M2 animation checks, headless
    ./stavro-graphics-demo --viewport-check the M3 viewport checks, headless
    ./stavro-graphics-demo --paths-check    the M4 vector path checks, headless
    ./stavro-graphics-demo --images-check   the M5 image and offscreen checks, headless

In the window: click a word to select it (200 ms fade), press Z to toggle
100% / 125%. Viewport (M3): Ctrl + wheel or a pinch zooms about the pointer
(eased over 200 ms), a wheel notch or the arrow keys scroll, a trackpad or a
drag pans and a flick keeps gliding (a touch catches it), + / - zoom about
the centre, 0 goes back to 100%, I switches eased / immediate.
M4: G eases down to the vector path gallery under the page; 0 comes back.
M5: then J eases to the image board below it; Y slides the cached page, W
edits its annotation, U turns the page cache off and on.
Motion tile (M2): M / N move it +100 / -100 (presses overlap), R reverses,
X cancels, T redirects home, B scale, O opacity, C colour, L switches the
release between eased and velocity; drag the tile and release to throw it.

The fonts are compiled into the binary; fonts/ holds copies and licences.
It needs an X11 or Wayland session and these shared libraries, which every
desktop distribution ships: libc, libfontconfig1, libfreetype6, libX11,
libxkbcommon (and libxkbcommon-x11 on X11). It draws on the GPU through
OpenGL (EGL or GLX, loaded at run time) and falls back to the CPU when GL
is missing or fails; --renderer=cpu forces the CPU, --renderer=gpu refuses
the fallback. On a headless machine run it under a virtual display:
xvfb-run -a ./stavro-graphics-demo --smoke
RUNEOF
  rm -f "$archive" "$pdf"
  tar -C "$work/stage" -czf "$archive" "$name"
  # Extract outside the checkout and run from an unrelated cwd.
  mkdir -p "$work/extract" "$work/cwd"
  tar -C "$work/extract" -xzf "$archive"
  (cd "$work/cwd" && "$work/extract/$name/stavro-graphics-demo" --export-pdf "$pdf" >"$work/placements.json")
  python3 -I "$root/scripts/validate-pdf.py" "$pdf" "$work/placements.json"
  # The bundled ink fixtures, replayed headless by the packaged binary.
  (cd "$work/cwd" && "$work/extract/$name/stavro-graphics-demo" --replay-check)
  # M2: the animation checks (controlled clock), run by the packaged binary.
  (cd "$work/cwd" && "$work/extract/$name/stavro-graphics-demo" --motion-check)
  # M3: the viewport acceptance checks (controlled clock), same binary.
  (cd "$work/cwd" && "$work/extract/$name/stavro-graphics-demo" --viewport-check)
  # M4: the vector path checks; saves this runner's gallery capture and report.
  (cd "$work/cwd" && "$work/extract/$name/stavro-graphics-demo" --paths-check "$m4_dir")
  # M5: the image and offscreen checks; saves the board capture and report.
  (cd "$work/cwd" && "$work/extract/$name/stavro-graphics-demo" --images-check "$m5_dir")
  case "$smoke_json" in /*) ;; *) smoke_json="$root/$smoke_json" ;; esac
  smoke_dir="$(dirname "$smoke_json")"
  app="$work/extract/$name/stavro-graphics-demo"
  if [ "${STAVRO_SMOKE_GPU:-1}" != 0 ]; then
    (cd "$work/cwd" && smoke "$app" "$smoke_json" gpu gpu)
    (cd "$work/cwd" && smoke "$app" "$smoke_dir/smoke-cpu.json" cpu cpu)
    # GPU set-up fails for real (Mesa cannot load a driver): auto falls back.
    (cd "$work/cwd" && GALLIUM_DRIVER=none smoke "$app" "$smoke_dir/smoke-fallback.json" auto cpu)
  else
    (cd "$work/cwd" && smoke "$app" "$smoke_json" cpu cpu)
  fi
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
