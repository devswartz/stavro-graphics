#!/usr/bin/env bash
# Linux workflow for Stavro Graphics M0 (Ubuntu/Debian).
#   ./scripts/linux.sh check    fmt check, clippy -D warnings, locked build, tests
#   ./scripts/linux.sh export   write dist/linux/Stavro-Graphics-M0-linux.pdf and validate it
#   ./scripts/linux.sh package  release build, tar.gz ($STAVRO_ARCHIVE), run the extracted binary
#                               from an unrelated cwd, export + validate the PDF ($STAVRO_PDF),
#                               replay the ink fixtures, run the M2 motion, M3 viewport and M4
#                               path checks (gallery capture + report to $STAVRO_M4, default
#                               dist/linux/m4) and the M5 image checks (board capture + report
#                               to $STAVRO_M5, default dist/linux/m5) and the M6 nested-view
#                               checks (desk capture + report to $STAVRO_M6, default
#                               dist/linux/m6) and the M7 page curl checks (curl captures +
#                               report to $STAVRO_M7, default dist/linux/m7) and the M8 rich
#                               text checks (captures, report and paragraph geometry to
#                               $STAVRO_M8, default dist/linux/m8) and the M9 print checks
#                               (PDFs, PNGs, preview capture and report to $STAVRO_M9,
#                               default dist/linux/m9, validated with poppler),
#                               then run the scripted window (--smoke) under a virtual display
#                               and save its timings to $STAVRO_SMOKE
# Prerequisites: Rust (rustup), a C/C++ toolchain, clang, and poppler-utils
# (pdfinfo, pdffonts, pdftotext, pdftoppm) plus python3 for validation.
# The smoke run needs a display: an existing $DISPLAY, or xvfb-run (xvfb + xauth).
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
m6_dir="${STAVRO_M6:-$root/dist/linux/m6}"
case "$m6_dir" in /*) ;; *) m6_dir="$root/$m6_dir" ;; esac
m7_dir="${STAVRO_M7:-$root/dist/linux/m7}"
case "$m7_dir" in /*) ;; *) m7_dir="$root/$m7_dir" ;; esac
m8_dir="${STAVRO_M8:-$root/dist/linux/m8}"
case "$m8_dir" in /*) ;; *) m8_dir="$root/$m8_dir" ;; esac
m9_dir="${STAVRO_M9:-$root/dist/linux/m9}"
case "$m9_dir" in /*) ;; *) m9_dir="$root/$m9_dir" ;; esac

# Run the scripted window (input replay, two idle seconds, timings). Prints the
# JSON line, writes it to $2, and fails if the app requested any idle frame.
smoke() {
  bin="$1"; out="$2"
  mkdir -p "$(dirname "$out")"
  if [ -n "${DISPLAY:-}" ]; then
    run=("$bin" --smoke)
  elif command -v xvfb-run >/dev/null; then
    run=(xvfb-run -a -s "-screen 0 1280x800x24" "$bin" --smoke)
  else
    echo "smoke: no display and no xvfb-run (apt install xvfb xauth)" >&2; return 1
  fi
  "${run[@]}" | tee "$out"
  test -s "$out"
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
    ./stavro-graphics-demo --nested-check   the M6 nested-view checks, headless
    ./stavro-graphics-demo --curl-check     the M7 page curl checks, headless
    ./stavro-graphics-demo --text-check     the M8 rich text checks, headless
    ./stavro-graphics-demo --print-check DIR  the M9 print checks; saves the
                                            page PDFs (Letter, A4), overlay
                                            sheets and PNGs to DIR

In the window: click a word to select it (200 ms fade), press Z to toggle
100% / 125%. Viewport (M3): Ctrl + wheel or a pinch zooms about the pointer
(eased over 200 ms), a wheel notch or the arrow keys scroll, a trackpad or a
drag pans and a flick keeps gliding (a touch catches it), + / - zoom about
the centre, 0 goes back to 100%, I switches eased / immediate.
M4: G eases down to the vector path gallery under the page; 0 comes back.
M5: then J eases to the image board below it; Y slides the cached page, W
edits its annotation, U turns the page cache off and on.
M6: then D eases to the desk of nested views: a zoomable chart (drag, wheel,
+ - 0 and arrows once clicked), a drawing area, a second page preview and a
floating note (drag it, tap to recolour). F slides the page and its
children; Escape clears focus.
M7: then K eases to the book below the desk: drag the right page's edge or
corner (mouse, pen or finger) over the spine to turn it, the left page back
to turn back; let go to finish or cancel, grab it again while it moves.
Q / A turn forward / back.
M8: then 8 eases to the text card below the book: click between characters,
drag or Shift+click to select (across lines and the right-to-left block),
arrows / Home / End move (Shift extends), type, Backspace / Delete,
Ctrl+Z / Ctrl+Shift+Z undo and redo, Ctrl+A selects all, Escape leaves.
M9: 9 eases to the annotated page card below the text card; Ctrl+P opens
the print preview at actual size (+ / - zoom, 0 actual size, a pinch or
Ctrl + wheel zooms about the pointer, drag or scroll pans, A switches
Letter / A4, Escape or Ctrl+P closes). To print, use --print-check DIR and
print m9-letter.pdf (or m9-a4.pdf) and the overlay sheet at Actual size.
Motion tile (M2): M / N move it +100 / -100 (presses overlap), R reverses,
X cancels, T redirects home, B scale, O opacity, C colour, L switches the
release between eased and velocity; drag the tile and release to throw it.

The fonts are compiled into the binary; fonts/ holds copies and licences.
It needs an X11 or Wayland session and these shared libraries, which every
desktop distribution ships: libc, libfontconfig1, libfreetype6, libX11,
libxkbcommon (and libxkbcommon-x11 on X11). On a headless machine run it
under a virtual display: xvfb-run -a ./stavro-graphics-demo --smoke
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
  # M6: the nested-view checks; saves the desk capture and report.
  (cd "$work/cwd" && "$work/extract/$name/stavro-graphics-demo" --nested-check "$m6_dir")
  # M7: the page curl checks; saves the curl captures and report.
  (cd "$work/cwd" && "$work/extract/$name/stavro-graphics-demo" --curl-check "$m7_dir")
  # M8: the rich text checks; saves the text captures, report and geometry.
  (cd "$work/cwd" && "$work/extract/$name/stavro-graphics-demo" --text-check "$m8_dir")
  # M9: the print checks; saves the PDFs, PNGs and report, then poppler
  # reopens and measures them.
  (cd "$work/cwd" && "$work/extract/$name/stavro-graphics-demo" --print-check "$m9_dir" >/dev/null)
  python3 -I "$root/scripts/validate-print.py" "$m9_dir" "$m9_dir/poppler-check.json"
  case "$smoke_json" in /*) ;; *) smoke_json="$root/$smoke_json" ;; esac
  (cd "$work/cwd" && smoke "$work/extract/$name/stavro-graphics-demo" "$smoke_json")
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
