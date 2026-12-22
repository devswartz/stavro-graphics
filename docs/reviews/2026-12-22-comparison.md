# Repository comparison: stavro-graphics and stavro-graphics-claude

**Reviewed on 2026-12-22:** `devswartz/stavro-graphics` at `0c09c73` ("devswartz") and `scott1717/stavro-graphics-claude` at `d376285` ("scott1717").

**Method:** both were read as source. `cargo test -p stavro-graphics` was run for devswartz (68 passed, 0 failed), and its three push workflows are green on `0c09c73`. Nothing in scott1717 was built or run. Its results come from its own documents, whose CI links point to repositories this reviewer cannot open (404). Line counts are raw. Test counts are `#[test]` attributes.

**Scope difference:** scott1717 is an SDK only; its demo ("Lab") and native host are separate repositories that were not available. devswartz holds library, demo and hosts together. Something missing from scott1717 below is missing from the SDK, and may exist in its hosts.

## A. Compare and contrast

| Criterion | devswartz | scott1717 |
| --- | --- | --- |
| API design | Rust traits: `View` needs only `render`; `Painter` has 15 required methods, so each addition breaks every backend (`src/lib.rs`). | C ABI, version 1, with C, C++, Swift and TypeScript bindings. Underneath are packed `[u32; 8]` commands and numeric opcodes (`docs/API.md`). `Painter` is a concrete struct. |
| Architecture | Portable core (7,311 lines, one direct dependency) with a separate Skia backend. But `ffi`, `web` and `gtk` depend on the **demo** crate. | Clean split: portable `crates/drawing` and one `bindings/abi` library. No demo code in the SDK. Hosts own the loop, input and presentation. |
| Platforms, parity | Windows, Linux (winit, GTK 4), macOS, iPad, web. Parity tests: `demo/tests/parity.rs`, `web/parity/run.mjs`. | Windows, macOS, Linux, web, iOS and **Android** packages from one script. Mobile was checked in a simulator and an emulator. |
| Correctness, CI | 269 Rust and 32 Swift tests, plus replay, regression, performance and accessibility suites. Results are visible. | 39 Rust tests, plus C++ and Python checks. Main build jobs run only in another repository, so they skip here; no runs are listed. |
| Performance | Budgets fixed before measurement (`docs/M10-BUDGETS.md`, `docs/M11-BUDGETS.md`). Whole-view repaint. | Damage regions and retained textures. Its records say physical budgets are not agreed; a real Intel GPU trace averaged 48.95 ms on full-surface CPU pan repaints. |
| GPU | Skia on OpenGL (Windows, Linux) and WebGL 2. Apple hosts are CPU-only. | wgpu on DX12, Metal and Vulkan, for composition and meshes. Text, paths and ordinary drawing remain on the CPU. |
| Rendering, text | SkParagraph and HarfBuzz, multi-line, SMuFL. No hyphenation or Korean `keep-all`. | Rustybuzz with bidi and fallback. One paragraph, 4,096 characters, weight 400, wraps at spaces, no emoji sequences. |
| PDF | Multi-page and mostly vector, with real text; `fl`/`ff` drop out of extraction. Filtered layers are 288 dpi images. | One US Letter page. Glyphs are outlines, so there is **no searchable text** (`crates/drawing/src/pdf.rs`). |
| Input | Typed events: keys, wheel, pinch, pan, touch, pressure, tilt, prediction. **No IME.** | Host-owned. The SDK offers hit testing, focus, one captured pointer per tree and viewport maths. No IME or key events. |
| Accessibility | `AccessTree` mapped to UIA, AT-SPI, NSAccessibility, UIAccessibility and ARIA. Screen-reader checks by hand are pending. | None found in the SDK. |
| Safety | Core forbids unsafe. Handwritten unsafe is in two places: `edge/win-menu` and `skia/src/desktop_gl.rs`. | Core forbids unsafe. The ABI crate uses it in four Rust files, plus C (`device.c`). Inputs are bounded and bad batches roll back. |
| Dependencies, licensing | 387 locked packages. **No licence file**; README says "All rights reserved". No audit step. | 185 locked packages, exact pins, bundled third-party notices. No project licence; its notice says private software. |
| Build, distribution | CI builds apps, web zip and PDFs; TestFlight job. Apps for macOS and Windows are unsigned. Not usable as a package. | Per-platform SDK zips, XCFramework and AAR, with checksums, an identity file and a private npm package. |
| Release engineering | 0.1.0, no tags, releases or changelog. | 29 `v0.1.0-dev.*` tags, version manifest, binding-compatibility check, promotion audit. The audit cannot block a direct push. |
| Documentation | 3,989 lines in `docs/`, with candid gaps. README status is stale (M0). | A full API reference with units, ownership and errors. Status history is repeated across several files. |
| Maintainability | Clear modules, but `demo/src` (33,539 lines) is over four times the core. | Small (7,055 Rust lines), but dense, with numeric opcodes and fixed limits (16 layers, 16 nodes, 8,192 commands). |
| New targets | Implement `Painter`, `TextMeasure`, `Offscreen`. Host glue must first leave the demo. | Any language that calls C. A new GPU goes through wgpu. |
| Adoption cost | **High:** Skia, no package, demo-owned embedding API. | **Lower to link**, higher to finish: each app builds its own input, accessibility and editing. Packages are private. |

