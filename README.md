# Stavro Graphics

A shared Rust drawing library (View / Painter / Surface on Skia) for Stavro's apps. The first user is Revive Song, a worship chord-chart and score app.

**Status:** M0 (visual and typographic parity, see [docs/ROADMAP.md](docs/ROADMAP.md)) is in acceptance. The portable core, Skia backend, ChordPro fixture chart, headless PDF export, Windows and Linux window hosts (winit; Skia on the GPU over OpenGL, with a CPU fallback, see [docs/DESKTOP-GPU.md](docs/DESKTOP-GPU.md)) and the native Apple hosts are written; [docs/M0-ACCEPTANCE.md](docs/M0-ACCEPTANCE.md) lists every roadmap item per target (Windows, macOS, Linux, web) with its evidence. A milestone is complete only when all four targets pass. Native Apple hosts (M0 hosting): an AppKit app and a SwiftUI/UIKit iPad app over a UniFFI crate, verified on an Intel Mac and awaiting the first arm64 CI run ([docs/APPLE.md](docs/APPLE.md)). Logged limitations: [docs/KNOWN-GAPS.md](docs/KNOWN-GAPS.md).

| Crate | Path | Role |
|---|---|---|
| `stavro-graphics` | `.` | Portable traits (`View`, `Painter`, `TextMeasure`), geometry/events, recorder `Surface`. No GPU, no window, `forbid(unsafe_code)`. |
| `stavro-graphics-skia` | `skia/` | Skia raster and SkPDF `Surface`s, `SkiaPainter`, SkParagraph-backed `TextMeasure`, bundled fonts. |
| `stavro-graphics-demo` | `demo/` | The demo views (`ChartView`, the monospace unit-test fixture; `FixtureChart`, the real ChordPro chart), the `stavro-graphics-demo` binary and its tests (public APIs only). |
| `stavro-graphics-ffi` | `ffi/` | UniFFI 0.33 edge crate: `ChartEngine` for Swift hosts. The only crate with (generated) unsafe code; `deny(unsafe_code)`. |
| `stavro-graphics-web` | `web/` | Web host: the same `FixtureChart` compiled to `wasm32-unknown-emscripten`, a canvas page, and the desktop/web layout parity test ([docs/WEB.md](docs/WEB.md)). `forbid(unsafe_code)`. |
| Swift package and apps | `apple/` | `StavroGraphicsKit` (`ChartNSView`, `ChartUIView`, SwiftUI wrapper), the macOS and iPad apps "Stavro Graphics M0" ([apple/README.md](apple/README.md)). |

```sh
cargo test --workspace --locked   # PDF test needs poppler-utils (pdfinfo, pdffonts, pdftotext, pdftoppm)
```

```sh
./scripts/linux.sh check    # fmt, clippy -D warnings, locked build, tests
./scripts/linux.sh package  # release tar.gz, runs the extracted binary and validates its PDF
./scripts/linux.sh export   # dist/linux/Stavro-Graphics-M0-linux.pdf, validated with poppler
stavro-graphics-demo --export-pdf out.pdf   # headless, no display or GPU
./scripts/macos.sh check|build|package|export   # macOS: tests, XCFramework + app, .app tar.gz + PDFs
```

```sh
./scripts/web.sh test      # wasm build + desktop/web layout parity + headless Chromium smoke test (needs emsdk, Node)
./scripts/web.sh package   # the above, then dist/web/stavro-graphics-web.zip
```

```powershell
./scripts/windows.ps1 check    # fmt, clippy -D warnings, locked build, tests (installs poppler via Chocolatey when CI=true)
./scripts/windows.ps1 package  # release .zip, extracts it elsewhere, runs the extracted exe and validates its PDF
./scripts/windows.ps1 export   # dist/windows/Stavro-Graphics-M0-windows.pdf, validated with poppler
```

## Trying the M0 builds

Every push runs CI on GitHub-hosted runners (free for this public repository). Open the run under the **Actions** tab, then the run's **Summary**: each platform links its app and its print PDF as separate downloads (artifact names carry the platform, commit SHA and run attempt). To re-run, open the run and choose **Re-run all jobs** (or **Run workflow** on the workflow page for a fresh one).

The PDFs from one verified source commit are committed under [proofs/](proofs/README.md) with their checksums and printing guide.

### Windows

The demo opens a winit window drawn by Skia on the GPU over OpenGL, falling back to the CPU when no usable GL driver is present (`--renderer=cpu` forces the CPU, `--renderer=gpu` refuses the fallback; [docs/DESKTOP-GPU.md](docs/DESKTOP-GPU.md)); WinUI embedding is M11 (native integration). The zip holds the demo exe and the bundled fonts' licences.

