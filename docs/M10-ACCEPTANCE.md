# M10 acceptance, per target

This file covers roadmap M10, "Performance" ([ROADMAP.md](ROADMAP.md)). The budgets were committed before any measuring code existed ([M10-BUDGETS.md](M10-BUDGETS.md), commit c93dc8d) and were not changed afterwards. A milestone is complete only when **all four targets pass**.

**Result: M10 passes on all four targets** on `c2a10f4`, measured in CI on hosted runners. Windows, Linux, macOS (the demo window and the app) and the web (WebGL 2 and CPU) meet every frame-time, input-latency, peak-memory, cache, culling, growth, recovery and idle budget. The hands-on rows below are still **pending** on Devon's devices.

macOS growth is judged on the process's **physical footprint** rather than RSS, with a judged Core Animation leak guard (departure 13). The 8 MB number is unchanged. The project manager approved the change after the evidence below. Within that, departure 15 excludes the medium zone's dirty free pages and adds any rise in live malloc bytes, after a one-off +9.9 MB miss (see "Two flaky misses on 56b5e46" at the end). Every other target keeps its metric. What changed to get there:

- **A real leak, fixed.** On macOS, each run's simulated loss recreated the demo's softbuffer surface. softbuffer adds a Core Animation sublayer when a surface is created and never removes it, so every loss left a layer holding a full frame: the `CoreAnimation` region grew by exactly 3 MB per run (3.08 → 24.1 MB over 8 runs, diagnosis run 49920876039). `leaks` found nothing, because the layer is still referenced. The macOS demo's loss now keeps the window surface (departure 14). The region is flat at 3.08 MB in every later run, and the growth check now judges it.
- **What remained was not live memory.** After that fix, macOS RSS still moved between runs 2 and 3 by anything from +0.64 to +14.50 MB across identical runs. The growth was all in libmalloc's medium zone: pages freed and kept **resident but clean** (reusable). They count in RSS (`resident_size`, what `memory-stats` reads) but not in the physical footprint. With the medium zone turned off, the same demo grew +0.56 MB (departure 13 has the figures).
- **A Linux regression, caught and fixed.** 0c5a9fa kept the readback buffer between frames but freed it on each loss. That raised glibc's dynamic mmap threshold, after which frame-sized allocations stayed in the heap: Linux RSS rose +24.8 MB at run 3 (run 49924702982, reproduced locally under Xvfb). 9524d13 keeps the buffer across losses, and Linux is flat again.

The same CI runs also repeat the M0 to M9 checks unchanged:
- M0 web parity stays at maximum difference 0 in every category, with draw ops compared exactly.
- The M1 ink fixtures and the M2 and M3 replay fixtures still match.
- `--motion-check`, `--viewport-check`, `--paths-check`, `--images-check`, `--nested-check`, `--curl-check`, `--text-check` (M8 geometry byte for byte) and `--print-check` (M9 ops identical, poppler check) still pass.

**Revision under test:** `c2a10f4`. The next commit fills in this file's results and changes no code.

**CI runs (this revision), all on hosted runners:**
- Desktop (Windows and Linux): run 49932041654, success.
- Web (WebGL 2 and CPU): run 49932041958, success. The WebGL 2 frame median was 14.0 ms (budget 16). It missed once at 0c5a9fa (see below).
- Apple (macOS demo and app, iPad build): run 49932041911, success. Every M0 to M10 step passed, including the Swift package tests, the macOS app, both iPad builds and the comparison uploads. Growth (runs 2 → 3), physical footprint judged:
  - Demo: footprint −1.8 MB, RSS +0.28 MB.
  - App: footprint +0.10 MB, RSS +0.04 MB.
  - Core Animation: 3.08 → 3.08 MB in both.
  TestFlight was not dispatched.

