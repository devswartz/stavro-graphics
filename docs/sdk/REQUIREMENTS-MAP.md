# Requirements map: the drawing SDK and its companion

This maps every requirement of the SDK directive to what the source does today, what is missing, who is affected and which check would prove it. It proposes an order of work. The map itself changes no code and decides nothing. **Steps 2 to 22 have been carried out since it was written** ([Proposed steps](#proposed-steps)); a step without "Done" in that table has not. Decisions 2 to 5 below are made; the others are still the owner's.

Base: `485057f349e94a3b6e260380db48e105e4b8eef6`. When this was written that commit was also the tip of `main`, so the reviewed baseline and the current source do not differ. Line numbers refer to it. Rows A02, A03 and S09 were updated after step 4, which moved the code of `host/` to `application/`; paths under `host/src` elsewhere mean the base. In those rows [test] is `packaging/companion.sh`, which runs `cargo test --locked -p stavro-application -p stavro-graphics-host`, and `packaging/check-sdk.py --self-test`, on Linux x86-64.

Steps 2 and 3 are done since then. Their rows (S02, S07, the seam, the steps) say so and name tests without line numbers. In S02, S07 and the seam [test] is `cargo test --locked -p stavro-graphics -p stavro-graphics-skia`, run after those steps on Linux x86-64; those tests are not among the 223 below. Nothing else was reviewed again.

Step 5 is done too. It changed imports only; its rows (A02, S09, the steps) say so, and [its check](#step-5-no-old-imports-in-the-demo-application) is at the end.

Step 6 is done, as version 0.3.0. It moved no public item of the core or the renderer. Its rows (A02, A03, D02, P01, the seam, conflicts 1, 3 and 4, the steps) say so.

Steps 7 and 8 are done, also within 0.3.0. Rows S02 to S08, A02 and S09 and the steps say so. In rows S03 to S08 [test] is `cargo test --locked` for the core, the renderer, the companion, the adapter and `chart` on Linux x86-64. Source links with line numbers still mean the base.

Steps 9 and 10 are done, also within 0.3.0. Rows S10 and S11, decision 4 and the steps say so. The list of [backend types](#s11-backend-types-in-the-public-api) describes the base.

Steps 11 and 12 are done, also within 0.3.0. Rows A03, S11, P01 to P03, the platform table, decision 1 and the steps say so. [CI] there is the job `bundle-consumer` of `packages.yml`, which has no checkout of this repository. The [findings](#p01-and-p02-what-a-precompiled-rlib-requires) describe the experiments before them.

Steps 13 to 15 are done, also within 0.3.0. Rows T01 to T06 and the steps say so.

## Summary

| Status | IDs, each counted once by its weakest part |
| --- | --- |
| Available: **29** | A01, A02, A03, S02–S11, T01–T06, P01, R01–R03, R08, B02–B04, B06, O01 |
| Needs exposure (it works; an API, a document or an SDK check is missing): **1** | R06 |
| Needs implementation, or a run on hardware or in a browser: **10** | S01, P02, P03, R04, R05, R07, B01, B05, D01, D02 |
| Blocked as a whole: **0** | Blocked parts: R04 and R07 on an Apple GPU (two `unsafe` calls need approval) |

"Needs implementation" often means a small part. Most drawing, text, animation, PDF and cache code already exists; the largest gap is instrumented proof (R07, B).

**P01, the short answer.** A clean Cargo project can use a precompiled SDK, and this was done on Linux x86-64 with the real crates. It works only as a *bundle for one exact compiler and one target*: a set of `.rlib` files and a small source package that points Cargo at them. One self-contained `.rlib` that works with any Rust version is not possible. [Details](#p01-and-p02-what-a-precompiled-rlib-requires).

**The caret steps (16 and 17).** [work] is `sdk/tests/work.rs` and [caret] is `sdk/tests/caret`, both run on Linux x86-64. The same caret checks run on OpenGL with the demo's example `caret_gpu`; it passes on a software driver (Mesa under Xvfb) and, at `3522fc5`, on an NVIDIA RTX A2000 on Windows, together with the demo's GPU smoke run [card]. [slide] is `sdk/tests/slide`, run in both places too. The job `bundle-consumer` also runs all of `sdk/tests` against the compiled SDK on Linux, Windows and macOS, on the CPU. R07 and B01 stay in the third row until they have run on WebGL.

**Recording and tiles (18 and 19).** [recording] is `sdk/tests/recording` and [tiles] is `sdk/tests/tiles`. Both run on the CPU, on Linux x86-64, and on OpenGL in `caret_gpu`, there with a context that is really lost; [card] was before them, so on OpenGL they have run on the software driver only. R05 and B05 stay in the third row until a graphics card has run them, and B05 until WebGL has.

**Biggest risks**

1. The precompiled bundle breaks on every compiler update. Its build script says so and names the right version.
2. A caret over content that is not cached redraws that content on every blink, on every backend. The cure exists (draw the document into an `Image` first), but the consumer has to know it.
3. Moving `View`, `Event` and `Reply` breaks the public API and touches every host. The old paths cannot stay as re-exports, because the core cannot depend on the crate that depends on it.
4. Settled in step 10: Skia types were public in more places than the re-export, including the only GPU constructors ([list](#s11-backend-types-in-the-public-api)).
5. Settled in step 13: after fonts changed, an old measurement was accepted silently and could draw wrong glyphs, because a `FontId` is a bare number.

**Decisions needed**

| # | Question | Recommendation |
| --- | --- | --- |
| 1 | What does P01 mean by "an `.rlib`"? | A bundle per compiler version and target, plus the source crates that ship today as the route for every other toolchain and for WebAssembly. Built so in step 11, for Linux x86-64, Windows x86-64 and macOS arm64. |
| 2 | May `View`, `Event` and `Reply` leave the core, against the wording of `CLAUDE.md`, `M0.md` and `docs/REVISIONS.md`? | Yes. Keep the names, move the interactive trait to `stavro-application`, and have the owner record it where those rules live. **Decided: yes**, recorded in `docs/REVISIONS.md` on 2026-12-30. |
| 3 | Which version carries the breaks? | `0.3.0`, with the API baseline moved after each finished breaking step so the check keeps working. **Decided: so**, since step 6. |
| 4 | How is Skia hidden: remove it from signatures only, or also give consumers one SDK crate with neutral names? | Both: neutral names in a thin SDK crate, Skia types private behind it. **Decided: so**, since step 10: `stavro-graphics-sdk`. |
| 5 | The Swift and npm packages contain the demo chart and the host crate. What are they once the companion is outside the SDK? | Label them companion demo artifacts. Do not present them as the Graphics SDK. **Decided: so**, since step 6. |
| 6 | Is an Apple GPU surface part of the first SDK? | No. Ship the CPU path and list it as a limitation. The two `unsafe` calls stay a separate decision. |
| 7 | Android and iPhone have no host here. What is asked of them? | Report them as unsupported until a compile check exists; no device claims. |
| 8 | Do tests that move to the companion count towards the test minimum? | Yes, count the whole workspace, and remove none. |

## How to read this

Evidence kinds are kept apart:

| Mark | Meaning |
| --- | --- |
| **[src]** | Read in the source. Nothing was run. |
| **[test]** | An automated test that ran for this map: `cargo test --locked -p stavro-graphics -p stavro-graphics-host -p stavro-graphics-skia -p stavro-graphics-chart` on Linux x86-64, rustc 1.100.1. 223 passed, 0 failed, 0 ignored. |
| **[exp]** | A throwaway experiment outside the repository, same machine. Not a maintained check. |
| **[sim]** | Existing code that simulates a condition (a lost context, a synthetic clock). Not run for this map unless also marked [test]. |
| **[build]** | Compiled only. |
| **[device]** | Seen on physical hardware. **This map adds none.** |

A check that is named but not marked is **pending**. "Consumers" means users inside this repository: `host`, `chart`, `demo`, `ffi` (with the Swift package), `web`, `gtk`, `edge/win-menu`, `packaging/consumers`, tests. "Companion" is `stavro-application`. "The first consumer" is the first program expected to use the SDK.

## The map

### Preservation and the companion

| ID | Status | What exists | Gap | Targets and consumers | Check that proves it |
| --- | --- | --- | --- | --- | --- |
| **A01** recovery point | Available | [BASELINE.md](BASELINE.md) records the revision `485057f`, the toolchains, feature flags, test commands, demo results and known failures. The revision equals `main` and there were no pending edits. The tag `sdk-extraction-baseline` is local only; the commit ID is the durable reference. Its evidence is hosted CI runs of that commit, read from their logs: all workflows passed on a branch, and on `main` all but Packages, where a download failed. | Nothing blocks extraction. No physical device has checked this commit. The migration notes, once written, must repeat the tag and commit (D02). | All | Check out the commit and repeat the recorded commands. That repeat is pending; for this map only the four test suites named above were run there. |
| **A02** companion crate | Available | `application/` is `stavro-application`. It holds `DrawingArea`, `Session` and `PointerRouter` with their unchanged tests and the example `embed`, and, since step 7, defines `View`, `Event`, `Reply`, `Modifiers`, `dispatch`, pointers, accessibility, text input and routing [test]. `stavro-graphics-host` is an adapter without code. Platform bridges stay in the demo hosts. | Nothing. Since step 5 the consumers import from the companion. | `host`; `chart`, `demo`, `ffi`, `web`, `gtk` | The 15 host tests pass in the companion [test]. `host/tests/paths.rs` names every path and field of the baseline host, with its type, against the adapter: it does not compile when a re-export is missing [test]. |
| **A03** experimental status | (a) README and dependency direction: available. (b) Distribution: available since step 6 | `application/README.md` says experimental and that the API may change, and lists what is preserved, the gaps, the commands and how to resume. The dependency tree of the core and the renderer is the same as before the crate existed, without it [build]. | Nothing. Neither the companion nor the adapter is packaged any more, and both are `publish = false`. No separate repository, publication, stable API or new features. | `packaging`, CI workflows | `packaging/check-sdk.py`: the shipped files and the dependency tree of the two SDK crates, with every feature, target and dev-dependency, hold no other crate of this repository; each way of putting one back is noticed [test]. `packaging/companion.sh` builds, lints, tests and runs the companion in a CI job of its own on Linux, Windows and macOS [test]. `packaging/bundle.py` refuses to build a precompiled bundle (P01) with any other crate of this repository. |

### Separation

| ID | Status | What exists | Gap | Targets and consumers | Check that proves it |
| --- | --- | --- | --- | --- | --- |
| **S01** map and reuse | (a) Map: available, for review. (b) Extraction: needs implementation | This document. The core has no application concepts; music and app code is in `chart/` [src]. | Missing primitives, each with its affected probe: glyph ink bounds and bearings (T02, T03, T06); font identity (T01, T06); a replayable recording (S10, B05); tiles (R05, B05); repaint counters (R04, R07, B01). Steps 13 to 19 added all of them. Extraction must go in testable steps against A01. | All | Each step below passes against the A01 record. |
| **S02** drawing without `View` | Available since step 7 | Raster, PDF and GL surfaces give a painter with no `View`: `skia/src/raster.rs:68`, `skia/src/pdf.rs:82`, `skia/src/gl.rs:164`. `RetainedFrame::paint` takes a closure (`skia/src/retained.rs:110`). `Damage` uses only geometry (`src/damage.rs:16`) [src]. | `Offscreen::paint` takes a closure and is the only way in; the interactive types are in the companion, with `render_offscreen` for a `View`. [The seam](#s02-the-least-disruptive-seam). | All consumers; the full list is under the seam | A headless program that depends only on core and renderer draws an image offscreen and uses it twice: `skia/tests/offscreen.rs` [test]. `cargo tree` for the renderer shows only the core and `skia-safe` [build]. The core has no input, focus or accessibility code [src]. |
| **S03** input | Available since step 7 | Pointer samples with pressure and tilt, prediction, velocity: `src/pointer.rs:60`, `src/pointer.rs:47`, `src/pointer.rs:112`. Capture: `src/nest.rs:172`, `host/src/pointers.rs:96` [test]. | Done: samples, prediction, velocity, keyboard events and capture are in the companion. Ink geometry such as pressure width stays in the demo. | `chart`, `ffi`, `web`, `gtk`, `demo`, Swift | A pen stroke captured by a child keeps its pressure outside the child's bounds: `application/tests/imports.rs` [test]. It checks the samples, not pixels. |
| **S04** accessibility | Available since step 7 | Tree, nodes and validation: `src/access.rs:304`, `src/access.rs:250`, `src/access.rs:374`. Hosts bridge it to UI Automation, AT-SPI, AppKit and UIKit [src]. | Done: `stavro_application::access`. Glyph and character bounds stay in `Paragraph`. The demo keeps supplying semantics and reading order. | `chart`, `demo`, `ffi`, `gtk`, `host` | A tree is validated and an action routed through the companion: `application/tests/imports.rs` [test]. Real screen-reader sessions are recorded separately; none has been run (`docs/SCREEN-READERS.md`). |
| **S05** text input | Available since step 7 | `TextEdit` and `TextTarget` (`src/text_input.rs:31`, `src/text_input.rs:65`); index conversions (`src/text_input.rs:105`, `src/text_input.rs:114`, `src/text_input.rs:120`) [test]. | Done: `TextEdit` and `TextTarget` are in the companion. The core's `text_input` holds the three offset conversions and no input code. | `chart`, `demo`, `ffi`, `gtk`, `host`, Swift | Composition through a drawing area: `application/tests/area.rs`. The conversions are tested in the core alone [test]. |
| **S06** text geometry | Available since step 8 | Wrapping and shaping (`src/text.rs:37`), grapheme and bidi boundaries, carets, affinity, hit testing, selection rectangles (`src/paragraph.rs:589`, `src/paragraph.rs:651`, `src/paragraph.rs:757`). Round trips on ligatures and mixed direction: `src/paragraph.rs:983`, `src/paragraph.rs:1062`, `skia/tests/paragraph.rs:109` [test]. | Done: `caret_left` and `caret_right` answer the next stop in the core; `Motion` and `move_caret` are in the companion's `caret`. `ParagraphLine` has no ascent or descent, see T02. | `chart`, `demo`, `ffi`, `gtk` | The tests named here. The core's bidi tests walk with the two queries; the companion keeps the movement tests, on scripted and on shaped text [test]. |
| **S07** nesting | Available since step 7 | `Placement`: inverse and forward maps, hit, bounds, damage, clip (`src/nest.rs:53` to `src/nest.rs:134`). | Done: `Router`, `Routed`, `deliver` and `render_child` are in the companion's `nest`, with their tests; `Placement` stays. | `chart`, `host` | Core: child clip, bounds, hit and damage without an event loop: `tests/placement.rs`, and as pixels in `skia/tests/retained.rs` [test]. Companion: the existing capture and focus tests (`src/nest.rs:548`, `src/nest.rs:593`). |
| **S08** motion | Available since step 8 | `Track` with reverse and cancel (`src/anim.rs:302`, `src/anim.rs:421`, `src/anim.rs:450`); `Viewport` (`src/viewport.rs:148`, `src/viewport.rs:211`). Every call takes the caller's `Duration`; nothing reads a clock [src] [test]. | Done: `scroll_easy`, `scroll_by` and `fling` are in the companion's `scroll`; the viewport pans. `anim::Fling`, the decay curve, stays as maths. Gesture mapping and page choice are in the demo. | `chart`, `web`, `ffi` | Core viewport tests with a controlled clock; scroll and fling tests in the companion; the demo's replay fixtures are unchanged [test]. |
| **S09** host demo | (a) Dependency direction: available. (b) Migration: available since step 5 | `stavro-graphics-skia` resolves to six crates (itself, core, `skia-safe`, `skia-bindings`, `bitflags`, `unicode-segmentation`) and neither the companion nor the host, by `cargo tree` on Linux [build]. `chart`, `demo`, `ffi`, `web` and `gtk` import the interactive types from `stavro_application`, and none depends on `stavro-graphics-host` ([check](#step-5-no-old-imports-in-the-demo-application)). `edge/win-menu` uses neither. The Swift bindings are unchanged [build]. | Nothing. | `chart`, `demo`, `ffi`, `web`, `gtk` | The full CI set is green for the demo. |
| **S10** test support and recordings | (a) Fixtures: available, behind the feature `test-support` since step 9. (b) Production recording and replay: available since step 18 | `Recording` (`src/record.rs`) replays every painter call: the same pixels as the drawing code at scales 1, 1.25 and 2, and the same PDF bytes, text included. After an eviction the image is rebuilt from it with the same pixels, and 20 toggles of a caret over that image replay nothing [recording]. Test support: recorder, mock surface, synthetic metrics: `src/recording.rs:127`, `src/recording.rs:214`, `src/recording.rs:290` [test]. | None. Lifetime, transforms, clipping, fidelity and invalidation are described in the module `record`. | `chart` checks, `demo`, `ffi`, `gtk`, `web`, core tests | Record, evict the image, replay and match the pixels. Then a warm overlay update with a replay counter at zero. |
| **S11** private backend | Available since step 10 | Drawing itself needs no Skia type. Measuring, drawing, reuse of an image and PDF export already work from `forbid(unsafe_code)` code [exp]. | No backend type, path or name is in the API of `stavro-graphics-sdk` (`packaging/check-backend.py`, with a negative control). `GlSurface` and `GlError` keep their names: GL is the platform's context, not the renderer. `Image::new` and `backend` stay public for painters and recorders of one's own; the renderer's image type cannot be named. A host passes its own GL loader and sample count to `GlSurface::with_loader`; an existing context cannot be handed over. [What it took](#s11-backend-types-in-the-public-api). | `ffi`, `web`, `demo`; every user of `GlSurface` | An API listing with no backend path; one consumer source built against the CPU and the GPU configuration, in safe Rust. |

### Text and fonts

| ID | Status | What exists | Gap | Targets and consumers | Check that proves it |
| --- | --- | --- | --- | --- | --- |
| **T01** fonts | Available since step 13 | Load bytes, families, faces, and weight and style resolution (`FontBook`, `skia/src/fonts.rs`). `FontBook::id` is made from the bytes and their order; layouts and runs carry it, and one from other fonts is refused when drawn or asked for ink bounds. `FontId` is unchanged. Substitutions: `substitutions` on `TextLayout` and `Paragraph`. Missing glyphs are errors with character and byte. No system fallback. | A layout made by a backend that gives no identity (`fonts: None`), and glyphs passed to the painter by hand, are not checked. | All | `skia/tests/fonts.rs`; `sdk/tests/worker_text.rs`: swap the book and see the stale measurement refused. |
| **T02** positioned text | Available since step 14 | Glyph IDs, positions, clusters, baseline, ascent and descent, run direction; advance, bearings and ink box by `TextMeasure::glyph_metrics`, `ink_bounds` for a run. The crate documentation of `stavro-graphics` says that indices are UTF-8 bytes and that `Paragraph::carets` gives the insertion stops. | None known. | All | `skia/tests/fonts.rs`: every glyph of six bundled fonts against the font's own tables. `sdk/tests/worker_text.rs`: against the pixels. |
| **T03** music glyphs | Available since step 14 | The same metrics for a music glyph; anchors as plain metadata from `fonts::bundled::glyph_anchors`, in staff spaces with y up. Interpretation stays with the caller. | Anchors of the bundled Bravura only. | All | Advances and boxes against Bravura's published metadata; stem anchors against the drawn noteheads. |
| **T04** paint what was measured | Available | `PlacedRun::draw` passes the shaped glyphs on unchanged as one call (`src/text.rs:277`; test `src/text.rs:458`). PDF text extracts as the source text (`skia/tests/pdf.rs:22`) [test]. No second wrap or shape pass. | None in the code. T06 repeats it on screen and PDF. | All | Existing tests, then T06 on screen and PDF. |
| **T05** threads | Available since step 13 | Measured results and what is in them are `Send` and `Sync`; `FontBook` and the surfaces are neither. Each worker makes its own `FontBook` from the same bytes in the same order, and only results move; `FontSetId` shows that both have the same fonts. Documented in the crate. | None known. | Native targets. WebAssembly has no worker setup here | Compile-time assertions in `src/font_data.rs` and `skia/src/fonts.rs`; T06. |
| **T06** text probe | Available since step 15 | `sdk/tests/worker_text.rs`: a worker measures while another thread draws. All the cases asked for, with the bundled fonts, using only `stavro-graphics-sdk`, also from the compiled bundle [CI]. | None on native targets. | Native first; WebAssembly separately | Positions, caret stops and bounds compared with the drawn pixels. |

### Packaging

| ID | Status | What exists | Gap | Targets and consumers | Check that proves it |
| --- | --- | --- | --- | --- | --- |
| **P01** static package | Available since step 11, as a bundle for one toolchain and target. One toolchain-independent file is not possible in Rust | `packaging/bundle.py` makes the bundle for Linux x86-64, Windows x86-64 and macOS arm64, with the toolchain, target, features and crates in `bundle.txt`; use and rebuild rules are in [PACKAGING.md](../PACKAGING.md#the-compiled-sdk). Source crates are packed and tried in a clean project on three systems (`packaging/crates.sh`, the `consumer` job of `packages.yml`), without the companion since step 6. | Nothing for these three targets; `gl` is not in the macOS bundle. [Findings](#p01-and-p02-what-a-precompiled-rlib-requires). | All | `packaging/bundle-consumer.py`: clean projects build from the bundle alone, offline, also with fat LTO; the program needs only system shared libraries; on Linux another compiler gets the bundle's message [CI]. |
| **P02** two libraries, one SDK | (a) Headless: available since step 12. (b) Rendered frame: needs implementation | `packaging/consumers/two-libraries`: one library measures and one draws, with the program's types and one `FontBook`, to pixels and to a PDF, against the compiled SDK [CI]. | A frame in a window (step 17). | Linux, Windows, macOS | The same project with a frame. |
| **P03** platforms | Desktop bundles: available since step 11. The rest needs implementation | [Table](#p03-by-platform). | A support and blocker report for each platform, with its packaging or worker strategy. A cross-build shows compilation only. | All | One row per platform with its own evidence kind. |

### Rendering

| ID | Status | What exists | Gap | Targets and consumers | Check that proves it |
| --- | --- | --- | --- | --- | --- |
| **R01** stable content, moving overlays | Available | `OffscreenPool::raster` and `GlSurface::offscreen` make a CPU or GPU `Image` (`skia/src/offscreen.rs:172`, `skia/src/gl.rs:241`), drawn with opacity, clip and transform in paint order (`src/lib.rs:294`). On the CPU a warm caret over it needs no document drawing [exp]. A document image under a caret and translucent marks, with nested clips, an offset and a zoom, is the fixture of R07 [caret]. | None on the CPU. Drawing directly still replays the document. [Per backend](#r01-and-b01-does-a-warm-overlay-avoid-the-document). | All | R07. |
| **R02** damage geometry | Available | Nested mapping and clipping (`src/damage.rs:77`, `src/damage.rs:89`, `src/nest.rs:128`); outward rounding plus one pixel for antialiasing (`skia/src/retained.rs:62`); old and new extents by `union` (`src/damage.rs:60`) [test]. The documentation of the module `work` says which expansion is the caller's. A margin without the stroke or the shadow is caught, under a turned and scaled child [work]. | None. | CPU, GTK, web CPU | Nested fractional transforms against a full redraw, shadows and strokes included. |
| **R03** disjoint damage | Available | Two rectangles; a third joins the nearest; bad coordinates mean everything (`src/damage.rs:16`, tests `src/damage.rs:171`, `src/damage.rs:184`) [test]. Nothing is discarded. | None for the first caret probe. | All | Existing tests; B04 for more areas. |
| **R04** separate kinds of work | (a) Counters: available. (b) Partial OpenGL and WebGL frames: available; OpenGL also run on a graphics card [card]. (c) Apple hosts: whole view; Apple GPU blocked | `Frame::painted` (`host/src/area.rs:122`) gives repainted pixels. Presentation is partial on GTK, web CPU and Wayland windows (`docs/ROADMAP.md:160`). `WorkMeter` reports changed, repainted, composited and presented pixels apart, for each surface [work]. | `GlSurface::paint` repaints and composites only the damage, from a kept texture; it still copies and presents the whole frame, counted as `copied_pixels` and presented pixels. The desktop demo and the web page use it and report the counters; `web/parity/run.mjs` compares partial WebGL frames with whole ones in a browser. Apple hosts repaint and present the whole view and report none; a graphics card route there needs `unsafe` calls. | `demo`, `web`, `ffi`, Swift | Four counters per frame, checked against known scenes. |
| **R05** bounded caches | (a) Byte-budget cache with statistics: available. (b) Tiles and recovery in the SDK: available on the CPU and a software GL driver since step 19; real GPU pending | `Tiles` (`src/tiles.rs`) paints what is in view under a byte budget and draws directly where a tile is missing. A page of 320 x 4000 units with a budget under half its size: residency stays under the budget, no image is larger than a tile, and the pixels are those of direct drawing after eviction, a cleared or really lost context, an edit, a new zoom and a new size. On OpenGL a blurred shadow may differ from direct drawing by 4 levels of 255 [tiles]. `ByteCache` reports use, misses and evictions (`src/cache.rs:54`, `src/cache.rs:194`) [test]. The demo caches whole pages (`chart/src/doc.rs:74`) and draws a page over 16 MiB directly (`chart/src/doc.rs:76`). | Run `caret_gpu` on a graphics card. On the CPU, a curve or slanted line that crosses a tile's edge may be antialiased differently there than in direct drawing; the module `tiles` says so. The demo still caches whole pages. | All, WebAssembly and iPad memory limits especially | A canvas larger than the budget: residency stays under it, no full-canvas texture, and pixels match after each kind of loss. |
| **R06** CPU fallback | Needs exposure | The same painter draws raster and GL; all capabilities are supported (`skia/tests/render.rs:398`) [test]. A new size, scale or error forces a full redraw (`chart/tests/damage.rs:520`) [test]. The caret fixture passes on both [caret]. | Capability differences and the safe full-redraw path are not documented for SDK users. | All | The same fixtures forced to CPU; captured GPU and CPU frames compared. |
| **R07** instrumented caret | (a) CPU and desktop GPU: available for B01 to B04 and B06 [card]. (b) Web: pending | Partial counters: `OffscreenStats`, `CacheStats`, `PaintCounts` (`src/image.rs:301`), `Frame::painted`. The fixture has its own counters, a retained document and an uncached control [caret]. | Run the fixture on the web, and B05 on a graphics card. | Desktop GPU and CPU, web | B01 to B06 through this fixture. |
| **R08** page under a page | (a) Primitives: available. (b) Fixture: available on the CPU, a software GL driver and a graphics card [card] | `Track` progress, reverse and cancel. The demo's page turn already checks zero page renders during a turn, with an uncached control (`chart/src/curl_check.rs:1016`, `chart/src/curl_check.rs:1063`) [src]. | None. [slide] moves a page over a stationary next page, by drag and by elapsed time on a controlled clock: reverse, cancel, resume, complete, immediate completion, back to idle. No page choice, gesture or reduced-motion policy in the SDK. | All | Done [slide]. Resident pages: zero document repaint for every path; no frame request afterwards. |

### Blink cases

All run through R07. "CPU" below means `RetainedFrame`.

| ID | Status | What exists | Gap | Targets and consumers | Check that proves it |
| --- | --- | --- | --- | --- | --- |
| **B01** warm blink | (a) CPU and desktop GPU: available. (b) WebGL: pending | 100 toggles at scales 1, 1.25 and 2: zero document callbacks and zero glyph runs; 88, 140 and 252 pixels repainted per toggle; the base is byte-identical after hiding [exp]. With the counters, per toggle at the same scales: 72, 120 and 184 pixels repainted for a taller caret, no document pass, no shaping, no glyph run; the page image is composited whole. The control fails [caret], also on a graphics card [card]. | WebGL. | CPU, desktop GPU, WebGL | Premeasured fixture: zero document paint callbacks, drawing replays, shaping calls, glyph rasterizations and document texture rebuilds; identical base page. |
| **B02** caret moves | Available, also on a graphics card [card] | Old and new extents repaint without a ring or trail in the demo (`chart/tests/damage.rs:383`) [test]. Equal to a full redraw at scales 1, 1.25, 1.5 and 2, also on a fractional offset and zoom inside two clips [caret]. | None on the CPU. | Same | Old and new places updated, no trail, equal to a full redraw. |
| **B03** edit under a visible caret | Available, also on a graphics card [card] | Partial against full frames for text edits (`chart/tests/damage.rs:241`) [test]. Frames never restore saved pixels; they redraw [src]. The image is refreshed once and the caret then hidden; equal to a document drawn without an image [caret]. | None on the CPU. | Same | Newest content, compared with an independent full redraw. |
| **B04** distant areas in one frame | Available, also on a graphics card [card] | Random scenes match inside the damage and are untouched outside (`skia/tests/retained.rs:128`) [test]. Two and three places in one frame, with translucent marks and shadows; the third is joined and more pixels are reported [caret]. | None on the CPU. | Same | Each area equals a full redraw. |
| **B05** eviction and loss | Available on the CPU and a software GL driver; real GPU and WebGL pending | After every tile of the view was evicted, and separately after the surface was lost, the tiles are painted again with the first frame's exact pixels, and 100 toggles then cost no replay, no tile and no glyph run. The recovery is counted apart: 6, 12 and 20 tiles painted at scales 1, 1.25 and 2 [tiles]. On OpenGL the context is really lost and made anew. The demo simulates a lost context and a driver reset (`skia/src/desktop_gl.rs:267`, `skia/src/desktop_gl.rs:285`) [sim]. | Run `caret_gpu` on a graphics card, and the fixture on WebGL. | Desktop GPU, WebGL, CPU | B01 numbers again after each recovery. |
| **B06** idle | Available | Frames run only on request (`host/tests/area.rs:142`) [test]. The text card asks for none in two simulated seconds (`chart/src/text_check.rs:1499`) [src]. The caret fixture asks for four frames in two seconds of blinking and for none once stopped [caret]. | None. Blink timing belongs to the caller. | All hosts | With all timers and animation stopped, no frame is requested. |

### Output, documents

| ID | Status | What exists | Gap | Targets and consumers | Check that proves it |
| --- | --- | --- | --- | --- | --- |
| **O01** one content, three outputs | (a) Screen, raster and multipage PDF with page sizes, bytes to the caller: available. (b) Errors and the full SDK probe: available, run on Linux only. (c) SVG: none exists | [output] is `sdk/tests/output`: a rule of 100 mm, shaped text, music glyphs, a clip, an image and a line. Screen frames (`RetainedFrame` at scale 1, 1.25, 2) and raster pages (72 to 300 dpi, Letter and A4) show each in the same place within 1.25 pixels, with the same line endings; the Letter and A4 pages of one PDF hold the same vector places and the same glyphs on each baseline, and the one image. A failing writer (at the start, midway, at the end, on flush), an unknown font, a foreign image, a page with no size and a document with no page give errors [test: Linux x86-64, also against the compiled SDK]. In the file, TrueType faces are embedded as subsets and Bravura as vector outlines (Type 3); filtered layers are pictures at 288 dpi (`skia/src/pdf.rs`); the page size is stated to the quarter point. A page holds only what the caller draws on it. | Windows and macOS runs come with CI. Nothing was printed on paper or sent to a printer, and the screen path is the CPU frame: no window or graphics card. SVG delivery and printer drivers stay out of scope. | All; no GPU needed | The probe [output]. |
| **D01** evidence | Needs implementation | The demo milestones have acceptance pages; the SDK has none. | For each ID: API or example, status, targets, proposed release, a reproducible check with revision, commands, expected and observed result and artifact links. Also package versions, compatibility notes and limitations. Builds, automated and physical results stay apart; measurement blockers apart from rendering blockers; `unsafe` needs and missing primitives are flagged early; unrun checks are pending. | All | A reviewer repeats one row from the page alone. |
| **D02** SDK documents | Needs implementation | `cargo doc` for the library crates (`packaging/docs.sh`); `docs/PACKAGING.md`. | Versioned artifacts, a compatibility matrix, package-only examples, reproduction steps; ownership, thread affinity, backends, CPU fallback, limitations; the A01 reference, a full map from old to new API, pending platform checks. Since step 6 the companion has separate instructions, and [PACKAGING.md](../PACKAGING.md#from-the-host-crate-to-030) has the migration from the host crate. | All | Build every example from the package alone. |

## Dependency findings

### S02: the least disruptive seam

At the mapped revision, only one signature in the drawing path forces an interactive `View`: `Offscreen::render` (`src/image.rs:274`). Its two implementations, `SkiaOffscreen` and the recorder (`src/recording.rs:224`), only call `view.render(...)`. No geometry, path, text, animation, cache or damage module names `View`, `Event` or `Reply` outside its tests [src].

**The seam, in place since step 2:** `Offscreen::paint` takes a drawing callback, `&mut dyn FnMut(&mut dyn Painter)`, as `RetainedFrame::paint` already does.

- It was added without a break: the default wraps the callback in a private `View`, so a backend with only `render` keeps working. The two implementations here draw in `paint`, and their `render` calls it [test].
- Since step 7 the callback is the required method, and `render(view)` is the companion's `render_offscreen`.
- No new drawing-only trait is needed. A callback keeps the smallest API, and the companion's `View` can call it.

What else depends on the interactive types:

| Part | Dependence | What it takes |
| --- | --- | --- |
| `Offscreen` and both implementations | `&dyn View`, only `render` used | The seam |
| `nest::render_child` | `&dyn View`, only `render` used | Drawing callers use `Placement::enter`; the function moves |
| Skia tests (`skia/tests/mesh.rs`, `images.rs`, `retained.rs`, `common/mod.rs`) | Small test views | Done in step 3. `skia/tests/view.rs`, the last one that names `View`, moved to the companion in step 7 |
| `host`: `Hooks`, `Session`, `DrawingArea`, `PointerRouter` | All of `View`, `Event`, `Reply`, and `FontBook`, `OffscreenPool` | Move as one unit; the companion depends on core and renderer |
| `chart` (all cards and check suites), `demo` | `View`, `dispatch`, `Reply` | Change imports |
| `ffi`, and Swift through it | `ChartEngine` wraps the host; Swift sees no `View` | Rust imports only; the generated interface should stay the same |
| `web`, `gtk` | `DrawingArea`, `dispatch` in the parity checks | Change imports |
| `packaging/consumers/rust` | Implements `View`, uses the host | Done in step 6: `rust` only draws and uses the two SDK crates; `companion` implements `View` |
| `tests/m0_painter.rs` | Implemented `View` beside an M0 painter | Done in step 3: it draws through a function |

`Reply` carries a `Damage`; that direction is fine. Because the companion depends on the core, **the core cannot re-export what moved**. A migration without a jump is possible the other way: the companion first re-exports the core's types, consumers switch their imports, and only then do the definitions move.

### S11: backend types in the public API

| Where | What leaks | What hiding takes |
| --- | --- | --- |
| `skia/src/lib.rs:73` | `pub use skia_safe` | Remove. Three uses need a replacement: `ffi/src/lib.rs:620` and `web/src/web.rs:1279` (purge all caches) and `demo/examples/first_launch.rs:52` |
| `skia/src/offscreen.rs:107` | `SkiaImage::image()` returns a Skia image | Make it private to the crate; no user outside it |
| `skia/src/gl.rs:88`, `skia/src/gl.rs:105` | `with_interface`, `with_context` take a GL interface and a `DirectContext` | Make them private; keep `new_current` (`skia/src/gl.rs:75`). `demo/examples/first_launch.rs:379` uses the second and needs another way to measure a cold start |
| `skia/src/desktop_gl.rs:213`, `skia/src/desktop_gl.rs:231`, `skia/src/desktop_gl.rs:473`, `skia/src/desktop_gl.rs:552` | winit window types (feature `desktop-gl`) | Not part of the SDK's API: keep the feature for the demo. The file holds approved `unsafe` code, so moving it needs a new approval |
| `src/image.rs:73`, `src/image.rs:115`, `src/image.rs:121` | `Image` accepts and returns any backend value | Not a Skia type, but a public hole for one. Hide it from the documentation, or restrict it to backends |
| `SkiaPainter`, `SkiaOffscreen`, `SkiaImage`, `GlSurface`, `GlError` and the crate name | The backend's name in consumer source, including return types (`skia/src/raster.rs:68`, `skia/src/offscreen.rs:172`) | Return `impl Painter` or neutral types; one SDK crate that picks the backend by feature |
| `host/src/area.rs:193`, `host/src/area.rs:272`, `host/src/area.rs:277` | Companion signatures use renderer types | Harmless once those names are neutral |

The core cannot re-export the renderer, which depends on it. "One SDK with a neutral name" therefore means a third, thin crate, or merging the two.

Hiding Skia does not remove it from the build: `skia-bindings` still links native code, and Cargo allows one package with a given `links` value in a graph. A consumer that *also* uses `skia-safe` from source linked and ran beside the bundle on Linux [exp]; whether that is safe elsewhere is unknown.

### P01 and P02: what a precompiled `.rlib` requires

**Is P01 achievable as written?** Yes, if "a native `.rlib`" means a versioned set of files for one compiler and one target. No, if it means one self-contained file or a file for any Rust version.

What the current Rust documentation says:

- An `.rlib` is an intermediate artifact, and "`rlib` files do not contain any of their upstream dependencies" ([linkage](https://doc.rust-lang.org/reference/linkage.html)).
- The Rust ABI is not stable between compiler versions; mixing them is error [E0514](https://doc.rust-lang.org/error_codes/E0514.html). The compiler refuses library files made by another version ([metadata](https://rustc-dev-guide.rust-lang.org/backend/libs-and-metadata.html)).
- Cargo has no supported way to depend on a precompiled library. The request is open and not accepted ([cargo#1139](https://github.com/rust-lang/cargo/issues/1139)). A build script may add library search paths ([build scripts](https://doc.rust-lang.org/cargo/reference/build-scripts.html)), which is what made the experiment work.
- For WebAssembly with Emscripten, the C ABI has to match the standard library's; Emscripten does not keep it stable between versions ([target notes](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-emscripten.html)).

What was tried (Linux x86-64, rustc 1.100.1, outside the repository). "Toy" is a small library with one Rust and one C dependency; "real" is these crates.

| Question | Tried | Result |
| --- | --- | --- |
| Which files are needed? | Real: `cargo build --locked --release -p stavro-graphics-skia --target x86_64-unknown-linux-gnu`, then collect every `.rlib` | Six files, about 103 MB. Skia's own code is inside `skia_bindings` (71 MB) |
| Can a clean Cargo project use them? | Real: a package with only a build script, which prints the search paths, and `extern crate`; two libraries and a program depend on it | Builds with plain `cargo run`, no compiler flags. Also with the original build directory out of reach |
| Do two libraries share types and fonts? | Real: one measures, one draws, both `forbid(unsafe_code)`; one `FontBook` | Yes. PDF of 3,756 bytes, header `%PDF-` |
| Is it static? | Real: `ldd` on the program | No Stavro or Skia shared library. System `fontconfig`, `freetype` and `libstdc++` are still needed |
| A missing dependency file | Toy | E0463 |
| Only `.rmeta`, no `.rlib` | Toy | Refused: "required to be available in rlib format" |
| Another compiler (nightly 1.102) | Toy, with rustc and with Cargo | E0514 |
| Another target | Toy | E0461 |
| Other optimization, `panic=abort`, `target-cpu=native` in the consumer | Toy | Works; the SDK code keeps its own settings |
| `lto = "fat"` in the consumer | Toy | Fails: no bitcode in Cargo's default `.rlib`. **Works** when the SDK is built with `-C embed-bitcode=yes`; files grow |
| Consumer also has one of the SDK's dependencies | Toy | Both copies coexist. Passing the dependency's type across is E0308, because Cargo does not unify them |
| WebAssembly | Toy: one pure Rust library for `wasm32-unknown-emscripten` | Compiles [build]. No Emscripten there, so nothing was linked or run |

Consequences:

- **Features are fixed when the bundle is built.** Cargo cannot unify them; each combination is its own bundle.
- **Generic and inline code** is compiled in the consumer from metadata in the `.rlib`, so the files contain part of the source in compiled form, and also source paths. "Without private source" holds; secrecy does not. Build with `--remap-path-prefix`.
- **No SDK dependency may appear in the API**, or the E0308 case reaches consumers. S11 is a condition for a dependable P01.
- **Windows** needs Skia's `.lib` files beside the `.rlib` files: `skia-bindings` 0.159 does not bundle them there [src, in that crate]. Not tried.
- **Rebuild** for each new compiler version, target, feature set or SDK version. The build script should check `rustc -vV` first and print a clear message.

| Nearest alternatives | For | Against |
| --- | --- | --- |
| A. The source crates that ship today | Any toolchain; normal Cargo; already checked in CI | Not precompiled; the source is included; Skia is still downloaded precompiled |
| B. A vendored source archive with every dependency | Works offline, except that Skia's archive must be added | Large; not precompiled |
| C. The bundle above | Meets P01 as a binary package | One per compiler and target; unofficial Cargo use |

Recommendation: C to satisfy P01 on the desktop, with A beside it for other toolchains and for WebAssembly.

### P03 by platform

Bundles exist for the first three platforms. "Source" is how a consumer can use the crates today. "Skia archive" was read from the 0.159 release's file list; only the Linux CPU and GL one was used here.

| Platform | Source route | Skia archive | Bundle: blocker or difference | Threads |
| --- | --- | --- | --- | --- |
| Windows x64 | Clean project in CI | Yes, with GL | Works [CI]. Skia's `.lib` files are beside the `.rlib` files; dynamic C runtime only | Worker-local fonts |
| macOS arm64 | Clean project in CI | Yes | Works [CI], CPU only. Clang's runtime library is found with `xcrun` | Same |
| Linux x64 | Clean project in CI | Yes, with GL | Works [CI]. System `fontconfig`, `freetype`; the C library version of the build machine is a floor | Same |
| iPadOS | An XCFramework with the *demo* engine. CI runs its package tests on an iPad simulator (`docs/APPLE.md:230`); the packaged view is compiled, not run (`docs/PACKAGING.md:100`) | Yes | Untried. Rust and Swift need different packages | Same; not tried |
| iOS (iPhone) | No host; same Rust target as iPadOS | Yes | Untried, no phone layout or test | Same; not tried |
| Android | None in the repository | Yes, arm64 and x64 | Unsupported today: no host, no build, no font check | Unknown |
| WebAssembly | The npm tarball has the *demo* page | Exists but cannot be linked with current stable Rust (`docs/WEB.md:18`), so Skia is built from source | Source route recommended: Emscripten 6.0.9 here, exact match needed. Web consumers need a module, not an `.rlib` | No worker setup exists; one is needed for measuring in the background, with its own module and fonts |

### R01 and B01: does a warm overlay avoid the document?

Only when the document is drawn from an `Image`. Damage alone does not do it: `RetainedFrame` calls the whole drawing callback and leaves out operations that miss the damage (`skia/src/retained.rs:110`).

| Backend or host | Document drawn directly | Document in a warm `Image` | Presentation |
| --- | --- | --- | --- |
| `RetainedFrame`, CPU | **Replays**: 100 callbacks and 100 offered glyph runs in 100 toggles [exp] | **Avoided**: 0 and 0; one image draw per toggle; same pixels as drawing directly [exp] | The caller's |
| CPU window, GTK, web CPU (`host/src/area.rs:444`) | Replays the view's `render`, culled [src] | Avoided if the view caches [src] | Partial on Wayland, GTK and web; whole on X11, Windows and macOS (`docs/ROADMAP.md:162`) |
| Desktop GPU (`demo/src/shell.rs:1367`) | Replays, not culled [src] | Avoided, with a full-view composite [src], not run | Whole frame |
| WebGL (`web/src/web.rs:990`) | Same | Same, not run | Whole frame |
| AppKit, iPad, FFI (`ffi/src/lib.rs:576`) | Same, on the CPU | Same; whole view is still rasterized and copied | Whole frame |

In the demo today, the large document draws pages from cached images (`chart/src/doc.rs:1816`), so it is warm; the text card draws its paragraphs directly, so a blinking caret there would replay them. Its caret does not blink (`chart/src/text_check.rs:1498`), so no existing check meets B01.

Two further cautions. A page over the 16 MiB cap is drawn directly, so B01 fails there at deep zoom; `Tiles` (step 19) is the cure, which the demo does not use yet. And on a fractional position, an image is resampled where direct drawing is not; B01 needs pixel-aligned placement.

## Conflicts

Both sides are given. The map decides nothing; where the owner has decided since, the row says so.

| # | One side | Other side |
| --- | --- | --- |
| 1 | S02: a drawing consumer never implements an interactive `View`; `View`, `Event`, `Reply` move out. | `CLAUDE.md` calls `View` "a portable trait for rendering and interaction" and asks to keep the names `View`, `Painter`, `Surface` consistent. `M0.md:3` "Create and test `View` and `Painter`"; `M0.md:105` "Both samples call the existing `View::render` … Leave the portable traits unchanged for printing". `docs/REVISIONS.md:30` keeps "The View / Painter / Surface split", and line 77 counts the traits and "the small geometry, event and reply types" as ours. **Decided on 2026-12-30:** the directive takes precedence (`docs/REVISIONS.md`); step 7 made the move. |
| 2 | S11: no backend in the public API. | `docs/REVISIONS.md:31` "Skia via `skia-safe`" and `CLAUDE.md` "Prefer Skia through `skia-safe`". These choose a renderer and do not require exposing it, but the public re-export follows from that choice today. |
| 3 | S02 to S11 remove and change public items. | `packaging/check-api.sh` fails on any break against `34383451e405aabeccf06a6c8fa3765ff1825e89` while the version is 0.2.x. `docs/PACKAGING.md:104` allows a break with 0.3.0, or before a release by moving the baseline (`docs/PACKAGING.md:108`). At 0.3.0 the check allows every break until the baseline moves. **Settled in step 6:** the version is 0.3.0, and the baseline moves after each finished breaking step. |
| 4 | A03: the companion is outside the Graphics distribution. | `stavro-graphics-host` is one of three shipped crates (`docs/PACKAGING.md`), its API is checked, and the packaged consumer needs it. The Swift and npm packages contain host and demo code. **Settled in step 6:** the SDK is two crates, and those packages are labelled companion demo artifacts. |
| 5 | S10: recorder and synthetic metrics go behind test support. | `CLAUDE.md` names the test recorder as a concrete `Surface` and builds its example on `recording::Surface`. The recorder is public API and is checked by the baseline. |
| 6 | P01: ship an `.rlib`. | `docs/PACKAGING.md:3` describes source packages and registries. Current policy is no registry publishing. Neither forbids a binary bundle; it is a new artifact kind for CI. |
| 7 | R04, R07: partial updates and GPU evidence on capable backends. | `docs/METAL-PROPOSAL.md`: "It needs a decision on two `unsafe` calls". The rule is no new first-party `unsafe`. `docs/REVISIONS.md:44` allows it only in the UniFFI crate, while the code also has approved sites in `edge/win-menu` and `skia/src/desktop_gl.rs`; that page is out of date there. |
| 8 | B01: the caret blinks. | The demo's rule is that a settled view asks for no frame (`docs/REVISIONS.md:34`), and its caret does not blink. A blinking caret in the *fixture*, with the caller's timer, meets both; one in the demo would not. |
| 9 | R01, R05: more retained images and tiles. | `docs/M10-BUDGETS.md:105` judges peak memory at 192 MB on Windows and Linux and has its own limits elsewhere; the page cache is 64 MiB (`chart/src/doc.rs:74`). New caches must fit inside those limits, which may not be loosened. |
| 10 | S02 to S07 move many tests. | The required minimum of 353 Rust and 39 Swift tests, and the green parity, `m0_ops`, PDF, print, accessibility and UI Automation suites. Moved tests must be counted and stay in CI. |
| 11 | S11 and T02 may add `Painter` methods or fields to public text types. | Every `Painter` method after M0 needs a default (`tests/m0_painter.rs`). New fields on public structs such as `ShapedGlyph` break consumers that build them. |

## Proposed steps

Each step leaves the demo and all suites working, and is checked against the A01 record. "Breaking" means the public API of the shipped crates. After preservation and extraction (1 to 10), the order follows the directive's priority: static package, headless metrics, retained caret probe.

| # | Step | IDs | Needs | Breaking | Consumers affected | Proof | Risk |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | **Done:** record and locally tag the recovery point ([BASELINE.md](BASELINE.md)) | A01, D01 | – | No | None | The recorded CI runs of `485057f`; the recorded commands can be repeated there | The tag is not in a fresh clone: use the commit ID. Device checks are pending |
| 2 | **Done:** add the drawing callback to `Offscreen`, with a default (`Offscreen::paint`) | S02 | 1 | No | None | Core-and-renderer-only program draws and reuses an image; API check passes | Low |
| 3 | **Done:** switch renderer tests, the recorder and drawing-only callers to it; core tests for child clip and damage without a router. Outside the tests, one use of `render(view)` stays on purpose, `chart/src/desk.rs:857`: the desk caches its child views, which are real `View`s | S02, S07 | 2 | No | Skia and core tests | Same assertions pass; test count does not fall | A test loses its meaning in the rewrite: keep its negative control |
| 4 | **Done:** create `stavro-application`, re-exporting the core's interactive types; move the host code in; leave `stavro-graphics-host` as an adapter; experimental README | A02, A03, S09 | 1 | No | `host`, `packaging` | Host tests and `embed` pass from the companion; the packaged adapter has every baseline path | Two paths to one type: `stavro_application` is the documented one. The API tool does not see through the adapter; `host/tests/paths.rs` names its paths |
| 5 | **Done:** point `chart`, `demo`, `ffi`, `web`, `gtk` at the companion. Drawing stays imported from `stavro_graphics`. The adapter and the core's and renderer's tests keep the older paths; `packaging/consumers/companion` followed in step 6 | S09 | 4 | No | All | Every suite green on all CI targets; generated Swift interface unchanged | Many files, imports only |
| 6 | **Done**, as 0.3.0: take the companion and host out of the shipped set and the API check; split the packaged consumer in two; label the Swift and npm packages | A03, S09, D02 | 5, decisions 3, 5 | Yes | `packaging`, `packages.yml` | `packaging/check-sdk.py`: SDK file list and dependency tree have no companion | The companion loses CI coverage: `packaging/companion.sh` runs in the same workflow on the same three systems |
| 7 | **Done:** move the definitions, one commit each: router and capture; `View`, `Event`, `dispatch`, `Reply`; accessibility; text input; pointers with `Modifiers`. The order follows the dependencies, because the core cannot name what has left it | S02–S05, S07 | 3, 5, decision 2 | Yes | `packaging` consumer; others only through the companion | After each: all suites, and routed action, composition, captured stroke through the companion | `Offscreen::render(view)` must go in the same commit as `View` |
| 8 | **Done:** separate caret, scroll and fling policy from geometry | S06, S08 | 7 | Yes | `chart`, `ffi`, `web` | Caret round trips and animation tests in the core; policy tests in the companion | Behaviour drift: compare with the replay fixtures |
| 9 | **Done** (feature `test-support`): put recorder and synthetic metrics behind test support | S10 (fixtures) | 7 | Yes | `chart`, `demo`, `ffi`, `gtk`, `web`, tests | `m0_ops` and parity output unchanged; not in the SDK's default API | Feature unification can switch it back on: `packaging/rust-consumer.py` checks the packaged build |
| 10 | **Done:** hide the backend: purge function, private constructors, neutral names, SDK crate | S11 | 7, decision 4 | Yes | `ffi`, `web`, `demo` | API listing without backend paths; one source, two backends | The desktop GL file did not move (approved `unsafe`). This repository's demo reaches Skia through the feature `_backend-access`, which is not part of the SDK |
| 11 | **Done:** static bundle for Linux, with version check and `embed-bitcode`; then Windows and macOS | P01, P03 | 6, 10, decision 1 | No | CI only | Clean project with no repository access; wrong compiler gives the clear message | Windows native libraries; bundle size |
| 12 | **Done:** package consumer with two libraries, headless | P02 | 11 | No | New | Shared types and font book, PDF bytes, `ldd` or its equivalent | Low |
| 13 | **Done:** font identity, family list, style resolution, substitution report | T01, T05 | 10 | No; the new `fonts` fields only in struct literals | All text users | Stale measurement refused; `Send` and `Sync` assertions | Changing `FontId` touches every glyph call: consider an identity on the book and layouts instead |
| 14 | **Done:** glyph advance, bearings, ink bounds, run direction, paragraph ascent and descent; anchor access | T02, T03 | 13 | Struct literals only | Text users | Against the fonts' own values | Changing positions would break parity: add, do not recompute |
| 15 | **Done** (`sdk/tests/worker_text.rs`, in the repository and from the bundle): worker probe from the package | T04, T06, T05 | 12, 14 | No | New | All cases in T06, with a foreground consumer drawing | None known on native targets |
| 16 | **Done** (`WorkMeter`; the desktop and web hosts report it since step 22): counters for replay, raster, cache, damage, composite and presentation; caller-expansion document | R02, R04, R06, R07 | 10 | No | Hosts may report them | Known scene gives known numbers; a deliberate replay is caught | Counting must cost nothing when off, within the M10 budgets |
| 17 | **Done** on the CPU, a software GL driver and a graphics card: caret fixture | R01, R03, R07, B01–B04, B06, P02 (frame) | 12, 16 | No | New | Each case, with an uncached control that must fail B01 | WebGL is pending |
| 18 | **Done** (`Recording`): production recording and replay | S10 (recording) | 13, 16 | No | New | Pixel match after eviction; source text kept in PDF | Images are thread-local; lifetime rules must say so |
| 19 | **Done** (`Tiles`) on the CPU and a software GL driver; a graphics card is pending: tiles with a budget, and recovery after loss | R05, B05 | 17, 18 | No | Large-document demo may adopt it later | Residency under budget; B01 again after eviction and after simulated loss | Seams between tiles; memory budgets |
| 20 | **Done** on the CPU, a software GL driver and a graphics card: sliding page fixture | R08 | 17 | No | New | Zero document repaint on every path; idle afterwards | Low |
| 21 | **Done** on Linux; Windows and macOS come with CI: output probe and writer errors | O01 | 12 | Yes: `PdfDocument::new` takes a `Vec` | No | Locations and line endings at several resolutions; failing writer reported | A writer is served from memory by `PdfDocument::write_to` |
| 22 | **Done** for OpenGL and WebGL (`GlSurface::paint`, a kept frame), OpenGL also on a graphics card; Mac and iPad stay on full redraws: partial GPU updates where a backend allows | R04 | 17 | No | `demo`, `web` | Counters fall, pixels do not change | Back-buffer contents are not guaranteed: fall back to a full redraw |
| 23 | Remaining platforms, compatibility matrix, old-to-new API map, evidence page | P03, D01, D02, S01 | 11–21 | No | Documents | Each platform row has its own evidence kind | Android and iPhone may stay unsupported |

Step 16 needs step 10 only for final names, so it can start earlier. Steps 13 to 15 and 16 to 17 are independent of each other.

**Acceptance.** The final probes use the packaged SDK: T06 with P02 (step 15), R07 with B01 to B06 (steps 17 and 19), R08 (step 20) and O01 (step 21). Companion demos and regressions run separately (S09).

## Not verified

- **No physical device, GPU, browser, window or screen reader was used.** GPU and web statements are from source.
- The suites for `demo`, `ffi`, `web`, `gtk`, `edge/win-menu`, Swift, print validation and UI Automation were not run for this map. Their hosted CI results at this commit are in [BASELINE.md](BASELINE.md).
- Bundles for iOS, Android and WebAssembly were not built.
- The target-mismatch results are from the toy library, not from the real crates.
- The P02 experiment was headless. No frame was shown in a window.
- The blink experiment counted document callbacks, glyph runs and pixels. It could not count glyph rasterization inside Skia.
- The seam was compiled as a wrapper outside the crate, against the recorder only.
- `cargo semver-checks` was not run; the breaks above are by reading.

## Step 5: no old imports in the demo application

Run from the root with `sh` as a script taking the directories: `chart demo ffi web gtk edge`. It reads whole files, so it sees `use` lists over several lines and fully qualified paths, and it prints every old-path use of an interactive item. No output is a pass. Positive control, until step 7 removed the older paths: the same script prints matches for `tests skia/tests host/tests`.

```sh
N='(?<!\w)(View|Event|Reply|Modifiers|dispatch|PointerId|PointerKind|PointerPhase|PointerSample|Tilt|VelocityTracker|TextEdit|TextTarget|access|pointer|Router|Routed|deliver|render_child)(?!\w)'
G='(?<![\w:])(::)?(stavro_)?graphics::'
U="\\buse\\s+${G}[^;]*?${N}[^;]*;"
M="\\buse\\s+${G}[^;]*?(?<!\\w)(nest|text_input)(\\s+as\\s+\\w+)?\\s*[,;}]"
F="${G}((nest|text_input)::)?${N}[^\\n]*"
W="${G}(\\w+::)*\\*[^\\n]*"
A="stavro_graphics\\s+as\\s+(?!graphics\\b)\\w+[^\\n]*"
H="stavro_graphics_host[^\\n]*"
/bin/grep -rPzo --include='*.rs' -e "$U|$M|$F|$W|$A|$H" "$@" | tr '\0' '\n'
/bin/grep -rnE --include=Cargo.toml '^\s*stavro-graphics-host\b|dependencies\.stavro-graphics-host' "$@"
```