1. Download `stavro-graphics-demo-windows-x86_64-<sha>-r<n>.zip` from the run summary and extract it (right-click, **Extract All**) to a folder outside any checkout.
2. Open PowerShell in that folder: `cd stavro-graphics-demo`.
3. Open the window with `.\stavro-graphics-demo.exe` (click a word to select it, **Z** toggles 100% / 125%, **Ctrl + wheel** or a pinch zooms about the pointer, a wheel notch or an arrow key scrolls, a trackpad or a drag pans and flings, **+** / **-** zoom, **0** goes home, **I** switches eased / immediate, **G** eases down to the M4 vector path gallery under the page, then **J** to the M5 image board below it, where **Y** slides the cached page, **W** edits its annotation and **U** turns the page cache off and on), or write the print sheet: `.\stavro-graphics-demo.exe --export-pdf C:\Users\you\Desktop\sheet.pdf` (an absolute path). It prints the page placements as one JSON line and needs no GPU or display.
4. If Windows SmartScreen warns about the unsigned exe, choose **More info**, then **Run anyway**. If the exe reports a missing `VCRUNTIME140.dll`, install the Microsoft Visual C++ Redistributable (x64).

Print the PDF on US Letter, portrait, **Actual size (100%)**; the upper staff is 4.5 in and the lower 5.625 in.

### Linux (x86_64)

Download `stavro-graphics-demo-linux-x86_64-<sha>-r<n>.tar.gz` from the run summary and extract it anywhere. Run `./stavro-graphics-demo` in an X11 or Wayland session; no Rust and no font installation are needed (the fonts are embedded and also shipped under `fonts/`). `README.txt` in the archive lists the input and the few shared libraries it uses. `./stavro-graphics-demo --smoke` replays a scripted session and prints the active renderer (GPU over OpenGL, or the CPU fallback), frame times, memory and the idle-frame count (run it under `xvfb-run -a` on a headless machine; `--renderer=cpu` or `--renderer=gpu` picks the renderer).

### macOS app (unsigned)

Download `Stavro-Graphics-M0-macos-arm64-<sha>-r<n>.tar.gz` from the **Stavro Graphics Apple** run summary (Apple silicon only) and double-click it to extract "Stavro Graphics M0.app". The app is unsigned, so Gatekeeper blocks it ("damaged" or "cannot verify the developer"). Either:

- right-click (or Control-click) the app, choose **Open**, then **Open** in the dialog; or
- clear the quarantine flag in Terminal: `xattr -dr com.apple.quarantine "Stavro Graphics M0.app"`, then open it normally.

If macOS 15 or later offers no **Open** in the dialog, use **System Settings > Privacy & Security > Open Anyway**.

### Web (browser)

The chart runs in the browser from the same Rust source (View, layout, fonts and sample content), compiled to WebAssembly. Details, parity numbers and tolerances: [docs/WEB.md](docs/WEB.md).

1. Download `stavro-graphics-web-<sha>-r<n>.zip` from the **Stavro Graphics M0 · web** run summary and extract it.
2. Serve the folder over HTTP (browsers do not load WebAssembly from `file://`): `python3 -m http.server 8000` in that folder, then open <http://localhost:8000/>.
3. Click or tap a word to select it (200 ms fade), ctrl-wheel or pinch to zoom about the pointer (eased over 200 ms), wheel notches and arrow keys scroll, trackpad scroll or a drag pans (a flick glides; a touch catches it), + / - zoom, 0 goes home, I switches eased / immediate, G eases down to the M4 vector path gallery under the page, J on to the M5 image board (Y slides the cached page, W edits its annotation, U turns the cache off and on), Z toggles 100%/125%. Resizing the window re-wraps the chart; browser zoom and high-density displays change only the pixel density, never the layout.

CI: `.github/workflows/web.yml` (the web ZIP and the parity test on every push and pull request), `.github/workflows/m0-desktop.yml` (Linux and Windows on every push and pull request) and `.github/workflows/apple.yml` (the macOS app, demo PDF and iPad builds on every push).

The fixture chart is `assets/fixture/chart.cho` (original ChordPro, parsed with `chordsketch-chordpro` 0.10.0, parser crate only). The print sheet puts the chart at 100% in the upper region and at 125% with the word "lamp" selected below it on US Letter; the placement is `print_placements` in `demo/src/chart.rs`.

Test images and PDFs are written to `target/test-output/`. Fonts and their licenses are in [assets/fonts](assets/fonts/README.md).

See [CLAUDE.md](CLAUDE.md), [M0.md](M0.md) and [docs/REVISIONS.md](docs/REVISIONS.md) (REVISIONS wins on conflict).

## Copyright

Copyright Stavro. All rights reserved.

The bundled fonts keep their own SIL OFL licences (see [assets/fonts](assets/fonts/README.md)).