### devswartz

**Strengths**
- Complete behaviour: input, accessibility, text, printing and native hosts, tested together.
- The strongest evidence: about seven times the Rust tests, visible CI, and budgets that record misses as failures.
- Typed, readable Rust API with little unsafe code.

**Weaknesses**
- The reusable embedding layer is trapped in the demo (`demo/src/area.rs`). This is the main blocker to adoption.
- Every host repaints the whole view, Apple has no GPU path, and real-GPU speed is unproven.
- No IME, licence, package, release or dependency audit. No Android.

### scott1717

**Strengths**
- Already shaped as a product: a stable C ABI, four language bindings, six platform packages and checksums.
- Damage tracking, retained layers and modern GPU presentation are designed in.
- Small, bounded, and strict about who owns memory, scheduling and presentation.

**Weaknesses**
- No accessibility layer, and much narrower text and PDF support.
- Few tests in the repository, and its CI evidence cannot be checked from here.
- The opcode interface and fixed limits will be costly to grow. Most drawing is still on the CPU.

## B. Recommendation

**Move forward with `devswartz/stavro-graphics`, and adopt scott1717's packaging and damage-tracking designs.**

1. **Its gaps are cheaper to close.** It mainly needs extraction, packaging and faster repaint around behaviour that works. scott1717 would need accessibility, richer text, searchable multi-page PDF and a far larger test suite.
2. **It is safer to change.** Its parity, replay, accessibility and performance checks can catch regressions during the refactor.
3. **Its API suits long-term growth.** Typed traits are easier to extend and review than packed commands. A C ABI can be added on top.

**What would change this:** if the immediate need is a small binary SDK for C, C++ or Android apps that already own their input and accessibility, scott1717 is ahead today. Confidence is high on features and tests, and moderate on performance, because neither project has agreed results on real GPUs.

**Before reusing any scott1717 code,** get its owner's written permission; it carries no licence. The plan below needs only the ideas.

## C. Strengthening plan

### Guardrails for every phase

- **Tests:** never fewer than 269 Rust and 32 Swift tests without a stated reason. `demo/tests/parity.rs`, `demo/tests/m0_ops.rs` and `web/parity/run.mjs` stay green.
- **Suites:** `--regression-check`, `--integration-check`, `scripts/validate-pdf.py`, `scripts/validate-print.py`, `scripts/linux-a11y.py` and `scripts/windows-uia.ps1` stay green.
- **Budgets:** no loosening of `docs/M10-BUDGETS.md` or `docs/M11-BUDGETS.md`. Frame median/p95/p99 in ms: desktop 25/50/100, web GL 16/50/100, web CPU 120/200/300, macOS app 33/66/120. Growth stays at or below 8 MB, with 0 idle frames.
- **Boundaries:** the core keeps `forbid(unsafe_code)` and no OS or GPU types. New first-party unsafe needs approval.

### Phases

| Phase | Work | Done when |
| --- | --- | --- |
| **0. Foundations** | Choose a licence. Fix the README status. Add a changelog, a first tag, and dependency-audit and secret-scan steps. | A tagged release builds from CI and both scans run on each push. |
| **1. Free the library** | Move `DrawingArea`, session and pointer routing from `demo` to a host-support crate that takes any `View`. Point `ffi`, `web` and `gtk` at it. | None of the three depends on `demo`, a second tiny app embeds the area, and guardrails show no change. |
| **2. Package it** | Publish versioned crates, a Swift package and a web package, with checksums and an identity file. Add an API reference and compatibility check. Give new `Painter` methods defaults or capability queries. | A clean project on each target uses only the packages. An API break fails CI. |
| **3. Repaint less** | Add dirty rectangles to `Reply`, then partial raster and present per host, with full repaint as fallback. | Partial and full frames match pixel for pixel in replay, a small edit repaints a small area, and budgets hold. |
| **4. Real GPUs** | Add a Metal surface for Apple. Share the desktop GL context. Measure on named devices, including an Intel laptop and an iPad. | Published device results meet budgets, and CPU fallback and context-loss tests pass. |
| **5. Finish text and access** | Add IME on every host, the iPad keyboard, PDF ligature text and Korean `keep-all`. Close the Windows accessibility gaps. | Composition replay tests pass, extracted PDF text matches the source, and screen-reader checks are recorded. |
| **6. Widen reach** | Add a small C ABI over the typed API, then Android, if an app needs them. | A C sample and an Android sample pass the parity fixture. |

**Order:** phases 0 and 1 come first, because everything else is easier once the library stands apart from the demo. Phases 3 and 5 can then run in parallel. Start phase 6 only for a named consumer.
