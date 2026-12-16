# Stavro revisions to M0

Decisions from Devon and the Stavro manager. Where they conflict with `M0.md`, these take precedence.

## Purpose
The first real user is **Revive Song**: charts with lyrics, chords, section labels and simple notation, drawn and printed. Notivelo is a possible later user (shared ink and page-backdrop painting inside its native views). That is explicitly **not a goal now**: Notivelo keeps native text and CoreGraphics ink.

## Platforms
**Superseded by the roadmap (2026-12-15): Windows, macOS, Linux and web are all required for M0, and a milestone is complete only when all four pass.** iPad stays an extra Apple target. Linux is required again: it has a downloadable runnable app, a window host, a PDF sheet and acceptance checks. The per-target status is in [M0-ACCEPTANCE.md](M0-ACCEPTANCE.md); the milestone list is in [ROADMAP.md](ROADMAP.md). Web is built separately.

## Embedded hosting
Prove the engine hosted **inside native views**: a SwiftUI/UIKit view on iPad and AppKit on Mac (WinUI 3 SwapChainPanel or similar on Windows later), with native toolbars around it. A standalone winit window is fine as a dev harness, but it is not the acceptance target. The Windows and Linux hosts are exactly that: a winit + softbuffer window with software rendering (`stavro-graphics-demo`), verified by a scripted `--smoke` run in CI. Embedding in a WinUI or GTK shell belongs to M11 (native integration).

