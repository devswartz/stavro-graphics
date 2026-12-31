# SDK handoff

What the Stavro Graphics SDK 0.3.0 offers, where it works, and how each requirement was checked. How each step was done is in the [requirements map](REQUIREMENTS-MAP.md).

**Not finished.** Open: a GPU route on Apple systems, every check on Apple hardware, and every screen reader. On one PC a cold launch of the demo is [over its memory limit](#two-measurements).

## What was tested

| | |
| --- | --- |
| Revision | `c7161e1c908b345435bac70281102932f0915ec2`. Later commits keep one live GL context per thread in the desktop windows (`GlWindow`, not part of the SDK) and correct these documents |
| Packages | `stavro-graphics-sdk`, `stavro-graphics` and `stavro-graphics-skia`, all 0.3.0, the proposed release for every row below. Nothing is published |
| Artifacts | [Packages run](https://github.com/devswartz/stavro-graphics/actions/runs/53018183945): source crates, compiled bundles, API reference. Each has checksums, commit and toolchain ([how to check](../PACKAGING.md#checksums-and-identity)) |
| CI logs | [Desktop](https://github.com/devswartz/stavro-graphics/actions/runs/53018183943), [Apple](https://github.com/devswartz/stavro-graphics/actions/runs/53018183944), [web](https://github.com/devswartz/stavro-graphics/actions/runs/53018184134), [scans](https://github.com/devswartz/stavro-graphics/actions/runs/53018184041): all passed |
| Recovery point (A01) | Commit `485057f349e94a3b6e260380db48e105e4b8eef6`, tagged `sdk-extraction-baseline` in the maintainer's clone only. [Record](BASELINE.md) |

To repeat the checks, from a checkout. Every command must exit with 0.

| Name | Command | Expected and observed |
| --- | --- | --- |
| **sdk** | `cargo test --locked -p stavro-graphics -p stavro-graphics-skia -p stavro-graphics-sdk` | All pass, on the CPU |
| **gpu** | `cargo run --locked -p stavro-graphics-demo --example caret_gpu` on Windows or Linux (`xvfb-run -a` without a screen) | "pass" lines for B01 to B06, recording and slide at scales 1, 1.25 and 2, with counters and the driver's name. Passed on a software driver, and on an RTX A2000 ([Platforms](#platforms)). In CI from the compiled SDK, on Linux: **package**, project `window` |
| **package** | The commands under [Proof](../PACKAGING.md#proof-clean-projects) | Clean projects build from the artifacts alone; the SDK's tests run against the compiled bundle |
| **companion** | `packaging/companion.sh` | Companion tests and example pass ([instructions](../../application/README.md)) |
| **web** | `./scripts/web.sh package` with `STAVRO_INSTALL_BROWSER=1` | The page and the SDK's caret, recording and tile fixtures pass in headless Chromium, on WebGL 2 with a software driver |
| **api** | `packaging/check-api.sh`, `python3 packaging/check-backend.py`, `python3 packaging/check-sdk.py` | No API break, no backend type, no companion in the SDK. The last two read files made by `packaging/crates.sh` and `packaging/docs.sh` |

## Platforms

"Build" means that it compiles. "Automated" is a CI run, where any GPU is a software driver. "Device" is a person or program on real hardware.

| Platform | SDK package | Build | Automated | Device | Open or different |
| --- | --- | --- | --- | --- | --- |
| Windows x64 | Source crates, or bundle with `gl` | Yes | SDK tests from the bundle, CPU. Demo on CPU and software GL | **gpu** and demo passed on one RTX A2000 (driver 597.21) at `3522fc5`, `ea7f3e6` and `c634697`, the commit after this revision that has the change to the desktop windows ([results](../DEVICE-RESULTS.md#windows-desktop-pc-2026-12-31-c634697)) | The project `window` is only built in CI, whose Windows machines have no OpenGL 2. Integrated graphics not tried. The bundle needs the dynamic C runtime |
| macOS arm64 | Source crates, or bundle without `gl` | Yes | SDK tests from the bundle, CPU. AppKit demo, CPU | None | Draws with the processor; graphics card drawing is not measured or included. No SDK example shows a window. Presents the whole view |
| Linux x64 | Source crates, or bundle with `gl` | Yes | SDK tests from the bundle, CPU and software GL, and a window. Demo on CPU and software GL | None | Needs fontconfig, FreeType and a C library as new as Ubuntu 24.04's |
| iPadOS | None for the SDK. The Swift package holds the demo | Demo | Demo package tests on a simulator, CPU | None for the SDK | An app links its Rust code as a static library in an XCFramework. Draws with the processor; graphics card drawing is not measured or included. Presents the whole view |
| iOS (iPhone) | **Unsupported** | No | None | None | Same Rust target as iPadOS, but no phone host or test |
| Android | **Unsupported** | No | None | None | No host, build or font check |
| WebAssembly | Source crates, Skia built from source with Emscripten 6.0.9. No `.rlib` bundle | Yes | Demo page on WebGL 2 and CPU, and the SDK fixtures on WebGL 2, in Chromium | Demo page passed in Chrome on that Windows PC, on an earlier build | No worker setup: measuring in the background needs a second module with its own fonts |

On the first three and iPadOS a worker thread makes its own `FontBook` and sends the finished layouts. This is tested on the three desktop systems.

## Using it safely

- **Ownership.** The caller owns surfaces, images, caches and the GL context. Dropping an `Image` lets its surface be reused. `Tiles` and `ByteCache` hold no more than the budget they are given, and `purge_caches` frees the renderer's shared font and glyph caches.
- **Threads.** Layouts, paragraphs, placed runs and `FontSetId` are `Send` and `Sync`. `FontBook`, surfaces, images and recordings stay on the thread that made them. A layout is valid for every `FontBook` with the same `FontSetId`, that is, the same font bytes in the same order; drawn with another, it is refused as `PaintError::StaleFonts`.
- **Backends.** CPU (`RasterSurface`, `RetainedFrame`, `OffscreenPool`), PDF (`PdfDocument`) and, with the feature `gl`, OpenGL or WebGL 2 (`GlSurface`). No GPU is needed for anything but `GlSurface`.
- **CPU fallback.** The same drawing code runs on both, and both support every `Capability`. Differences: antialiased edges and blurred shadows can differ by a few levels, a surface's size limit depends on the driver, and only the GPU can lose its context.
- **When to redraw everything.** After a new surface, size, scale or backdrop, after an error, and after a lost context. `RetainedFrame` and `GlSurface::paint` do so by themselves for a new size, scale or backdrop. After a lost GL context make a new `GlSurface` and `OffscreenPool`, call `Tiles::clear`, and draw again with `Damage::All`. On the GPU `Damage::All` is the right default; `GlSurface::paint` says when a partial frame helps.
- **`unsafe`.** Two functions of the SDK are `unsafe`, the ones that make a `GlSurface`: `new_current`, which finds the GL functions itself, and `with_loader`, needed on Linux. Their `# Safety` sections have the caller's rules: the same context current whenever the surface or its images are used or dropped and, for `with_loader`, the right addresses. Nothing checks them. A Metal surface would need two `unsafe` calls ([proposal](../METAL-PROPOSAL.md)).

**Limitations.** A compiled bundle works with one exact Rust version. In a PDF, layers with filters become pictures at 288 dpi, Bravura is embedded as outlines (Type 3), and page sizes are to the quarter point. There is no SVG output. On the CPU a curve that crosses the edge of a tile may be antialiased a little differently there. Bundled anchors are for Bravura only.

## Old API to new

From `485057f` to 0.3.0. What is not listed keeps its name in `stavro_graphics` and `stavro_graphics_skia`, and is also in `stavro_graphics_sdk`. Reasons and more detail: [changelog](../../CHANGELOG.md). Moving a project: [PACKAGING.md](../PACKAGING.md#from-the-host-crate-to-030).

| At `485057f` | In 0.3.0 |
| --- | --- |
| `stavro_graphics::{View, Event, Reply, Modifiers, dispatch}` | `stavro_application`, same names. To draw only, pass a function the painter |
| `PointerId`, `PointerKind`, `PointerPhase`, `PointerSample`, `Tilt`, `VelocityTracker`, module `pointer` | `stavro_application` |
| Module `access` | `stavro_application::access` |
| `TextEdit`, `TextTarget` | `stavro_application`. Index conversions stay in `text_input` |
| `nest::{Router, Routed, deliver, render_child}` | `stavro_application::nest`. `nest::Placement` stays |
| `Offscreen::render(view, ..)` | `Offscreen::paint(&mut \|p\| .., ..)`, or `stavro_application::render_offscreen` |
| `Paragraph::move_caret`, `Motion` | `stavro_application::caret`. `Paragraph::caret_left` and `caret_right` give the next stop |
| `Viewport::{scroll_easy, scroll_by, fling}` | `stavro_application::scroll`. Without it: `pan_easy`, `pan_by`, `anim::Fling` |
| Module `recording` | The same, with the feature `test-support`. For production: `Recording` |
| `stavro_graphics_skia::skia_safe`, `SkiaPainter`, `SkiaImage` | Private. Use `impl Painter` and `Image` |
| `SkiaOffscreen` | `PoolOffscreen` |
| `GlSurface::with_interface` | `GlSurface::with_loader`, an `unsafe fn` |
| `GlSurface::new_current`, a safe function | The same, an `unsafe fn` |
| `GlSurface::with_context` | None |
| `skia_safe::graphics::purge_all_caches` | `purge_caches` |
| `PdfDocument::new(writer)` | `PdfDocument::new(&mut Vec<u8>)`, or `PdfDocument::write_to(writer, ..)` |
| Literals of `ShapedRun`, `PlacedRun`, `LaidOutLine`, `ParagraphLine` | New fields: `direction`, `fonts`, `ascent`, `descent` |
| `stavro_graphics_host::{DrawingArea, Session, PointerRouter, ..}` | `stavro_application`, from a checkout |

## Requirements

Status words: **available**, **needs exposure**, **needs implementation**, **blocked**. A name in bold in the check column is a command above. "Desktop" is Windows, macOS and Linux.

| ID | Target and backend | API or example | Status | Check and evidence | Remaining work |
| --- | --- | --- | --- | --- | --- |
| A01 | Repository | [BASELINE.md](BASELINE.md) | Available | CI runs listed there | None |
| A02 | Desktop, web, iPad | `application/` | Available | **companion**, desktop, Apple and web logs | None |
| A03 | Repository | [README](../../application/README.md) | Available | **api** (`check-sdk.py`) | None |
| S01 | All | [Map](REQUIREMENTS-MAP.md) | Available | The map's steps | None |
| S02 | All | `Painter`, `Offscreen::paint` | Available | **package** (`rust`) | None |
| S03 | All | `stavro_application` | Available | **companion** | None. Smoothing of pen strokes stays in the demo (`chart/src/ink.rs`), as at the baseline, and is not part of the SDK, which draws the paths it is given |
| S04 | Companion hosts | `stavro_application::access` | Available | **companion**; UI Automation and tree checks in the desktop log | [Screen readers](../SCREEN-READERS.md): none run |
| S05 | Companion hosts | `TextEdit`, `TextTarget`, `text_input` | Available | **companion**, **sdk** | Real input methods by hand: none run |
| S06 | All | `Paragraph` | Available | **sdk** | None |
| S07 | All | `nest::Placement` | Available | **sdk**, **companion** | None |
| S08 | All | `Viewport`, `anim` | Available | **sdk** | None |
| S09 | Desktop, web, iPad | `demo/`, `application/examples/embed.rs` | Available | Desktop, Apple and web logs, **api** | None |
| S10 | CPU, OpenGL | `Recording`, `test-support` | Available | **sdk** (`recording`), **gpu** | None |
| S11 | All | `stavro-graphics-sdk` | Available | **api** (`check-backend.py`), **package** | None. `GlSurface::new_current` and `with_loader` are `unsafe`: [using it safely](#using-it-safely) |
| T01 | All | `FontBook` | Available | **sdk** | None |
| T02 | All | `TextLayout`, `Paragraph`, `TextMeasure` | Available | **sdk** | None |
| T03 | All | `glyph_metrics`, `fonts::bundled::glyph_anchors` | Available | **sdk** | None |
| T04 | Screen, PDF | `PlacedRun::draw` | Available | **sdk** | None |
| T05 | Desktop | `FontSetId`, crate documentation | Available | Compile-time checks in **sdk** | A web worker is not tried |
| T06 | Desktop, CPU | `sdk/tests/worker_text.rs` | Available | **package** (`probes`) | None |
| P01 | Desktop | Compiled bundle | Available | **package** | None. A bundle is a set of `.rlib` files for one target and one compiler version. The macOS one has no `gl`, as planned |
| P02 | Desktop, CPU | `packaging/consumers/two-libraries`; in a window: `packaging/consumers/window` (`show`) | Available | **package** checks pixels and a PDF, and on Linux the frame in a window | None. The window needs `gl`, so macOS has none |
| P03 | Seven targets | [Platforms](#platforms) | Available | That table | iPhone and Android are unsupported |
| R01 | CPU, OpenGL | `OffscreenPool`, `GlSurface::offscreen` | Available | **sdk** (`caret`), **gpu** | None |
| R02 | All | `Damage`, `nest::Placement`, module `work` | Available | **sdk** | None |
| R03 | All | `Damage` | Available | **sdk** | None |
| R04 | CPU, OpenGL, WebGL | `WorkMeter`, `RetainedFrame`, `GlSurface::paint` | Available | **sdk**, **gpu**, web log | Mac and iPad draw with the processor; graphics card drawing there is not measured or included |
| R05 | CPU, OpenGL, WebGL | `Tiles`, `ByteCache` | Available | **sdk** (`tiles`), **gpu**, **web** | None |
| R06 | CPU | [Using it safely](#using-it-safely) | Available | Same fixtures in **sdk** and **gpu** | None |
| R07 | CPU, OpenGL, WebGL | `sdk/tests/caret` | Available | **sdk**, **gpu**, **web**; on Linux from the package (`gpu-probes`) | As R04 on Mac and iPad |
| R08 | CPU, OpenGL | `sdk/tests/slide` | Available | **sdk**, **gpu** | None |
| B01 | CPU, OpenGL, WebGL | `caret` | Available | **sdk**, **gpu**, **web**: no document pass, shaping or glyph run in 100 toggles | None. Glyphs rasterized inside the renderer cannot be counted, only glyph runs |
| B02 | CPU, OpenGL, WebGL | `caret` | Available | **sdk**, **gpu**, **web** | None |
| B03 | CPU, OpenGL, WebGL | `caret` | Available | **sdk**, **gpu**, **web** | None |
| B04 | CPU, OpenGL, WebGL | `caret` | Available | **sdk**, **gpu**, **web** | None |
| B05 | CPU, OpenGL, WebGL | `sdk/tests/tiles` | Available | **sdk**, **gpu**, **web**: recovery counted apart, then B01 again | None |
| B06 | CPU, OpenGL, WebGL | `caret` | Available | **sdk**, **gpu**, **web** | None |
| O01 | Desktop, CPU, PDF | `sdk/tests/output` | Available | **sdk**, **package** (`probes`) | The screen frame is the CPU's; nothing was printed on paper. No SVG |
| D01 | All | This table | Available | This page | None |
| D02 | All | This page, [PACKAGING.md](../PACKAGING.md) | Available | API reference in the packages run | None. Checks not run are under [Platforms](#platforms) |

## Two measurements

They bear on speed and memory, not on correct drawing. Both are from the demo's M10 suite on a Windows PC with an RTX A2000.

- **Open: a cold launch is over its memory limit.** With an empty driver shader cache the worst peak was 192.76 MiB, in a run with the display off, and 192.50 with it on; the limit is 192, and neither it nor the method has changed. The code from `485057f` to `f273c7b1` is not the cause: measured on the same day their medians are 192.20 and 192.11. The cause is probably outside the process, but that is not proven ([what was found](../FIRST-LAUNCH-MEMORY.md#cold-launches-again-2026-12-31)).
- **Fixed: frame time had risen.** Since `ff788c8` each page layout asked for the text direction once more for every run. Medians of the 95th percentile over 6 warm launches each: 4.51 ms at `f273c7b1`, 5.42 at `ea7f3e6`, 4.62 with the fix (`c85eb97`).

Not measured: integrated graphics, a browser on a real GPU since partial frames were added, and all Apple hardware ([what to run](../DEVICE-RESULTS.md#to-measure)).
