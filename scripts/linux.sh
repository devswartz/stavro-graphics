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
#                               on the GPU (--renderer=gpu: Skia Ganesh over GL, Mesa llvmpipe
#                               without a GPU) and on the CPU (--renderer=cpu), and once with GL
#                               broken (GALLIUM_DRIVER=none) to prove the automatic CPU fallback;
#                               saves the GPU run to $STAVRO_SMOKE and the others beside it
#                               (smoke-cpu.json, smoke-fallback.json, and the unjudged
#                               first-launch memory reports, smoke-first-launch-*.json); with GTK 4 present
#                               (pkg-config gtk4; required when STAVRO_GTK=1) the archive
#                               also carries the M11 GTK host, stavro-graphics-gtk
#   ./scripts/linux.sh m11      the M11 checks into $STAVRO_M11 (default dist/linux/m11):
#                               --integration-check and --regression-check (headless), the
#                               GTK host's --smoke under Xvfb at scale 1 and GDK_SCALE=2,
#                               and scripts/linux-a11y.py over AT-SPI; the step summary is
#                               scripts/regression-summary.py over the folder
# Prerequisites: Rust (rustup), a C/C++ toolchain, clang, and poppler-utils
# (pdfinfo, pdffonts, pdftotext, pdftoppm) plus python3 for validation.
# The smoke run needs a display: an existing $DISPLAY, or xvfb-run (xvfb + xauth),
# and for the GPU run an OpenGL driver (Mesa: libgl1-mesa-dri, libegl1, libglx-mesa0).
# Set STAVRO_SMOKE_GPU=0 to skip the GPU run on a machine without GL.
# M11 also needs libgtk-4-dev, xdotool, dbus (dbus-run-session), at-spi2-core,
# python3-gi and gir1.2-atspi-2.0.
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
m11_dir="${STAVRO_M11:-$root/dist/linux/m11}"
case "$m11_dir" in /*) ;; *) m11_dir="$root/$m11_dir" ;; esac

with_gtk() {
  if pkg-config --exists gtk4 2>/dev/null; then return 0; fi
  if [ "${STAVRO_GTK:-}" = 1 ]; then echo "STAVRO_GTK=1 but GTK 4 is missing (apt install libgtk-4-dev)" >&2; exit 1; fi
  return 1
}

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
  # Losing the GL context, or never getting one: the run fails by itself when
  # a check in this line does, so only a missing line is left to catch here.
  # --renderer=cpu asks for no context and prints none.
  [ "$renderer" = cpu ] || grep -q '^{"recovery": {' "$out" || {
    echo "smoke: no recovery line (--renderer=$renderer)" >&2; return 1
  }
}

# That the first-launch report still runs and its options still draw the same
# (docs/FIRST-LAUNCH-MEMORY.md). Its memory figures say nothing about a
# graphics card here: Mesa llvmpipe is a software driver.
first_launch() {
  cargo build --release --locked -p stavro-graphics-demo --example first_launch
  bin="$root/target/release/examples/first_launch"
  run=("$bin")
  [ -n "${DISPLAY:-}" ] || run=(xvfb-run -a -s "-screen 0 1280x800x24" "$bin")
  for o in stock renew+reduced+paths; do
    MESA_SHADER_CACHE_DIR="$work/shaders-$o" "${run[@]}" suite "$o" "$smoke_dir/smoke-first-launch-$o.json" "$work/$o.frames"
  done
  MESA_SHADER_CACHE_DIR="$work/shaders-probe" "${run[@]}" probe 5 "$smoke_dir/smoke-first-launch-probe.json"
  "$bin" compare "$work/stock.frames" "$work/renew+reduced+paths.frames" | tee "$smoke_dir/smoke-first-launch-compare.json"
  python3 -I "$root/scripts/first-launch.py" self-test
  python3 -I "$root/scripts/cold-create.py" self-test
}

# The demo has a Cargo profile of its own (Cargo.toml); its program then goes to
# target/release, where everything here and in CI expects it.
build_demo() {
  cargo build --profile demo --locked -p stavro-graphics-demo
  local target="$root/target"
  mkdir -p "$target/release"
  rm -f "$target/release/stavro-graphics-demo"
  cp "$target/demo/stavro-graphics-demo" "$target/release/"
}

check() {
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets --locked -- -D warnings
  cargo build --workspace --locked
  cargo test --workspace --locked
}

export_pdf() {
  build_demo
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
  build_demo
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  name=stavro-graphics-demo
  stage="$work/stage/$name"
  mkdir -p "$stage" "$(dirname "$archive")" "$(dirname "$pdf")"
  cp target/release/stavro-graphics-demo "$stage/"
  if with_gtk; then
    # M11: the drawing area embedded in a native GTK 4 window.
    cargo build --release --locked -p stavro-graphics-gtk
    cp target/release/stavro-graphics-gtk "$stage/"
  fi
  # Fonts are embedded in the binary; ship them and their licences alongside for redistribution.
  cp -R skia/assets/fonts "$stage/fonts"
  cp LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES "$stage/"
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

M11 (when present): ./stavro-graphics-gtk opens the same chart as a drawing
area inside a native GTK 4 window (header bar, card list, zoom, pen toolbar,
main menu with every command and its shortcut; File > New Window opens
another). It needs GTK 4.14 or later (libgtk-4-1). ./stavro-graphics-gtk
--smoke DIR runs its scripted checks (needs xdotool) and writes
DIR/m11-gtk-linux.json.

The fonts are compiled into the binary; fonts/ holds copies and licences.
Licences: LICENSE-MIT or LICENSE-APACHE (your choice); THIRD-PARTY-NOTICES.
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
  for f in LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES fonts/noto-sans/OFL.txt; do
    test -s "$work/extract/$name/$f" || { echo "archive is missing $f" >&2; exit 1; }
  done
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
  smoke_dir="$(dirname "$smoke_json")"
  app="$work/extract/$name/stavro-graphics-demo"
  if [ "${STAVRO_SMOKE_GPU:-1}" != 0 ]; then
    (cd "$work/cwd" && smoke "$app" "$smoke_json" gpu gpu)
    (cd "$work/cwd" && smoke "$app" "$smoke_dir/smoke-cpu.json" cpu cpu)
    # GPU set-up fails for real (Mesa cannot load a driver): auto falls back.
    (cd "$work/cwd" && GALLIUM_DRIVER=none smoke "$app" "$smoke_dir/smoke-fallback.json" auto cpu)
    first_launch
  else
    (cd "$work/cwd" && smoke "$app" "$smoke_json" cpu cpu)
  fi
  test -s "$archive" && test -s "$pdf"
  echo "Archive: $archive"
  echo "PDF: $pdf"
}

# M11: every check runs and leaves its report even if an earlier one failed;
# the exit status is nonzero if any failed.
m11() {
  build_demo
  cargo build --release --locked -p stavro-graphics-gtk
  demo="$root/target/release/stavro-graphics-demo"
  gtk="$root/target/release/stavro-graphics-gtk"
  rm -rf "$m11_dir"
  mkdir -p "$m11_dir/integration" "$m11_dir/regression" "$m11_dir/gtk-scale1" "$m11_dir/gtk-scale2" "$m11_dir/a11y"
  rc=0
  "$demo" --integration-check "$m11_dir/integration" >"$m11_dir/integration/stdout.txt" || rc=1
  "$demo" --regression-check "$m11_dir/regression" >"$m11_dir/regression/stdout.txt" || rc=1
  # The GTK host in the real main loop, on its own session and accessibility
  # bus, with real X input (XTEST through xdotool). The screen is large
  # enough for the window at GDK_SCALE=2.
  xvfb=(xvfb-run -a -s "-screen 0 3200x2400x24")
  # Mesa's disk shader cache, controlled: a fresh, empty directory for every
  # run, never carried between CI runs (kept out of the uploaded reports).
  # On llvmpipe an empty cache means compiling GSK's shaders inside the first
  # create.
  export MESA_SHADER_CACHE_DIR="$root/target/m11-mesa-shader-cache"
  rm -rf "$MESA_SHADER_CACHE_DIR"
  mkdir -p "$MESA_SHADER_CACHE_DIR"
  # Step 1, its own process: the first create on the empty cache, timed and
  # reported (unjudged; the true cold number). As a side effect it fills the
  # cache. Nothing else runs in it.
  d="$m11_dir/gtk-first-create-empty-mesa-cache"
  mkdir -p "$d"
  echo "M11 GTK: first create on an EMPTY Mesa shader cache ($(du -sk "$MESA_SHADER_CACHE_DIR" | cut -f1) KB), separate process"
  STAVRO_MESA_SHADER_CACHE=empty dbus-run-session -- "${xvfb[@]}" "$gtk" --smoke "$d" --unjudged --first-create-only \
    >"$d/log.txt" 2>&1 || rc=1
  empty_report="$d/m11-gtk-linux-first-create-empty-mesa-cache.json"
  if [ -f "$d/m11-gtk-linux.json" ]; then mv "$d/m11-gtk-linux.json" "$empty_report"; fi
  # Step 2 onward, new processes: the judged smokes, whose first create now
  # runs on the cache step 1 filled (approved departure, Linux GTK only; the
  # row is named for it and carries the empty-cache number beside it).
  export STAVRO_MESA_SHADER_CACHE=populated-by-prior-launch STAVRO_EMPTY_CACHE_REPORT="$empty_report"
  du -sk "$MESA_SHADER_CACHE_DIR" >"$m11_dir/gtk-scale1/mesa-cache-before.txt"
  echo "M11 GTK: judged smokes on the Mesa shader cache populated by that prior launch ($(cut -f1 "$m11_dir/gtk-scale1/mesa-cache-before.txt") KB)"
  dbus-run-session -- "${xvfb[@]}" "$gtk" --smoke "$m11_dir/gtk-scale1" >"$m11_dir/gtk-scale1/log.txt" 2>&1 || rc=1
  GDK_SCALE=2 dbus-run-session -- "${xvfb[@]}" "$gtk" --smoke "$m11_dir/gtk-scale2" >"$m11_dir/gtk-scale2/log.txt" 2>&1 || rc=1
  if [ -f "$m11_dir/gtk-scale2/m11-gtk-linux.json" ]; then
    mv "$m11_dir/gtk-scale2/m11-gtk-linux.json" "$m11_dir/gtk-scale2/m11-gtk-linux-scale2.json"
  fi
  # The same smoke on GSK's Cairo renderer, reported unjudged beside the
  # judged default-renderer runs (the split of each number into Stavro's
  # own work and GSK presentation is in both reports).
  for s in 1 2; do
    d="$m11_dir/gtk-cairo-scale$s"
    mkdir -p "$d"
    GSK_RENDERER=cairo GDK_SCALE=$s dbus-run-session -- "${xvfb[@]}" "$gtk" --smoke "$d" --unjudged >"$d/log.txt" 2>&1 || rc=1
    if [ -f "$d/m11-gtk-linux.json" ]; then
      mv "$d/m11-gtk-linux.json" "$d/m11-gtk-linux-cairo-scale$s.json"
    fi
  done
  # The accessibility bus is a socket in the runtime directory, one per user:
  # a second session (another run on the machine, or the one before still
  # closing) takes it away. This run gets its own (short: socket paths are).
  a11y_runtime="$(mktemp -d /tmp/stavro-a11y.XXXXXX)"
  XDG_RUNTIME_DIR="$a11y_runtime" dbus-run-session -- "${xvfb[@]}" python3 -I "$root/scripts/linux-a11y.py" "$gtk" "$m11_dir/a11y/m11-a11y-linux.json" \
    >"$m11_dir/a11y/log.txt" 2>&1 || rc=1
  rm -rf "$a11y_runtime"
  unset MESA_SHADER_CACHE_DIR STAVRO_MESA_SHADER_CACHE STAVRO_EMPTY_CACHE_REPORT
  for f in "$m11_dir"/gtk-first-create-empty-mesa-cache/log.txt "$m11_dir"/gtk-scale1/log.txt "$m11_dir"/gtk-scale2/log.txt "$m11_dir"/a11y/log.txt; do
    echo "== $f"; grep -E '^(FAIL|smoke:|a11y:)' "$f" || true
  done
  return $rc
}

case "${1:-}" in
  check) check ;;
  export) export_pdf ;;
  package) package ;;
  m11) m11 ;;
  *) echo "usage: $0 {check|export|package|m11}" >&2; exit 2 ;;
esac
