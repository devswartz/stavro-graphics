# M10 acceptance, per target

This file covers roadmap M10, "Performance" ([ROADMAP.md](ROADMAP.md)). The budgets were committed before any measuring code existed ([M10-BUDGETS.md](M10-BUDGETS.md), commit c93dc8d) and were not changed afterwards. A milestone is complete only when **all four targets pass**.

**Result: M10 is not complete.** Windows, Linux and the web (WebGL 2 and CPU) pass every budget and check. macOS (the demo window and the app) meets every frame-time, input-latency, peak-memory, cache, culling, recovery and idle budget, but **fails the growth budget**.

- **What fails.** Between the ends of runs 2 and 3, process RSS grows more than 8 MB: by +36.44 MB in the demo and +8.86 MB in the app on the final run. The app's own peak memory (257 MB) and the demo's (286 MB) are still under the 320 MB budget, but the demo's growth has varied from +10.75 to +36.44 MB between runs.
- **What does not grow.** Everything the library and the hosts own stays identical in runs 2 and 3: 17 cached pages, 51,885,024 B and 17 live surfaces. Windows grows +0.04 MB and Linux +1.18 MB on the same code.
- **Likely cause (not proven).** Both macOS hosts hand Core Animation a freshly allocated full-window frame (about 3 MB at 1024 × 768, more on a Retina window) as a `CGImage` every frame. In the demo that is softbuffer's buffer; in the app it is the engine frame's `CFData`. RSS, as `memory-stats` reads it (`resident_size`), also counts freed large blocks that macOS malloc keeps resident. It may also count images still held in Core Animation. Two fixes were tried. An autorelease pool per frame fixed the app's earlier +19.78 MB. A Core Animation flush per frame made no difference to the demo.
- **Work needed.**
  1. Present from a persistent buffer, an `IOSurface` or a reused `CGImage` backing, instead of allocating one per frame. In the demo that means a host-side present path in place of softbuffer's on macOS.
  2. Record `phys_footprint` and the malloc zone statistics next to RSS, to separate retained free memory from live allocations.
  3. Run more than three repetitions, to show whether RSS plateaus.

  The budget (RSS growth ≤ 8 MB) stays as committed.

The same CI runs also repeat the M0 to M9 checks unchanged:
- M0 web parity stays at maximum difference 0 in every category, with draw ops compared exactly.
- The M1 ink fixtures and the M2 and M3 replay fixtures still match.
- `--motion-check`, `--viewport-check`, `--paths-check`, `--images-check`, `--nested-check`, `--curl-check`, `--text-check` (M8 geometry byte for byte) and `--print-check` (M9 ops identical, poppler check) still pass.

**Revision under test:** `61ebc08`. The next commit fills in this file's results and changes no code.

**CI runs (this revision):**
- Desktop (Windows and Linux): run 49916152783, success.
- Web (WebGL 2 and CPU): run 49916152853, success.
- Apple (macOS demo and app, iPad build): run 49916153378, **failure**. Every M0 to M9 step passed, including the Swift package tests, the macOS app, both iPad builds and the M4 to M9 comparison uploads. The only failing step is the M10 suite, and only its growth check: the demo grew +36.44 MB and the app +8.86 MB (budget 8 MB). The M10 comparison files were uploaded anyway.

