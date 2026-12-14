# Stavro Graphics

A shared Rust drawing library (View / Painter / Surface on Skia) for Stavro's apps. The first user is Revive Song, a worship chord-chart and score app.

**Status:** portable core (M1), Skia backend (M2), the ChordPro fixture chart (M3) and the headless PDF export (M4) are done. Native Apple hosts (M5) are written: an AppKit app and a SwiftUI/UIKit iPad app over a UniFFI crate, verified on an Intel Mac and awaiting the first arm64 CI run ([docs/APPLE.md](docs/APPLE.md)). Logged limitations: [docs/KNOWN-GAPS.md](docs/KNOWN-GAPS.md).

| Crate | Path | Role |
|---|---|---|
| `stavro-graphics` | `.` | Portable traits (`View`, `Painter`, `TextMeasure`), geometry/events, recorder `Surface`. No GPU, no window, `forbid(unsafe_code)`. |
| `stavro-graphics-skia` | `skia/` | Skia raster and SkPDF `Surface`s, `SkiaPainter`, SkParagraph-backed `TextMeasure`, bundled fonts. |
| `stavro-graphics-demo` | `demo/` | The demo views (`ChartView`, the M0 monospace fixture; `FixtureChart`, the real ChordPro chart), the `stavro-graphics-demo` binary and its tests (public APIs only). |
| `stavro-graphics-ffi` | `ffi/` | UniFFI 0.33 edge crate: `ChartEngine` for Swift hosts. The only crate with (generated) unsafe code; `deny(unsafe_code)`. |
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

CI: `.github/workflows/m0-desktop.yml` (Linux on every push, Windows on dispatch) and `.github/workflows/apple.yml` (the macOS app, demo PDF and iPad builds on every push).

The fixture chart is `assets/fixture/chart.cho` (original ChordPro, parsed with `chordsketch-chordpro` 0.10.0, parser crate only). The print sheet puts the chart at 100% in the upper region and at 125% with the word "lamp" selected below it on US Letter; the placement is `print_placements` in `demo/src/chart.rs`.

Test images and PDFs are written to `target/test-output/`. Fonts and their licenses are in [assets/fonts](assets/fonts/README.md).

See [CLAUDE.md](CLAUDE.md), [M0.md](M0.md) and [docs/REVISIONS.md](docs/REVISIONS.md) (REVISIONS wins on conflict).

## Copyright

Copyright Stavro. All rights reserved.

The bundled fonts keep their own SIL OFL licences (see [assets/fonts](assets/fonts/README.md)).
