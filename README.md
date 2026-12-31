# Stavro Graphics

A shared Rust drawing library (View / Painter / Surface on Skia) for Stavro's apps. The first user is Revive Song, a worship chord-chart and score app.

**Status:** the roadmap's milestones M0 to M11 are implemented and checked in CI on Windows, macOS, Linux and web, plus iPad builds ([docs/ROADMAP.md](docs/ROADMAP.md)). Hands-on checks on real hardware are still pending; each `docs/M<n>-ACCEPTANCE.md` lists them. M11 (native integration) passes every judged CI row ([docs/M11-ACCEPTANCE.md](docs/M11-ACCEPTANCE.md)) and shipped to TestFlight as build 149. GPU rendering on Windows and Linux came after it ([docs/DESKTOP-GPU.md](docs/DESKTOP-GPU.md)). The current version is 0.3.0, not yet released; 0.1.0 is the last release ([CHANGELOG.md](CHANGELOG.md)). To use the SDK, the crates `stavro-graphics` and `stavro-graphics-skia`, in another project: [docs/PACKAGING.md](docs/PACKAGING.md). Logged limitations: [docs/KNOWN-GAPS.md](docs/KNOWN-GAPS.md).

| Host | Where | Rendering |
|---|---|---|
| Windows | `demo/` (winit window, native Win32 menus, UI Automation) | Skia on OpenGL with a CPU fallback |
| Linux | `gtk/` (GTK 4 application); also the `demo/` winit window | GTK host: Skia CPU raster shown through GSK. winit: Skia on OpenGL with a CPU fallback |
| macOS and iPad | `apple/` (AppKit app, SwiftUI/UIKit app) | Skia CPU raster |
| Web | `web/` (wasm) | Skia on WebGL 2 with a CPU fallback |

| Crate | Path | Role |
|---|---|---|
| `stavro-graphics` | `.` | Portable traits (`Painter`, `TextMeasure`), geometry, text, images, animation maths; with the feature `test-support`, the recorder `Surface`. No GPU, no window, `forbid(unsafe_code)`. |
| `stavro-graphics-skia` | `skia/` | The renderer: Skia raster and SkPDF `Surface`s, SkParagraph-backed `TextMeasure`, bundled fonts. |
| `stavro-graphics-sdk` | `sdk/` | What an application depends on: the two crates above in one, with neutral names ([README](sdk/README.md)). |
| `stavro-graphics-host` | `host/` | **Not part of the library, not packaged.** Adapter without code of its own: re-exports the host support of `stavro-application` under its older paths. `forbid(unsafe_code)`. |
| `stavro-application` | `application/` | **Experimental, not part of the library, not packaged** ([README](application/README.md)). The interactive side, with no window system: `View` with its input, accessibility and text-input types, `DrawingArea` (a view as one embeddable control), `Session` (scheduling) and `PointerRouter`. `forbid(unsafe_code)`. Smallest use: `cargo run -p stavro-application --example embed`. |
| `stavro-graphics-chart` | `chart/` | Part of the demo application, not of the library: the demo views (`ChartView`, the monospace unit-test fixture; `FixtureChart`, the real ChordPro chart), the cards, the command catalog, `ChartArea` and the check suites. Every demo host shows it. `forbid(unsafe_code)`. |
| `stavro-graphics-demo` | `demo/` | The `stavro-graphics-demo` binary (the winit window and the headless command line) and its tests (public APIs only). |
| `stavro-graphics-ffi` | `ffi/` | UniFFI 0.33 edge crate: `ChartEngine` for Swift hosts. Its generated scaffolding contains unsafe code; `deny(unsafe_code)`. Handwritten unsafe operations are in `edge/win-menu` and `skia/src/desktop_gl.rs`. The unsafe constructors of `GlSurface` are called in `web/src/web.rs`, `packaging/consumers/window`, `packaging/consumers/rust` and the tests in `skia/src/gl.rs`. |
| `stavro-graphics-gtk` | `gtk/` | The GTK 4 host (Linux). Not a default workspace member; needs `libgtk-4-dev`. `forbid(unsafe_code)`. |
| `stavro-win-menu` | `edge/win-menu/` | Attaches the native Windows menus; holds the `unsafe` calls that needs. |
| `stavro-graphics-web` | `web/` | Web host: the same `FixtureChart` compiled to `wasm32-unknown-emscripten`, a canvas page, and the desktop/web layout parity test ([docs/WEB.md](docs/WEB.md)). `deny(unsafe_code)` in the browser build, for the three calls that make a WebGL surface; `forbid(unsafe_code)` elsewhere. |
| Swift package and apps | `apple/` | Companion demo artifact, not part of the SDK: `StavroGraphicsKit` (`ChartNSView`, `ChartUIView`, SwiftUI wrapper), the macOS and iPad apps "Stavro Graphics M0" ([apple/README.md](apple/README.md)). |

Ownership: the library is the core crate and its Skia backend, offered together as `stavro-graphics-sdk`; `stavro-application` is an experimental companion beside it, and `stavro-graphics-host` re-exports it; the demo application is `stavro-graphics-demo` and `stavro-graphics-chart`. The library never depends on the companion or the demo application, and the core, companion and host crates contain no music or chart code. The `ffi`, `web` and `gtk` hosts use the library, the companion and the chart crate, not the `demo` crate. They, the chart and the demo import the interactive types from `stavro_application`.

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

