# Stavro Graphics

A shared Rust drawing library (View / Painter / Surface on Skia) for Stavro's apps. The first user is Revive Song, a worship chord-chart and score app.

**Status:** portable core (M1), Skia backend (M2), the ChordPro fixture chart (M3) and the headless PDF export (M4) are done. Native Apple hosts (M5) are written: an AppKit app and a SwiftUI/UIKit iPad app over a UniFFI crate, verified on an Intel Mac and awaiting the first arm64 CI run ([docs/APPLE.md](docs/APPLE.md)). Logged limitations: [docs/KNOWN-GAPS.md](docs/KNOWN-GAPS.md).

| Crate | Path | Role |
|---|---|---|
| `stavro-graphics` | `.` | Portable traits (`View`, `Painter`, `TextMeasure`), geometry/events, recorder `Surface`. No GPU, no window, `forbid(unsafe_code)`. |
| `stavro-graphics-skia` | `skia/` | Skia raster and SkPDF `Surface`s, `SkiaPainter`, SkParagraph-backed `TextMeasure`, bundled fonts. |
| `stavro-graphics-demo` | `demo/` | The demo views (`ChartView`, the M0 monospace fixture; `FixtureChart`, the real ChordPro chart), the `stavro-graphics-demo` binary and its tests (public APIs only). |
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

### Windows (CI plus PDF only in M0)

There is no native Windows window yet; WinUI hosting is M1. The zip holds the demo exe and the bundled fonts' licences.

1. Download `stavro-graphics-demo-windows-x86_64-<sha>-r<n>.zip` from the run summary and extract it (right-click, **Extract All**) to a folder outside any checkout.
2. Open PowerShell in that folder: `cd stavro-graphics-demo`.
3. Write the print sheet: `.\stavro-graphics-demo.exe --export-pdf C:\Users\you\Desktop\sheet.pdf` (an absolute path). It prints the page placements as one JSON line and needs no GPU or display.
4. If Windows SmartScreen warns about the unsigned exe, choose **More info**, then **Run anyway**. If the exe reports a missing `VCRUNTIME140.dll`, install the Microsoft Visual C++ Redistributable (x64).

Print the PDF on US Letter, portrait, **Actual size (100%)**; the upper staff is 4.5 in and the lower 5.625 in.

### macOS app (unsigned)

Download `Stavro-Graphics-M0-macos-arm64-<sha>-r<n>.tar.gz` from the **Stavro Graphics Apple** run summary (Apple silicon only) and double-click it to extract "Stavro Graphics M0.app". The app is unsigned, so Gatekeeper blocks it ("damaged" or "cannot verify the developer"). Either:

- right-click (or Control-click) the app, choose **Open**, then **Open** in the dialog; or
- clear the quarantine flag in Terminal: `xattr -dr com.apple.quarantine "Stavro Graphics M0.app"`, then open it normally.

If macOS 15 or later offers no **Open** in the dialog, use **System Settings > Privacy & Security > Open Anyway**.

### Web (browser)

The chart runs in the browser from the same Rust source (View, layout, fonts and sample content), compiled to WebAssembly. Details, parity numbers and tolerances: [docs/WEB.md](docs/WEB.md).

1. Download `stavro-graphics-web-<sha>-r<n>.zip` from the **Stavro Graphics M0 · web** run summary and extract it.
2. Serve the folder over HTTP (browsers do not load WebAssembly from `file://`): `python3 -m http.server 8000` in that folder, then open <http://localhost:8000/>.
3. Click or tap a word to select it (200 ms fade), ctrl-wheel or pinch to zoom, press Z to toggle 100%/125%, scroll or drag to pan. Resizing the window re-wraps the chart; browser zoom and high-density displays change only the pixel density, never the layout.

CI: `.github/workflows/web.yml` (the web ZIP and the parity test on every push and pull request), `.github/workflows/m0-desktop.yml` (Linux and Windows on every push and pull request) and `.github/workflows/apple.yml` (the macOS app, demo PDF and iPad builds on every push).

The fixture chart is `assets/fixture/chart.cho` (original ChordPro, parsed with `chordsketch-chordpro` 0.10.0, parser crate only). The print sheet puts the chart at 100% in the upper region and at 125% with the word "lamp" selected below it on US Letter; the placement is `print_placements` in `demo/src/chart.rs`.

Test images and PDFs are written to `target/test-output/`. Fonts and their licenses are in [assets/fonts](assets/fonts/README.md).

See [CLAUDE.md](CLAUDE.md), [M0.md](M0.md) and [docs/REVISIONS.md](docs/REVISIONS.md) (REVISIONS wins on conflict).

## Copyright

Copyright Stavro. All rights reserved.

The bundled fonts keep their own SIL OFL licences (see [assets/fonts](assets/fonts/README.md)).