Earlier runs on the M10 code, and what changed after them:
- 07fad7c: web run 49884050983 failed on WebGL 2 (p95 71 ms, p99 413 ms, first-input p95 987 ms, GPU 233 MB with the resource count rising). Three causes were fixed:
  - Page images rendered through Ganesh cost over a second per page on SwiftShader. They are now rastered on the CPU and uploaded once.
  - Skia's GPU cache defaulted to 256 MiB. It is now capped at 96 MiB.
  - Chromium's WebGL `finish` returns without waiting, so a frame's GPU work was billed to a later frame that happened to wait (a pinch or a turn showed hundreds of ms of someone else's work). `GlSurface::finish` now reads one pixel, which waits.
- 07fad7c: Apple run 49884050931 failed the growth check in the app's XCTest (process RSS +19.78 MB between runs 2 and 3, budget 8 MB; caches identical). Each presented frame's `CGImage` was autoreleased onto the run loop's pool, which the synchronous suite never drained. The app now presents each perf frame inside an `autoreleasepool`.
- bb209d5: superseded by the merge of main (a web smoke-test fix) and cancelled.
- 17d40e8: desktop (49896142269) and web (49896142229) passed. The Apple run 49896142128 was first cancelled in the queue before any step started. On its second attempt the macOS app passed (growth +6.22 MB) and the XCTest passed, but the macOS **demo binary** failed the growth check: RSS +10.75 MB between the ends of runs 2 and 3 (budget 8 MB), with caches and surfaces identical. It had the same cause as the app: softbuffer's macOS present makes a `CGImage` and a Core Animation transaction every frame, and the suite runs inside one winit callback, so the run loop's autorelease pool never drained. f867d61 presents each perf frame inside an autorelease pool (`objc2::rc::autoreleasepool`, a safe function; `objc2` was already in the tree through softbuffer and is a macOS-only dependency of the window host).
- f867d61: desktop (49908693466) and web (49908693451) passed. In Apple run 49908693435 the XCTest's growth check failed at +14.61 MB, after passing on 17d40e8. That figure is the XCTest runner's RSS, so b3accc4 made the test assert the cache and surface plateau instead (departure 11).
- b3accc4: desktop (49911265469) and web (49911265511) passed. Apple run 49911265572 failed growth in both macOS runs: demo +24.72 MB, app +8.81 MB. 61ebc08 also flushes Core Animation after each demo frame, as the app does. That made no difference (+36.44 MB).
- 61ebc08: desktop (49916152783) and web (49916152853) passed. Apple run 49916153378 failed only the growth check: demo +36.44 MB, app +8.86 MB.
- 17db510 added diagnosis only, all unbudgeted in the judged runs:
  - `phys_footprint` and `vmmap -summary` region and malloc-zone figures at the end of every run;
  - `STAVRO_PERF_RUNS` for more repetitions;
  - `STAVRO_PERF_PRESENT` to skip presenting or keep images off the layer;
  - a temporary `m10-macos-diag.yml`, now manual-dispatch only.

  Diagnosis run 49920876039 found the leaked softbuffer layer (above). It also showed medium-zone retention even with presenting skipped, so that retention is not the frame handoff. Apple run 49920876002 was cancelled in the queue.
- 0c5a9fa: the macOS demo keeps its softbuffer surface across the loss, and the demo reads each frame into one kept buffer.
  - Desktop run 49924702982 **failed** on Linux growth: +24.8 MB, from the glibc regression above.
  - Web run 49924702977 **failed** on the WebGL 2 frame median: 16.6 ms against a 16 ms budget. That is a real miss of this budget on that run, recorded as a fail. Every web run since has passed: 49928325147, and 49932041958 at 14.0 ms.
  - The Apple run and the diagnosis run were cancelled in the queue.
- 9524d13 keeps the readback buffer across losses. Desktop (49928324893) and web (49928325147) passed.
  - Apple run 49928324911, judged on RSS: demo +14.50 MB **FAIL**, with footprint 52.2 → 48.0 MB; app +4.53 MB pass.
  - Diagnosis run 49928324821: Core Animation flat at 3.08 MB everywhere, and the RSS spread in the repeats below.

  On this evidence the growth metric for macOS was put to the project manager, who approved departure 13. c2a10f4 implements it.

**macOS growth across these runs** (RSS between the ends of runs 2 and 3 unless stated; budget 8 MB; caches and surfaces identical every time):

| Revision | macOS demo | macOS app | XCTest |
| --- | --- | --- | --- |
| 07fad7c | not run | not run | +19.78 MB |
| 17d40e8 | +10.75 MB | +6.22 MB | pass |
| f867d61 | not run | not run | +14.61 MB |
| b3accc4 | +24.72 MB | +8.81 MB | plateau holds |
| 61ebc08 | +36.44 MB | +8.86 MB | plateau holds |
| 9524d13 | +14.50 MB (footprint −4.2) | +4.53 MB (footprint −0.5) | plateau holds |
| c2a10f4 (judged on footprint) | footprint **−1.8 MB**, RSS +0.28 MB, Core Animation +0 | footprint **+0.10 MB**, RSS +0.04 MB, Core Animation +0 | plateau holds |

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
| Windows, Linux, macOS demo | winit window (`perf_window.rs`) | Skia CPU raster into softbuffer | raster target and offscreen pool recreated; the softbuffer surface too on Windows and Linux (kept on macOS, departure 14) |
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
| Linux | `ubuntu-24.04` hosted, Xvfb | Intel Xeon 6975P-C | 4 / 15.3 GB |
| macOS | `macos-15` hosted | Apple M1 (Virtual) | 3 / 7 GB |
| Web GL and CPU | `ubuntu-24.04` hosted, headless Chromium 159 | AMD EPYC 9V74; WebGL 2 is ANGLE on SwiftShader (no GPU) | 4 / 16 GB |

## Budgets against measurements

All times in ms. Budgets in brackets.

### Frame time

| Target | Median (typical) | p95 (slow) | p99 (slow) | Max (not budgeted) | Result |
| --- | --- | --- | --- | --- | --- |
| Windows | 9.42 (≤ 25) | 14.12 (≤ 50) | 16.40 (≤ 100) | 24.24 | pass |
| Linux | 10.61 (≤ 25) | 13.99 (≤ 50) | 16.09 (≤ 100) | 24.18 | pass |
| macOS demo | 10.94 (≤ 33) | 17.58 (≤ 66) | 22.18 (≤ 120) | 42.64 | pass |
| macOS app | 12.67 (≤ 33) | 18.88 (≤ 66) | 22.35 (≤ 120) | 42.12 | pass |
| Web GL | 14.0 (≤ 16) | 21.6 (≤ 50) | 26.8 (≤ 100) | 73.7 | pass |
| Web CPU | 66.7 (≤ 120) | 100.5 (≤ 200) | 140.2 (≤ 300) | 186.8 | pass |

### Input latency

| Target | First, p95 over 87 gestures | First, max (slowest gesture) | Steady median | Steady p95 | Result |
| --- | --- | --- | --- | --- | --- |
| Windows | 16.58 (≤ 100) | 24.24 (resize) | 7.51 (≤ 33) | 14.83 | pass |
| Linux | 15.09 (≤ 100) | 24.18 (resize) | 8.17 (≤ 33) | 14.11 | pass |
| macOS demo | 23.54 (≤ 120) | 42.64 (resize) | 9.63 (≤ 50) | 16.46 | pass |
| macOS app | 22.01 (≤ 120) | 42.12 (resize) | 11.06 (≤ 50) | 16.80 | pass |
| Web GL | 31.7 (≤ 150) | 43.4 (resize) | 9.7 (≤ 33) | 21.2 | pass |
| Web CPU | 102.3 (≤ 300) | 122.3 (turn by key) | 60.5 (≤ 150) | 91.0 | pass |

### Peak memory

| Target | Measure | Peak | End of last run | Result |
| --- | --- | --- | --- | --- |
| Windows | RSS | 143.13 MB (≤ 192) | 81.09 MB | pass |
| Linux | RSS | 146.05 MB (≤ 192) | 83.12 MB | pass |
| macOS demo | RSS | 256.55 MB (≤ 320) | 256.55 MB (physical footprint 45.7 MB) | pass |
| macOS app | RSS | 244.98 MB (≤ 320) | 243.59 MB (physical footprint 44.2 MB) | pass |
| Web GL | wasm heap; Skia GPU resources | 146.94 MB (≤ 256); 95.98 MB (≤ 160) | 146.94 MB | pass |
| Web CPU | wasm heap | 146.94 MB (≤ 288) | 146.94 MB | pass |

The wasm heap never shrinks, so its peak and end are the same. The macOS peak stays an RSS figure, judged against the unchanged 320 MB budget. RSS includes the medium zone's clean resident pages (departure 13), so it overstates live memory there.

### Slow frames: what they were

Each report lists the 12 slowest frames with their run, gesture, page renders and curl meshes.

| Target | Slowest frames |
| --- | --- |
| Windows | `Home` in each run (23.9, 23.4, 23.3 ms: the jump back from page 100 renders two pages in one frame), then scroll frames (18.5, 18.3 ms: one page render) |
| Linux | `Home` in each run (21.7, 21.0, 20.9 ms: two page renders), then a key turn (19.4 ms: one page render) |
| macOS demo | wheel steps in run 3 (28.2, 27.6 ms: one page render), then key turns (27.4, 27.3, 26.1 ms) |
| macOS app | key turns in runs 2 and 3 (29.7, 28.8, 26.8 ms: no page render, the curl and its shadow), then a scroll frame (26.2 ms: one page render) |
| Web GL | the first pinch-in frame of runs 3 and 2 (73.7, 72.8 ms: cached pages scaled up, all on SwiftShader), then a key turn (48.8 ms: one page render) |
| Web CPU | key turns (186.8, 184.0, 178.2, 174.1 ms: the curl plus the shadow, rastered in wasm) |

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
| Growth: runs 2…N identical caches and surfaces, GPU count not rising, memory ≤ 8 MB | pass (RSS +0.15 MB) | pass: physical footprint −1.8 MB (demo) and +0.10 MB (app); Core Animation 3.08 → 3.08 MB in both; RSS reported +0.28 and +0.04 MB (departure 13) | pass (RSS +0.57 MB) | pass (GL +0 MB, GPU count 255 → 255; CPU +0 MB) | P `growth`; 17 cached pages, 51,885,024 B and 17 live surfaces at the end of runs 2 and 3 on every target |
| Resource loss and recovery preserve the document and annotations | pass (surfaces recreated) | pass (surfaces recreated; no GPU, see departures) | pass (surfaces recreated) | pass: **real WebGL 2 context loss**, 3 of 3 recoveries; CPU 3 of 3 | P `recovery`: every run, 13 draw ops equal, 0 pixel bytes differing at 1024 × 768, 4 / 8 / 12 annotations and 304 / 308 / 312 strokes before and after |
| Idle: 0 frames in 2 s after the last repaint | pass | pass | pass | pass (also 0 `requestAnimationFrame` requests) | P `idle`; W |
| Earlier milestones still pass | pass | pass | pass | pass | the same CI jobs |
| CI publishes the comparison files | pass | pass | pass | pass | `m10-comparison-<platform>-<sha>-r<attempt>`, `m10-comparison-web-<sha>-r<attempt>` |

### Recovery frame (reported, not budgeted)

| Target | Recovery frame, runs 1 / 2 / 3 (ms) |
| --- | --- |
| Windows | 10.33 / 10.65 / 10.67 |
| Linux | 12.17 / 11.26 / 10.95 |
| macOS demo | 10.86 / 16.30 / 16.88 |
| macOS app | 21.08 / 18.95 / 22.46 |
| Web GL | 314.7 / 301.1 / 297.1 (a new Skia context: programs, glyph atlas and 17 page textures re-uploaded, plus the warm-up draw) |
| Web CPU | 63.9 / 64.9 / 63.9 |

## Hands-on rows (pending, Devon's devices)

| Item | Device | Budget used | Status |
| --- | --- | --- | --- |
| 100-page scroll, zoom and page turns by touch, and annotating with Pencil | iPad | macOS app row | **pending** (the iPad app is built in CI but not run) |
| Trackpad pinch and scroll on the document | Devon's Mac | macOS demo row | **pending** |
| The web page on WebGL 2 with a real GPU (`?renderer` default) | any browser with a GPU | Web GL row | **pass** on WebGL 2 and on the CPU. 2026-12-26, RTX A2000, Chrome for Testing 159, `800e8c6` ([DEVICE-RESULTS.md](DEVICE-RESULTS.md#browser-on-the-same-pc-2026-12-26)) |
| The desktop window | Devon's PC | Windows row | CPU **pass**. GPU: frame, latency, growth and idle pass; peak 196.36 MB on `800e8c6`, over the 192 MB set for the CPU renderer, which is now also the desktop GPU target (not yet a budget); 129.50 to 141.84 MiB over 5 processes on `9f27c0e`. 2026-12-26, RTX A2000 ([DEVICE-RESULTS.md](DEVICE-RESULTS.md#windows-desktop-pc-2026-12-26)) |

## Departures

1. **Controlled clock.** The suite feeds 60 Hz ticks and times the wall clock around each frame and input; it does not wait for vsync or the compositor, so latency after the host hands over the frame is not included ([KNOWN-GAPS.md](KNOWN-GAPS.md)).
2. **Resize.** The window host resizes its buffers without waiting for the window manager to apply the new outer size; on the web the canvas backing store is resized while its CSS box stays put.
3. **Resource loss on CPU hosts** is simulated by recreating every surface and offscreen and purging the page cache. Only WebGL 2 loses a real context. The M10 figures here are from the CPU renderer. The desktop GPU (glutin) renderer came later: `--smoke` abandons its Skia context in five states, the document with an annotation among them, and checks that ink, annotations, draw ops and pixels are the same on the new GL context, or on the CPU when there is none ([KNOWN-GAPS.md](KNOWN-GAPS.md)). `--renderer=gpu --perf-check` runs this suite's own loss rows on it. CI judges those rows on Mesa llvmpipe, not the run's memory budgets. The Apple hosts render on the CPU through the FFI.
4. **No damage-region repaint.** Every host still rasterises and presents the whole window; M10 instead culls, caches pages and re-renders only the page a stroke commits to.
5. **Cheaper page-turn shadow in the document.** `DocView`'s curl shadow is a few translucent paths and the turned page's back is the page image mirrored. The M7 book and `--curl-check` keep the full rendering.
6. **CPU page raster under WebGL.** Under WebGL the page cache's images are rastered on the CPU in the wasm heap and uploaded once per render; Ganesh draws, scales and curls them.
7. **WebGL GPU wait.** `GlSurface::finish` reads one pixel after Skia's sync, because WebGL's `finish` does not block in Chromium. The 4-byte read is not counted as a readback.
8. **Skia GPU resource cache capped at 96 MiB** on the web (`GPU_CACHE_LIMIT`).
9. **Warm-up.** After creating a WebGL context, the host draws `DocView::warm_up` once (a scaled page, a turned back, a lifted curl) so first use of those draws is in the recovery frame.
10. **CI's web GL numbers are SwiftShader.** They measure the GPU code path running on the CPU; the real-GPU result is in the hands-on rows.
11. **The Swift package test checks growth by its plateau only.** `testPerfCheckRunsThroughTheEngine` runs the suite inside the XCTest runner, so its process RSS includes every earlier test in that runner (it measured +14.61 MB on f867d61). That test asserts that cache entries, cache bytes and live surfaces are identical in runs 2…N. The 8 MB process-growth budget is judged, unchanged, in the macOS app's own `--perf-check` run and in the macOS demo run.
12. **Autorelease pools and a Core Animation flush on macOS.** Both macOS suites run inside one run-loop callback. So each perf frame's present is wrapped in an autorelease pool and followed by `CATransaction` flush: `LayerPerfPresenter` in the app, and `objc2::rc::autoreleasepool` with `objc2_quartz_core::CATransaction::flush` in the demo (both crates were already in the tree through softbuffer; both are safe calls). The pool fixed the app's XCTest growth (+19.78 MB on 07fad7c). Neither the pool nor the flush brought the demo under the growth budget. The cause was the leaked layer (departure 14) and the medium zone (departure 13).
13. **macOS growth is judged on the physical footprint, with a Core Animation leak guard.** On the macOS demo and app, the 8 MB growth budget (end of run 2 to end of run N, unchanged) is judged on `phys_footprint`, read with `vmmap -summary` on the suite's own pid after each run, outside every timed frame. A missing reading fails the check.
    - **Leak guard (judged).** The `CoreAnimation` region's resident size may not rise more than 0.25 MB above its run-2 value (`CORE_ANIMATION_FLAT_MB`). The cache and surface plateau still applies. RSS is still sampled, reported per run and judged against the 320 MB peak.
    - **Scope.** Windows and Linux keep RSS, and the web keeps the wasm heap. The project manager approved this on the evidence below. It is recorded in [M10-BUDGETS.md](M10-BUDGETS.md) and unit-tested (`macos_growth_is_judged_on_the_footprint_with_a_layer_guard`).

    The evidence, all on `macos-15` at scale 1, with caches and surfaces identical in every run:
    - **Resident but clean.** In diagnosis run 49928324821 (9524d13, the layer leak already fixed), the demo's 8-run RSS rose 260.27 → 291.02 MB over runs 2 to 8. Over the same runs, `MALLOC_MEDIUM` resident rose 167.0 → 195.1 MB while its dirty size held at 8.66 MB, and the physical footprint moved 45.5 → 48.4 MB.
    - **The control.** The same binary with `MallocMediumZone=0` (diagnosis only, never in a judged run) grew +0.56 MB over runs 2 → 3 and +1.75 MB over runs 2 → 8. The app grew +2.75 MB over runs 2 → 3 under the same control.
    - **The spread.** RSS growth over runs 2 → 3 in identical 3-run repeats of the same commit:
      - Demo: +13.87, +3.72, +5.53 and +11.03 MB in diagnosis run 49928324821; +14.50 MB in Apple run 49928324911.
      - App: +10.33, +0.64 and +4.43 MB in diagnosis run 49928324821; +4.53 MB in Apple run 49928324911.

      The footprint over the same intervals moved −4.2 to +0.7 MB.
    - **Not the frame handoff.** Diagnosis run 49920876039 (17db510) showed the same retention with presenting skipped (`STAVRO_PERF_PRESENT=skip`).

    Not done, because each would game the figure rather than measure it:
    - releasing the malloc zones before sampling (`malloc_zone_pressure_relief`, which would also need first-party `unsafe`);
    - turning the medium zone off in a judged run.

    The diagnosis workflow (`m10-macos-diag.yml`) is kept, manual-dispatch only, to repeat this evidence.
14. **The macOS demo's simulated loss keeps its softbuffer surface.** softbuffer 0.4's macOS surface adds a `CALayer` sublayer to the view's layer when created and does not remove it when dropped. Recreating the surface per loss therefore left one layer per run holding its last frame: +3 MB of Core Animation memory per run, the leak found in diagnosis run 49920876039.
    - **On macOS.** The loss still drops and recreates the raster target and the offscreen pool, and still redraws identical ops and pixels. The surface is kept (`RECREATE_WINDOW_SURFACE`).
    - **On Windows and Linux.** The surface is recreated as before.
    - **The readback buffer** is plain host memory and is kept on every OS. See the Linux note in the result above.
15. **macOS growth excludes the medium zone's dirty free pages, and counts any rise in live malloc bytes.** Within departure 13, the judged figure is now the growth (end of run 2 to end of run N) of `phys_footprint − MALLOC_MEDIUM dirty`, plus `max(0, growth of allocated bytes in all malloc zones)`. The 8 MB budget, the Core Animation guard and the fail-on-missing-reading rule are unchanged. Raw footprint and RSS growth are still reported. The project manager approved it on the evidence below. It is in [M10-BUDGETS.md](M10-BUDGETS.md) and unit-tested (`macos_growth_is_judged_on_the_footprint_with_a_layer_guard`): the real failing sample passes, a synthetic medium-zone leak with allocated bytes rising +10 MB fails, and a fall in allocated bytes cannot offset growth.

    - **The failure.** Apple run 49939119016 attempt 1 (56b5e46): the demo's footprint rose 45.9 → 55.8 MB (+9.9) over runs 2 → 3. `MALLOC_MEDIUM` dirty rose 8.56 → 18.3 MB, the allocated bytes of every zone 93.31 → 93.45 MB, and Core Animation stayed at 3.08 MB. Attempt 2 of the same commit grew +1.1 MB. The end-of-run sample follows the loss purge, which frees about 52 MB of page images; the medium zone keeps freed blocks dirty until it hands them back, and the footprint counts them.
    - **The spread: 19 macOS reports with the default allocator** (Apple runs 49928324911, 49932041911, 49935770706, 49939119016 attempts 1 and 2, 49942197818; diagnosis run 49928324821, 3-run and 8-run repeats), all with caches and surfaces identical:
      - raw footprint growth −4.2 to +39.4 MB (the 8-run app repeat: `MALLOC_MEDIUM` dirty 5.8 → 43.1 MB);
      - `MALLOC_MEDIUM` dirty at the end of a run: 5.7 to 43.1 MB;
      - allocated bytes: +0.0 to +0.6 MB;
      - the judged figure: +0.20 to +1.66 MB over runs 2 → 3, and +2.35 and +3.50 MB over runs 2 → 8.
    - **The control, with the medium zone off** (`MallocMediumZone=0`, diagnosis only). These are 8-run repeats in which the medium dirty is 0, so the judged figure equals the footprint growth. The demo grew +1.8 MB. The app grew +11.6 MB while its allocated bytes fell 1.9 MB: with the zone off, the same free pages sit in other zones and the rule does not exclude them. Judged runs never turn the zone off.

    Not done: releasing malloc zones before sampling, or turning the medium zone off in a judged run (see departure 13).

## Two flaky misses on 56b5e46, and what changed

After M10 passed, two judged checks failed once each on later commits and passed on a rerun. No budget number changed. The web judging is also unchanged.

**macOS growth (Apple run 49939119016 attempt 1).** The demo's footprint grew +9.9 MB over runs 2 → 3. All of it was `MALLOC_MEDIUM` dirty free pages left behind by the loss purge; live malloc bytes rose +0.14 MB. Departure 15 now judges the footprint less the medium zone's dirty pages, plus any rise in allocated bytes. The figures are under departure 15.

**Web GL median (web run 49939118937 attempt 1, 16.8 ms; earlier web run 49924702977, 16.6 ms; budget 16).** The cause is the hosted runner's CPU. WebGL 2 runs on SwiftShader, so the GPU work runs on whichever CPU SKU the runner landed on:
- Both misses landed on the slowest SKUs seen: Intel Xeon Platinum 8573C (16.8) and AMD EPYC 7763 (16.6).
- Attempt 2 of the same commit ran on an EPYC 9V74 at 14.0 ms. Every frame was about 1.2× faster, and the slowest frames came in the same order.

The new phase timing (`host_phases` in the GL report) splits each frame four ways. Waiting for the pixel read takes about 80 % of the frame: that wait is SwiftShader executing the frame's GPU work. Recording, flush and the time before the present are small. The GPU work tracks the number of full-window fill layers (overdraw), so two cuts remove layers that a later opaque fill covers anyway:
- d1e96f5: the page shadow is two edge slivers instead of a translucent page-sized rectangle under each opaque page.
- a7319a9: the spread's backing is filled only in its margin and in any empty half, not under both opaque pages. This cuts one layer from every turn frame.

The pixels a viewer sees are unchanged.

GL median by runner CPU, before (main) and after (this branch), in ms with a budget of 16:

| Runner CPU | main (56b5e46 and earlier) | shadow cut (d1e96f5, 0118b3e) | both cuts (a7319a9) |
| --- | --- | --- | --- |
| Xeon Platinum 8573C | 16.8 **FAIL** | not drawn | 14.5 (49965561937) |
| EPYC 7763 | 16.6 **FAIL** | 15.1 (49952869458) | not drawn |
| EPYC 9V74 | 13.9–14.2 | 13.5 (49958571589); 15.6 diag-only (49948908093) | 12.1 (49968143264) |
| Xeon 6975P-C | 12.6–12.9 | 11.7 (49955334931) | 10.9 (49961759950) |
| EPYC 9V45 | 9.9–10.8 | not drawn | 11.0 (49963686875) |

Both SKUs that missed now pass: the 8573C by 1.5 ms of margin and the 7763 by 0.9 ms. The 8573C run's CPU-target median was 89.2 ms, so that host is the slowest yet seen.

The same-SKU rows are the fair comparison, because the SKU dominates. Run 49963686875 landed on a slow 9V45 host: its CPU-target median was 58.3 ms against 48.5–52.2 on main. Its GL-to-CPU median ratio still fell, to 0.189 against 0.204–0.215 on main. The 6975P-C ratio fell from 0.179–0.182 to 0.158, and the 8573C's is 0.163.

Per gesture (`frame_ms_by_gesture`, medians), turn frames are now the most expensive common frames. Turns are 948 of 2467 frames:

| Run | CPU | turn-key | turn-drag | scroll |
| --- | --- | --- | --- | --- |
| 49958571589 (shadow cut only) | 9V74 | 19.3 | 19.7 | 8.0 |
| 49961759950 (both cuts) | 6975P-C | 14.3 | 14.9 | 6.5 |
| 49963686875 (both cuts) | 9V45 | 15.0 | 15.4 | 7.1 |
| 49965561937 (both cuts) | 8573C | 18.8 | 19.4 | 8.5 |

The overall median falls between the turn cluster and the scroll cluster, so it moves with the turn cost.

The cuts give margin on every SKU seen so far, but they do not guarantee a pass on a slower one. If a slower SKU still misses, it stays a **FAIL**. The failure message now names the CPU and its core count, the summary prints a **Runner CPU** line, and the risk is listed in [KNOWN-GAPS.md](KNOWN-GAPS.md).

Branch runs, all on hosted runners. TestFlight was not dispatched.
- Web: 49948908093 (diagnosis), 49952869458, 49955334931, 49958571589, 49961759950, 49963686875, 49965561937, 49968143264. All passed.
- Apple, judged under departure 15, growth over runs 2 → 3 (demo / app). All passed, and Core Animation rose +0 in every run:

  | Run | Judged (demo / app) | Raw footprint (demo / app) | RSS (demo / app) |
  | --- | --- | --- | --- |
  | 49948305357 | +1.30 / +1.50 MB | +1.1 / +1.4 MB | +8.85 / +38.21 MB |
  | 49948907888 | +1.40 / +1.07 MB | +1.3 / +0.5 MB | +13.92 / +14.13 MB |
  | 49952869328 | +0.96 / +1.10 MB | +0.8 / +1.4 MB | +13.39 / +7.44 MB |
  | 49955334916 | +0.90 / +1.30 MB | +0.8 / +1.2 MB | +0.78 / +1.14 MB |
  | 49958571597 | +0.90 / +0.60 MB | +0.7 / +0.5 MB | +9.45 / +12.5 MB |
  | 49961760050 (final code) | +1.2 / +1.1 MB | +1.1 / +1.0 MB | +10.31 / +0.95 MB |
  | 49968143263 (final code) | +1.97 / +0.2 MB | +0.5 / +0.1 MB | +1.79 / +0.08 MB |
