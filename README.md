# Stavro Graphics

A shared Rust drawing library (View / Painter / Surface on Skia) for Stavro's apps. The first user is Revive Song, a worship chord-chart and score app.

**Status:** portable core (M1) and Skia backend (M2) are done. Native hosts and the fixture chart are not started.

| Crate | Path | Role |
|---|---|---|
| `stavro-graphics` | `.` | Portable traits (`View`, `Painter`, `TextMeasure`), geometry/events, recorder `Surface`. No GPU, no window, `forbid(unsafe_code)`. |
| `stavro-graphics-skia` | `skia/` | Skia raster and SkPDF `Surface`s, `SkiaPainter`, SkParagraph-backed `TextMeasure`, bundled fonts. |
| `stavro-graphics-demo` | `demo/` | The demo `ChartView` and its contract tests (public APIs only). |

```sh
cargo test --workspace --locked   # PDF test needs poppler-utils (pdfinfo, pdffonts, pdftotext, pdftoppm)
```

Test images and PDFs are written to `target/test-output/`. Fonts and their licenses are in [assets/fonts](assets/fonts/README.md).

See [CLAUDE.md](CLAUDE.md), [M0.md](M0.md) and [docs/REVISIONS.md](docs/REVISIONS.md) (REVISIONS wins on conflict).