## Trying the builds

Every push runs CI on GitHub-hosted runners (free for this public repository). The artifacts hang off each run, not a release, and GitHub deletes them after 90 days. Open the run under the **Actions** tab, then the run's **Summary**: each platform links its app and its print PDF as separate downloads (artifact names carry the platform, commit SHA and run attempt). To re-run, open the run and choose **Re-run all jobs** (or **Run workflow** on the workflow page for a fresh one).

The PDFs from one verified source commit are committed under [proofs/](proofs/README.md) with their checksums and printing guide.

### Windows

The demo opens a winit window drawn by Skia on the GPU over OpenGL, falling back to the CPU when no usable GL driver is present (`--renderer=cpu` forces the CPU, `--renderer=gpu` refuses the fallback; [docs/DESKTOP-GPU.md](docs/DESKTOP-GPU.md)); From M11 the window has native Win32 menus and a UI Automation tree. The zip holds the demo exe and the bundled fonts' licences.

1. Download `stavro-graphics-demo-windows-x86_64-<sha>-r<n>.zip` from the run summary and extract it (right-click, **Extract All**) to a folder outside any checkout.
2. Open PowerShell in that folder: `cd stavro-graphics-demo`.
3. Open the window with `.\stavro-graphics-demo.exe` (click a word to select it, **Z** toggles 100% / 125%, **Ctrl + wheel** or a pinch zooms about the pointer, a wheel notch or an arrow key scrolls, a trackpad or a drag pans and flings, **+** / **-** zoom, **0** goes home, **I** switches eased / immediate, **G** eases down to the M4 vector path gallery under the page, then **J** to the M5 image board below it, where **Y** slides the cached page, **W** edits its annotation and **U** turns the page cache off and on), or write the print sheet: `.\stavro-graphics-demo.exe --export-pdf C:\Users\you\Desktop\sheet.pdf` (an absolute path). It prints the page placements as one JSON line and needs no GPU or display.
4. If Windows SmartScreen warns about the unsigned exe, choose **More info**, then **Run anyway**. If the exe reports a missing `VCRUNTIME140.dll`, install the Microsoft Visual C++ Redistributable (x64).

Print the PDF on US Letter, portrait, **Actual size (100%)**; the upper staff is 4.5 in and the lower 5.625 in.

### Linux (x86_64)

Download `stavro-graphics-demo-linux-x86_64-<sha>-r<n>.tar.gz` from the **Stavro Graphics M0** run summary and extract it anywhere. Run `./stavro-graphics-demo` in an X11 or Wayland session; no Rust and no font installation are needed (the fonts are embedded and also shipped under `fonts/`). `README.txt` in the archive lists the input and the few shared libraries it uses. `./stavro-graphics-gtk` in the same folder opens the GTK 4 application (GTK 4.14 or later). `./stavro-graphics-demo --smoke` replays a scripted session and prints the active renderer (GPU over OpenGL, or the CPU fallback), frame times, memory and the idle-frame count (run it under `xvfb-run -a` on a headless machine; `--renderer=cpu` or `--renderer=gpu` picks the renderer).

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

### iPad (TestFlight)

The iPad app is uploaded to TestFlight only by starting the Apple workflow by hand ([docs/APPLE.md](docs/APPLE.md)). Build 149 is the M11 build.

### Measuring a device

Every build has a benchmark that reports the performance budgets with what the machine is. The commands, the results so far and the devices still to measure are in [docs/DEVICE-RESULTS.md](docs/DEVICE-RESULTS.md).

### CI

`.github/workflows/scans.yml` runs the dependency audit and secret scan on every push and pull request. `.github/workflows/packages.yml` packages the SDK crates and the compiled SDK, checks their API, documentation and contents, and builds clean projects from them; a separate job checks the companion on Linux, Windows and macOS ([docs/PACKAGING.md](docs/PACKAGING.md)). `.github/workflows/web.yml` (the web ZIP and the parity test on every push and pull request), `.github/workflows/m0-desktop.yml` (Linux and Windows on every push and pull request) and `.github/workflows/apple.yml` (the macOS app, demo PDF and iPad builds on every push).

The fixture chart is `assets/fixture/chart.cho` (original ChordPro, parsed with `chordsketch-chordpro` 0.11.0, parser crate only). The print sheet puts the chart at 100% in the upper region and at 125% with the word "lamp" selected below it on US Letter; the placement is `print_placements` in `chart/src/chart.rs`.

Test images and PDFs are written to `target/test-output/`. Fonts and their licenses are in [skia/assets/fonts](skia/assets/fonts/README.md).

See [CLAUDE.md](CLAUDE.md), [M0.md](M0.md) and [docs/REVISIONS.md](docs/REVISIONS.md) (REVISIONS wins on conflict).

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

The bundled fonts keep their own SIL OFL 1.1 licences (see [skia/assets/fonts](skia/assets/fonts/README.md)). Dependencies keep their own licences.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