Earlier runs on the M10 code, and what changed after them:
- 07fad7c: web run 49884050983 failed on WebGL 2 (p95 71 ms, p99 413 ms, first-input p95 987 ms, GPU 233 MB with the resource count rising). Three causes were fixed:
  - Page images rendered through Ganesh cost over a second per page on SwiftShader. They are now rastered on the CPU and uploaded once.
  - Skia's GPU cache defaulted to 256 MiB. It is now capped at 96 MiB.
  - Chromium's WebGL `finish` returns without waiting, so a frame's GPU work was billed to a later frame that happened to wait (a pinch or a turn showed hundreds of ms of someone else's work). `GlSurface::finish` now reads one pixel, which waits.
- 07fad7c: Apple run 49884050931 failed the growth check in the app's XCTest (process RSS +19.78 MB between runs 2 and 3, budget 8 MB; caches identical). Each presented frame's `CGImage` was autoreleased onto the run loop's pool, which the synchronous suite never drained. The app now presents each perf frame inside an `autoreleasepool`.
- bb209d5: superseded by the merge of main (a web smoke-test fix) and cancelled.
- 17d40e8: desktop (49896142269) and web (49896142229) passed. The Apple run 49896142128 was first cancelled in the queue before any step started. On its second attempt the macOS app passed (growth +6.22 MB) and the XCTest passed, but the macOS **demo binary** failed the growth check: RSS +10.75 MB between the ends of runs 2 and 3 (budget 8 MB), with caches and surfaces identical. It had the same cause as the app: softbuffer's macOS present makes a `CGImage` and a Core Animation transaction every frame, and the suite runs inside one winit callback, so the run loop's autorelease pool never drained. f867d61 presents each perf frame inside an autorelease pool (`objc2::rc::autoreleasepool`, a safe function; `objc2` was already in the tree through softbuffer and is a macOS-only dependency of the window host).
- f867d61: desktop (49908693466) and web (49908693451) passed. In Apple run 49908693435 the XCTest's growth check failed at +14.61 MB, after passing on 17d40e8. That figure is the XCTest runner's RSS, so b3accc4 made the test assert the cache and surface plateau instead (departure 11).
- b3accc4: desktop (49911265469) and web (49911265511) passed. Apple run 49911265572 failed growth in both macOS runs: demo +24.72 MB, app +8.81 MB. 61ebc08 also flushes Core Animation after each demo frame, as the app does. On the final run that made no difference (+36.44 MB).

**macOS growth across these runs** (RSS between the ends of runs 2 and 3; budget 8 MB; caches and surfaces identical every time):

| Revision | macOS demo | macOS app | XCTest |
| --- | --- | --- | --- |
| 07fad7c | not run | not run | +19.78 MB |
| 17d40e8 | +10.75 MB | +6.22 MB | pass |
| f867d61 | not run | not run | +14.61 MB |
| b3accc4 | +24.72 MB | +8.81 MB | plateau holds |
| 61ebc08 | +36.44 MB | +8.86 MB | plateau holds |

Cell values: **pass** (ran in CI on that target and met the budget), **FAIL** (ran and missed), **pending** (needs Devon's hardware), **n/a** (no such path).

## What is under test

### The workload

`--perf-check [dir]` (`demo/src/perf_check.rs`) opens `DocView` (`demo/src/doc.rs`): a 100-page Letter document generated from a committed seed, with no new binary assets.

| Content | Measured (every target, identical) |
| --- | --- |
| Pages | 100 |
| Characters | 106,642 (six scripts) |
| Vector objects (M4 paths) | 3,600 |
| Seeded pen strokes | 300 (plus 4 added per run) |
| Images (the M5 photo) | 34 |

One run of the script, on a controlled 60 Hz clock, with M2 sparks animating concurrently: scroll through all 100 pages and `Home`; four pressure strokes; a pinch at two anchors, then `+`, `−`, `0`; wheel steps; four window sizes and back; M7 page turns by key and by drag (9 turns); a resource loss and recovery. The script runs **three times in one process** (2,467 frames, 1,276 inputs, 87 gestures, 27 turns completed, 0 cancelled). Each host presents every frame on its real surface:

| Target | Host | Surface | Resource loss |
| --- | --- | --- | --- |
| Windows, Linux, macOS demo | winit window (`perf_window.rs`) | Skia CPU raster into softbuffer | softbuffer surface, raster target and offscreen pool recreated |
| macOS app | `ChartController` through the FFI (`PerfCheck`, `LayerPerfPresenter`) | Skia CPU raster shown on the window's `CALayer` | the engine's surfaces recreated |
| Web GL | wasm `WebPerfHost` | Skia Ganesh on WebGL 2 | **real context loss** (`WEBGL_lose_context`), Skia context abandoned and rebuilt on the restored context |
| Web CPU | wasm `WebPerfHost` | Skia raster in wasm, `putImageData` | raster target and offscreen pool recreated |

### Evidence names

- **P**: `--perf-check` in CI, its JSON report (`m10-perf-<target>.json`) in the `m10-comparison-*` artifacts, and its table in the run summary (`scripts/perf-summary.py`, which also gates the step).
- **T**: Rust tests in every Rust CI job: `src/cache.rs` (5 tests on `ByteCache`); `demo/src/doc.rs` (`the_document_is_as_large_as_m10_asks_and_deterministic`, `every_page_lays_out_with_the_bundled_fonts`, `only_visible_pages_are_painted_and_the_cache_plateaus`, `an_annotation_changes_only_its_page_and_survives_a_purge`, `the_spread_turns_and_the_sparks_finish`, `resizing_keeps_the_page_width_fitted`); `demo/src/perf_check.rs` (`the_suite_passes_its_checks_headless` and two more).
- **SW**: the Swift test `testPerfCheckRunsThroughTheEngine` (the suite through the FFI in XCTest).
- **W**: `web/parity/run.mjs` section 13 on both renderers (see [WEB.md](WEB.md)).

## Reference hardware (read at run time)

| Target | Runner | CPU | Cores / RAM |
| --- | --- | --- | --- |
| Windows | `windows-2025` hosted | AMD EPYC 9V74 | 4 / 16 GB |
| Linux | `ubuntu-24.04` hosted, Xvfb | Intel Xeon Platinum 8573C | 4 / 15.6 GB |
| macOS | `macos-15` hosted | Apple M1 (Virtual) | 3 / 7 GB |
| Web GL and CPU | `ubuntu-24.04` hosted, headless Chromium 159 | AMD EPYC 9V74; WebGL 2 is ANGLE on SwiftShader (no GPU) | 4 / 16 GB |

## Budgets against measurements

All times in ms. Budgets in brackets.

### Frame time

| Target | Median (typical) | p95 (slow) | p99 (slow) | Max (not budgeted) | Result |
| --- | --- | --- | --- | --- | --- |
| Windows | 10.88 (≤ 25) | 15.97 (≤ 50) | 19.26 (≤ 100) | 35.01 | pass |
| Linux | 10.72 (≤ 25) | 13.95 (≤ 50) | 16.04 (≤ 100) | 24.96 | pass |
| macOS demo | 9.43 (≤ 33) | 12.34 (≤ 66) | 14.89 (≤ 120) | 41.19 | pass |
| macOS app | 11.59 (≤ 33) | 15.29 (≤ 66) | 17.89 (≤ 120) | 49.44 | pass |
| Web GL | 14.0 (≤ 16) | 21.9 (≤ 50) | 27.3 (≤ 100) | 75.8 | pass |
| Web CPU | 67.2 (≤ 120) | 102.1 (≤ 200) | 141 (≤ 300) | 177.3 | pass |

### Input latency

| Target | First, p95 over 87 gestures | First, max (slowest gesture) | Steady median | Steady p95 | Result |
| --- | --- | --- | --- | --- | --- |
| Windows | 18.24 (≤ 100) | 26.65 (resize) | 8.36 (≤ 33) | 15.97 | pass |
| Linux | 16.12 (≤ 100) | 24.96 (resize) | 8.20 (≤ 33) | 14.25 | pass |
| macOS demo | 14.32 (≤ 120) | 19.12 (resize) | 8.06 (≤ 50) | 12.89 | pass |
| macOS app | 17.04 (≤ 120) | 25.26 (resize) | 10.13 (≤ 50) | 14.86 | pass |
| Web GL | 31.1 (≤ 150) | 43.4 (resize) | 9.8 (≤ 33) | 21.3 | pass |
| Web CPU | 103.8 (≤ 300) | 126.8 (turn by key) | 61.8 (≤ 150) | 93.4 | pass |

### Peak memory

| Target | Measure | Peak | End of last run | Result |
| --- | --- | --- | --- | --- |
| Windows | RSS | 135.91 MB (≤ 192) | 77.07 MB | pass |
| Linux | RSS | 141.20 MB (≤ 192) | 73.42 MB | pass |
| macOS demo | RSS | 285.58 MB (≤ 320) | 285.58 MB (still rising, see growth) | pass |
| macOS app | RSS | 257.09 MB (≤ 320) | 257.09 MB (still rising, see growth) | pass |
| Web GL | wasm heap; Skia GPU resources | 146.94 MB (≤ 256); 95.98 MB (≤ 160) | 146.94 MB | pass |
| Web CPU | wasm heap | 146.94 MB (≤ 288) | 146.94 MB | pass |

The wasm heap never shrinks, so its peak and end are the same.

### Slow frames: what they were

Each report lists the 12 slowest frames with their run, gesture, page renders and curl meshes.

| Target | Slowest frames |
| --- | --- |
| Windows | key turns in run 2 (35.0, 34.2, 32.5, 30.5 ms: two curl meshes and the shadow), then `Home` (25.4 ms: the jump back from page 100 renders two pages in one frame) |
| Linux | `Home` in each run (21.2, 21.0, 20.7 ms: two page renders), then key turns (19.2, 18.0 ms) |
| macOS demo | the first scroll frame of run 1 (41.2 ms: first presents to the new window), then `Home` (19.7, 19.1 ms: two page renders) and the first stroke of run 2 (19.0 ms) |
| macOS app | scroll in run 3 (49.4, 26.8, 22.9 ms: one page render each), then `Home` (22.3, 21.3 ms: two page renders) |
| Web GL | the first pinch-in frame of runs 3 and 2 (75.8, 71.3 ms: cached pages scaled up, all on SwiftShader), then key turns (49.2, 38.9 ms: one page render and two curl meshes) |
| Web CPU | key turns (177.3, 174.9, 170.2 ms: two curl meshes plus the shadow, rastered in wasm) |

## Pass criteria

| Condition | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| The workload: 100 pages, ≥ 100,000 characters, thousands of vector objects, hundreds of strokes, images, concurrent animation | pass | pass (demo and app) | pass | pass (GL and CPU) | P `document`, `workload` |
| Scrolling, zooming, annotating, resizing and page turns all exercised | pass | pass | pass | pass | P `workload` (12 annotations, 27 turns, 6 spark bursts, 4 resizes per run) |
| Frame time within budget | pass | pass | pass | pass | tables above |
| Input latency within budget | pass | pass | pass | pass | tables above |
| Peak memory within budget | pass | pass | pass | pass | tables above |
| Cache behaviour: bounded, evicting, hits ≫ misses | pass | pass | pass | pass | page cache: 4,629 hits, 109 misses, 303 evictions, 428 renders, 319 prefetches, peak 67,083,264 B of 67,108,864 B, 3 direct draws (zoomed past the cap), 240 stale draws (pinch); layout cache 8 MiB, 82 entries; identical on every target |
| Culling: only visible pages laid out and painted | pass | pass | pass | pass | P `culling`: at most 3 pages painted in any frame, 296 layouts over the whole workload, 0 violations |
| Growth: runs 2…N identical caches and surfaces, GPU count not rising, memory ≤ 8 MB | pass (+0.04 MB) | **FAIL**: caches and surfaces identical, but RSS grew +36.44 MB (demo) and +8.86 MB (app), budget 8 MB | pass (+1.18 MB) | pass (GL +0 MB, GPU count 255 → 255; CPU +0 MB) | P `growth`; 17 cached pages, 51,885,024 B and 17 live surfaces at the end of runs 2 and 3 on every target |
| Resource loss and recovery preserve the document and annotations | pass (surfaces recreated) | pass (surfaces recreated; no GPU, see departures) | pass (surfaces recreated) | pass: **real WebGL 2 context loss**, 3 of 3 recoveries; CPU 3 of 3 | P `recovery`: every run, 13 draw ops equal, 0 pixel bytes differing at 1024 × 768, 4 / 8 / 12 annotations and 304 / 308 / 312 strokes before and after |
| Idle: 0 frames in 2 s after the last repaint | pass | pass | pass | pass (also 0 `requestAnimationFrame` requests) | P `idle`; W |
| Earlier milestones still pass | pass | pass | pass | pass | the same CI jobs |
| CI publishes the comparison files | pass | pass | pass | pass | `m10-comparison-<platform>-<sha>-r<attempt>`, `m10-comparison-web-<sha>-r<attempt>` |

### Recovery frame (reported, not budgeted)

| Target | Recovery frame, runs 1 / 2 / 3 (ms) |
| --- | --- |
| Windows | 10.84 / 11.69 / 10.90 |
| Linux | 11.68 / 11.66 / 11.40 |
| macOS demo | 9.78 / 10.43 / 11.45 |
| macOS app | 11.60 / 10.65 / 11.22 |
| Web GL | 314.0 / 317.4 / 303.6 (a new Skia context: programs, glyph atlas and 17 page textures re-uploaded, plus the warm-up draw) |
| Web CPU | 65.2 / 76.1 / 64.3 |

## Hands-on rows (pending, Devon's devices)

| Item | Device | Budget used | Status |
| --- | --- | --- | --- |
| 100-page scroll, zoom and page turns by touch, and annotating with Pencil | iPad | macOS app row | **pending** (the iPad app is built in CI but not run) |
| Trackpad pinch and scroll on the document | Devon's Mac | macOS demo row | **pending** |
| The web page on WebGL 2 with a real GPU (`?renderer` default) | any browser with a GPU | Web GL row | **pending** |
| The desktop window | Devon's PC | Windows row | **pending** |

## Departures

1. **Controlled clock.** The suite feeds 60 Hz ticks and times the wall clock around each frame and input; it does not wait for vsync or the compositor, so latency after the host hands over the frame is not included ([KNOWN-GAPS.md](KNOWN-GAPS.md)).
2. **Resize.** The window host resizes its buffers without waiting for the window manager to apply the new outer size; on the web the canvas backing store is resized while its CSS box stays put.
3. **Resource loss on CPU hosts** is simulated by recreating every surface and offscreen and purging the page cache. Only WebGL 2 loses a real context. The desktop GPU (glutin) renderer is on an unmerged branch and is not used; the Apple hosts render on the CPU through the FFI.
4. **No damage-region repaint.** Every host still rasterises and presents the whole window; M10 instead culls, caches pages and re-renders only the page a stroke commits to.
5. **Cheaper page-turn shadow in the document.** `DocView`'s curl shadow is a few translucent paths and the turned page's back is the page image mirrored. The M7 book and `--curl-check` keep the full rendering.
6. **CPU page raster under WebGL.** Under WebGL the page cache's images are rastered on the CPU in the wasm heap and uploaded once per render; Ganesh draws, scales and curls them.
7. **WebGL GPU wait.** `GlSurface::finish` reads one pixel after Skia's sync, because WebGL's `finish` does not block in Chromium. The 4-byte read is not counted as a readback.
8. **Skia GPU resource cache capped at 96 MiB** on the web (`GPU_CACHE_LIMIT`).
9. **Warm-up.** After creating a WebGL context, the host draws `DocView::warm_up` once (a scaled page, a turned back, a lifted curl) so first use of those draws is in the recovery frame.
10. **Web GL numbers are SwiftShader.** They measure the GPU code path running on the CPU; a real GPU is a pending row.
11. **The Swift package test checks growth by its plateau only.** `testPerfCheckRunsThroughTheEngine` runs the suite inside the XCTest runner, so its process RSS includes every earlier test in that runner (it measured +14.61 MB on f867d61). That test asserts that cache entries, cache bytes and live surfaces are identical in runs 2…N. The 8 MB process-growth budget is judged, unchanged, in the macOS app's own `--perf-check` run and in the macOS demo run.
12. **Autorelease pools and a Core Animation flush on macOS.** Both macOS suites run inside one run-loop callback. So each perf frame's present is wrapped in an autorelease pool and followed by `CATransaction` flush: `LayerPerfPresenter` in the app, and `objc2::rc::autoreleasepool` with `objc2_quartz_core::CATransaction::flush` in the demo (both crates were already in the tree through softbuffer; both are safe calls). The pool fixed the app's XCTest growth (+19.78 MB on 07fad7c). Neither the pool nor the flush brought the demo under the growth budget (see the result above).