## Real text
Proportional fonts with proper shaping and kerning (e.g. Skia's text shaping or HarfBuzz) and a text measure API. Include non-Latin lyrics: at least one Spanish line with accents and one Korean line. Chords anchor to exact syllables or characters, and lines wrap to the available width. The monospace `x = 48 + 12*i` fixture may stay as a unit test only.

## Input
Tap, pinch-zoom with focal point, pan, and Apple Pencil (pressure available to the view; coalesced and predicted touches stay in the host), as well as mouse and keyboard.

## Fixture
A short real chart (written for the fixture, not copyrighted) with a title, 2 sections, about 6 lyric lines, chords over syllables and one small staff with the two noteheads. Render at two widths: iPad portrait and Mac window.

## PDF
Keep the same-view-to-PDF export and the cross-platform comparison. Drop the physical print-and-overlay requirement, and trim the very detailed wheel-sample timing spec to a simple ordered-samples test.

## Accessibility
Design hooks so the native host can expose chart text to VoiceOver. M0 needs only the plan, not a full implementation.

## Keep
- The View / Painter / Surface split.
- Skia via `skia-safe`.
- SMuFL Bravura.
- The recorder plus real-render tests.
- Idle with no frames when settled.
- `#![forbid(unsafe_code)]` in the portable crates.

## Workflow
GitHub Actions workflows live in `.github/workflows/`. `m0-desktop.yml` runs the Linux job on push, pull_request and workflow_dispatch; the Windows job (`scripts/windows.ps1`) runs on the same events. macOS lives in `apple.yml` alone (push, pull_request, workflow_dispatch; the repo is public, so hosted macOS minutes are free): it runs `scripts/macos.sh check` and `package` (the native app is the macOS acceptance target) plus the demo PDF and the iPad builds, so `m0-desktop.yml` no longer has a macOS leg. Pushing `.github/workflows/` needs a token with `workflow` scope; the default local gh token lacks it.

## Decisions (recorded 2026-12-14)
- **CI** runs on GitHub-hosted runners (Apple jobs on `macos-15` with Xcode 27 when available). Devon does the live macOS checks; CI only builds, tests and uploads artifacts.
- **The repo will go public.** It is not public yet. Everything committed must be fit to publish: bundled fonts carry their OFL texts, and there are no secrets.
- **iPad** ships through TestFlight with bundle id `com.stavrolabs.graphics.m0` and app name "Stavro Graphics M0" (fallback "Stavro Graphics Lab").
- **Unsafe code** is allowed only in the UniFFI edge crate (generated bindings). All other first-party crates keep `#![forbid(unsafe_code)]`. Third-party unsafe code (Skia, skia-safe) is accepted.
- **Windows in M0** had CI plus PDF only. From 2026-12-15 it also has the winit window host and the scripted smoke run; WinUI hosting is M11 (native integration).
- **The fixture** uses original lyrics written for this project.
- **Flutter** is not being pursued.

## Build vs reuse
Reuse first; write only the glue. Each dependency, its license, and what we therefore do not write:

| Dependency | License | We do not write |
|---|---|---|
| `skia-safe` 0.159 (Skia) | MIT (bindings), BSD-3 (Skia) | A rasterizer, path/clip engine, GPU backend or image encoders. Prebuilt Skia binaries cover Linux, Windows, macOS and iOS (device and simulator). |
| Skia `textlayout` (SkParagraph) + ICU | BSD-3, Unicode | A shaper, line breaker, bidi or font fallback logic. `TextMeasure` is a thin facade over SkParagraph's `visit()` output. |
| HarfBuzz (inside Skia) | MIT ("Old MIT") | Kerning, ligatures or complex-script shaping. Hangul and Latin accents come out of HarfBuzz unchanged. |
| SkPDF (inside Skia) | BSD-3 | A PDF writer, font subsetting or embedding. The PDF `Surface` is SkPDF's canvas; the same painter draws to it. |
| Skia SVG module (`svg` feature, not enabled yet) | BSD-3 | An SVG renderer, should we take Verovio's SVG output (M4 vector paths, M8 typography). |
| Bravura 1.482 | SIL OFL 1.1 (RFN "Bravura") | Music glyphs or their anchor metadata (`Bravura.json` gives stem anchors). |
| Noto Sans, Noto Sans KR (subset) | SIL OFL 1.1 | Text fonts. Subsets are reproducible with `tools/subset-fonts.sh`. |
| UniFFI 0.33.0 (`ffi/`, M0 hosting) | MPL-2.0 | Hand-written C ABI or Swift glue. The only crate allowed to contain (generated) unsafe code. |
| `unicode-segmentation` 1.14 (M8) | MIT or Apache-2.0 | UAX #29 extended grapheme clusters: where a caret may stand and what one Backspace removes (a letter with its combining marks, a Hangul syllable, an emoji ZWJ sequence). SkParagraph reports shaping clusters, which are not graphemes (a ligature is one cluster over several graphemes, a mark shaped in a fallback font can be its own cluster). The caret rules live in the portable crate, which must not depend on Skia, so the boundaries come from a pure-Rust crate that gives the same answer in the wasm build and on every OS. Writing our own break tables would mean tracking Unicode releases by hand. |

**Evaluated, not integrated:**

- **Verovio** (LGPL-3.0, C++; renders MEI/MusicXML/ABC to SMuFL SVG). This is the candidate for real notation (M4 vector paths and M8 typography), drawn through Skia's SVG module. Quick check (2026-12-14):
  - Rust bindings exist: `verovio` / `verovio-sys` 0.3.6 (LGPL-3.0-or-later; `cxx` bridge; vendored Verovio 6.2.1 built from source by `build.rs`; needs a C++20 toolchain; active, last release 2026-07). Older alternatives are `verovioxide` 0.3.0 and the unmaintained `rustovio`.
  - Listed platforms are Linux, macOS and Windows. **iOS is not listed**, so an iOS build would be our own cross-compile of the C++ through `cc`/cxx.
  - **The LGPL is a real concern for iOS.** An App Store/TestFlight app links statically, so LGPL §4 relinking obligations mean shipping object files (or the whole app source) so users can relink. That is doable, especially since the repo goes public, but it needs a deliberate decision. Otherwise Verovio has to run outside the app (pre-rendered SVG assets).
  - Rule: if Verovio integration costs more than hand-placing the two M0 noteheads, M0 stays hand-placed. **For M0 they are hand-placed** from Bravura anchors in the demo.
- **ChordPro parser** (crates.io survey, 2026-12-14). Best candidate: **`chordsketch-chordpro` 0.10.0** (MIT, zero dependencies, actively maintained with 9 releases since 2026-04 and the latest on 2026-12-11; parses ChordPro R6.101 directives except six obsolete ones; the wider project also has Swift/Kotlin bindings).
  - Its sibling renderer crates are partly AGPL. Depend on the parser crate only.
  - Rejected:
    - `chordpro` 0.3.1 (MIT/Apache, unmaintained since 2021).
    - `chordlib` (AGPL-3.0-only, which is incompatible with a permissive app).
  - Not integrated in M0.

**What is ours:** the `View` / `Painter` / `Surface` traits and the small geometry, event and reply types; the `TextMeasure` facade and portable glyph runs; the M8 `Paragraph` caret, hit-test, movement and selection rules over the backend's cluster boxes; the recorder; the Skia `Surface`s and painter glue; native hosting (Swift with AppKit/UIKit through UniFFI; WinUI later); input translation (pinch, keys, clicks into portable events); the demo view; the tests and CI.

## M0 hosting notes (native Apple hosts)
- **Portable input grew two events** (the first step toward M1 stylus and ink). `Event::Pan { delta }` and
  `Event::Stylus(StylusSample { at, pressure, phase })` cover the Revisions
  "Input" list (pan, Apple Pencil pressure). Coalesced touches are flattened
  by the host into ordered samples. Predicted touches stay in the host and
  never reach the view.
- **Accessibility hook.** The demo view returns `text_elements()` (role, text,
  bounds), and the ffi crate passes them on. The native mapping is a stub; the
  plan is in `apple/ACCESSIBILITY.md`.
- **The demo re-wraps on resize** (`FixtureChart::rewrap`), keeping zoom,
  selection, ink and a running fade.
- **One print sheet everywhere.** `stavro_graphics_demo::export` builds the
  PDF for the demo binary, and the ffi crate's `export_pdf` reuses it, so the
  macOS app's PDF is the same sheet as the Linux and Windows ones.
- **The native macOS app is the macOS acceptance target.** The demo binary
  stays the headless exporter and test host. `scripts/macos.sh package`
  produces the app's tar.gz and the app's own headless PDF.
- **Software rendering.** Each frame is drawn on the CPU into RGBA, handed to
  a `CGImage` without copying and set as layer contents. This is allowed for
  M0; Metal is a later step.
- **Swift bindings are committed** and CI checks them for drift
  (see `docs/APPLE.md`).
