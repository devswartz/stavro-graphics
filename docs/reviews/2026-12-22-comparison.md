# Repository comparison (DRAFT: one half only)

> **Status, 2026-12-22: incomplete.** Only `devswartz/stavro-graphics` at `0c09c73` has been reviewed. `scott1717/stavro-graphics-claude` returns 404 to the `devswartz` GitHub account, so it has not been read. This draft therefore makes **no comparison and no recommendation**. Sections B and C are waiting for access or a corrected repository name.

Method: source read at `0c09c73`; CI results taken from GitHub run statuses and the repo's own acceptance docs. `cargo test -p stavro-graphics` was run locally (Linux): 68 passed, 0 failed. No other suite was rerun. LOC are raw line counts, including tests, comments and blanks.

## A. Compare and contrast (this repo's column)

| Criterion | devswartz/stavro-graphics | Other repo |
| --- | --- | --- |
| API design | Small `View`: only `render` is required. `Painter` has 15 required methods, from `fill` to `draw_mesh`, so each addition breaks every backend. `Event` is `#[non_exhaustive]`. (`src/lib.rs`) | not reviewed |
| Architecture | The portable core (`src/`, 7,311 lines) has one direct dependency and no OS or GPU types. The Skia backend is separate (`skia/`). However, `ffi`, `web` and `gtk` all depend on the **demo** crate, and the embeddable `DrawingArea` lives in `demo/src/area.rs`. | not reviewed |
| Platforms, parity | Windows, Linux (winit and GTK 4), macOS (AppKit), web (WebGL 2 and CPU), plus iPad. Layout parity is tested in `demo/tests/parity.rs` and `web/parity/run.mjs`. | not reviewed |
| Correctness, CI | 269 Rust `#[test]`s and 32 Swift tests, plus replay, regression, performance and accessibility suites. All three push workflows passed on `0c09c73`. | not reviewed |
| Performance | Budgets were committed before measurement (`docs/M10-BUDGETS.md`, `docs/M11-BUDGETS.md`), and failures are kept on record. CI has no real GPU. | not reviewed |
| Rendering | SkParagraph and HarfBuzz text, SMuFL Bravura, layout unchanged by pixel density, mostly vector PDF. PDF text extraction drops `fl` and `ff` ligatures; filtered layers are rasterized at 288 dpi. | not reviewed |
| Input | Keyboard, wheel, pinch, pan, touch, pressure and tilt, predicted samples. **No IME composition**; no iPad software keyboard. | not reviewed |
| Accessibility | Portable `AccessTree` (`src/access.rs`) mapped to UIA, AT-SPI, NSAccessibility, UIAccessibility and ARIA. Real screen-reader checks are pending; the Windows menus have UIA gaps. | not reviewed |
| Safety | Core is `forbid(unsafe_code)`. Handwritten unsafe is confined to `edge/win-menu` and `skia/src/desktop_gl.rs`; UniFFI adds generated code. The workflows and `scripts/` contain no `cargo audit`, `cargo deny` or gitleaks step. | not reviewed |
| Dependencies, licensing | 387 packages in `Cargo.lock` (all targets); Skia is pinned at 0.159.0. Font licences are included. There is no LICENSE file, and the README says "All rights reserved". | not reviewed |
| Build, distribution | CI produces a Windows zip, Linux and macOS tar.gz, web zip and PDFs, with a manual TestFlight job. The macOS app and Windows exe are unsigned. | not reviewed |
| Documentation | 3,989 lines directly under `docs/`, with candid known gaps. The README's status paragraph still describes M0 as "in acceptance" although M11 is done. | not reviewed |
| Maintainability | Clear module split and warnings denied in Clippy, but `demo/src` is 33,539 lines, over four times the core. | not reviewed |
| Release engineering | Version 0.1.0, `publish = false`; no git tags, GitHub releases or changelog. | not reviewed |
| New targets | Backends implement `Painter`, `TextMeasure` and `Offscreen`, and a recorder supports headless tests. Reusable host glue would first have to come out of the demo. | not reviewed |
| Adoption cost | High today: Skia binaries, no published crate, no licence grant, and embedding through demo-owned APIs. | not reviewed |

### Strengths

- **The portable boundary is real.** The core builds and tests with no window, GPU or Skia.
- **Breadth is backed by evidence.** Each milestone has an acceptance file with run numbers, and misses are reported as failures.
- **Native integration is deep**, covering menus, accessibility, focus, resource lifecycle and idle behaviour on each target.

### Weaknesses

- **The reusable layer is trapped in the demo.** An app cannot embed the area or use the Swift bindings without the demo's chart code. This is the main adoption blocker.
- **Performance on real hardware is unproven.** Desktop budgets measure the CPU path and web GL runs on SwiftShader. The web GL median missed its 16 ms budget on some runner CPUs before the overdraw cuts (`docs/KNOWN-GAPS.md`).
- **Text editing is incomplete:** no IME composition, hyphenation or Korean `keep-all` line breaking.
- **Every host still repaints the whole view**, and Apple hosts have no GPU path.
- **It is not packaged as a library:** no licence, releases, changelog or automated dependency audit.

## B. Recommendation

Not made. It needs both repositories.

## C. Strengthening plan

Not written, because it depends on B.
