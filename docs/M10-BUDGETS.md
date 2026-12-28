# M10 budgets

Written and committed **before any M10 measuring code exists**. These numbers
are the pass/fail line for [M10-ACCEPTANCE.md](M10-ACCEPTANCE.md). They are
never loosened after a measurement: a target that misses one is reported as a
**fail** with its cause and the work needed, and a later revision of this file
may only tighten a budget or add a new row.

## What is measured

The M10 workload (`--perf-check`) runs a deterministic 100-page document
(committed seed, generated in the demo, no binary assets beyond the existing
M5 photo) through a recorded input script: scroll the whole document, zoom in
and out at anchors, annotate, resize the window or canvas, and turn pages with
the M7 curl, while M2/M3 animations run concurrently. The script runs **at
least three times in one process**; annotations accumulate as document data.

| Quantity | Definition |
| --- | --- |
| **Frame time** | Wall time from the start of a frame (input delivery and `frame(t)`) through cache refresh, `render`, and presentation of the pixels (softbuffer present on the desktop; `blit` on the web CPU path; a GL flush-and-sync on WebGL 2 so GPU work is counted, not deferred). Reported as median (typical), p95 and p99 (slow) and max over every frame of every run. |
| **First input latency** | Wall time from injecting the first input of a gesture to presenting the frame that shows it, including any page layout or cache render it triggers (cold). |
| **Steady input latency** | Median of the same quantity over the remaining inputs of each gesture (warm). |
| **Peak memory** | Process RSS on the desktop and the macOS app (`memory-stats`); on the web, the wasm heap (`HEAPU8.buffer.byteLength`, which never shrinks) plus GPU resource bytes reported by Skia's `DirectContext` on WebGL 2. |
| **Cache behaviour** | Page-cache hits, misses, evictions, live entries and bytes, and offscreen surfaces created/reused/live. |
| **Idle** | Frames requested in the 2 s after the last repaint of the final run. |
| **Growth** | The same memory, cache and GPU figures sampled at the end of each run. |

## Reference hardware

The budgets apply to the hosted GitHub runners the CI already uses. Each
`--perf-check` report records the CPU model, logical core count and total RAM
read at run time, so a runner image change is visible in the evidence.

| Target | Reference | Renderer under test |
| --- | --- | --- |
| Windows | GitHub `windows-2025` (standard hosted, 4 vCPU, 16 GB) | CPU raster (Skia) into softbuffer, full-window present |
| Linux | GitHub `ubuntu-24.04` (standard hosted, 4 vCPU, 16 GB) under Xvfb | CPU raster (Skia) into softbuffer |
| macOS | GitHub `macos-15` (standard hosted, Apple silicon, 3 cores, 7 GB) | demo binary: CPU raster into softbuffer; app: CPU raster through the FFI |
| Web (GL) | `ubuntu-24.04`, headless Chromium, WebGL 2 on SwiftShader (no GPU) | Skia Ganesh on WebGL 2 |
| Web (CPU) | the same, `?renderer=cpu` | Skia raster in wasm, `putImageData` |
| iPad, Devon's Mac and PC | Devon's devices | hands-on rows, **pending** ([DEVICE-RESULTS.md](DEVICE-RESULTS.md)). The iPad app is judged by the macOS row's budgets |

The desktop GPU (glutin) path is merged; its first-party `unsafe` code is four
functions ([DESKTOP-GPU.md](DESKTOP-GPU.md#first-party-unsafe)). The judged M10
runs do not use it, and the desktop budgets reflect the CPU renderer. SwiftShader is a software WebGL implementation, so the web GL
numbers measure the GPU *code path* on a CPU; real hardware is a hands-on row.

## Where the numbers come from

Earlier milestones measured the same hosts on the same runners (medians from
the accepted runs; Windows / macOS / Linux / web GL / web CPU):

| Segment | Frame median (ms) | Slow frames (ms) | Latency first / steady (ms) | Memory |
| --- | --- | --- | --- | --- |
| M2 animation | 3.97 / 2.42 / 3.17 / 0.4 / 14.2 | — | — | RSS 33.6 / 108.9 / 34.7 MB; wasm 24.1 MB |
| M5 board slide (images) | 15.55 / 14.44 / 11.50 / 2.5 / 68.5 | — | 5.06/5.57, 2.50/2.19, 4.47/3.80, 6.4/12.1, 28.9/71.7 | RSS 45.1 / 125.5 / 37.9 MB; wasm 48.9 MB |
| M7 page turn | 18.41 / 24.91 / 16.28 / 1.1 / 68.6 | p95 19.29 / 33.35 / 17.20; max 33.1 / — / 35.3 / 29.4 / 116.6 | 7.51/18.41, 3.10/24.91, 6.14/16.56, 1.9/1.5, 17.7/68.7 | RSS 49.4 / 136.3 / 41.3 MB; wasm 76.9 MB |
| M8 text | 3.83 / 2.10 / 3.64 / 0.8 / 14.1–52.8 | — | — | RSS 51.6 / 132.4 / 42.9 MB; wasm 71 MB |
| M9 print preview | 17.49 / 24.15 / 14.68 / 4.1 / 106.1 | p95 23.68 / 38.37 / 17.79; max 23.9 / 41.4 / — / 70.6 / 125.3 | 22.84/17.25, 38.37/21.67, 17.19/14.41, 71.2/11.1, 108.2/119.4 | RSS 60.3 / 171.4 / 53.0 MB; wasm 105.9 / 108 MB |

The heaviest earlier full-window segments (M7 turn, M9 preview) sit at 15–25 ms
median on the desktop CPU path, which is the cost of rasterising and
presenting a full window each frame. M10's document is far larger, but only
visible pages are painted and settled pages come from a page cache, so a
typical frame should cost no more than those segments; cold page renders,
resizes and curl turns produce the slow frames. Memory adds a bounded page
cache (below) and the document model to the M9 baseline.

## Budgets

### Frame time (ms)

| Target | Typical (median) | Slow (p95) | Slow (p99) |
| --- | --- | --- | --- |
| Windows | ≤ 25 | ≤ 50 | ≤ 100 |
| Linux | ≤ 25 | ≤ 50 | ≤ 100 |
| macOS (demo binary) | ≤ 33 | ≤ 66 | ≤ 120 |
| macOS app (FFI, CPU) | ≤ 33 | ≤ 66 | ≤ 120 |
| Web GL (SwiftShader) | ≤ 16 | ≤ 50 | ≤ 100 |
| Web CPU | ≤ 120 | ≤ 200 | ≤ 300 |

Max is reported but not budgeted (a single runner preemption would decide it).

### Input latency (ms)

| Target | First (cold) | Steady (warm median) |
| --- | --- | --- |
| Windows | ≤ 100 | ≤ 33 |
| Linux | ≤ 100 | ≤ 33 |
| macOS (demo binary and app) | ≤ 120 | ≤ 50 |
| Web GL | ≤ 150 | ≤ 33 |
| Web CPU | ≤ 300 | ≤ 150 |

### Peak memory

The page cache has a fixed byte budget of **64 MiB** of page images on every
target (RGBA8 at the device scale; one US Letter page at 1× is ≈ 1.9 MB, at 2×
≈ 7.8 MB). Pages larger than a cap are drawn directly instead of cached, so a
deep zoom cannot blow the budget. The budget includes the image being
rendered: older images are freed before a new one is made, and images at an
old scale are freed first once a zoom or resize is at rest.

| Target | Peak | Basis |
| --- | --- | --- |
| Windows | RSS ≤ 192 MB | M9 60 MB + 64 MiB cache + document and layouts |
| Linux | RSS ≤ 192 MB | M9 53 MB + the same |
| macOS (demo binary and app) | RSS ≤ 320 MB | M9 171 MB + the same |
| Web GL | wasm heap ≤ 256 MB; GPU resources ≤ 160 MB | M9 106 MB heap; Skia's GPU budget plus cached page textures |
| Web CPU | wasm heap ≤ 288 MB | M9 108 MB + the cache held in the heap |

### The system's own peak (added 2026-12-27)

This adds a row and changes no other. The figure in the table above is the
largest of the suite's samples (every 10 frames and at the end of each run), and
a peak between two of them is not in it: in cold first launches on an RTX A2000
Windows had counted up to 6 MB more. So on Windows the demo's `--perf-check` is
**also** judged on the figure Windows keeps itself, on the CPU and on the GPU
renderer.

| Target | Check | Limit | What is measured |
| --- | --- | --- | --- |
| Windows, the demo | `peak_rss_os` | ≤ 192 MB, the same as `peak_rss` | The peak working set (`PeakWorkingSet64`), which no sample can miss |
| Linux, the demo | none, report only | — | `VmHWM` in `/proc/self/status` |
| macOS, the demo | none, no figure | — | The system has one, but only behind `unsafe` calls (`getrusage`, `task_info`), so the report says that it was not read. The peak footprint of `vmmap -summary` is in the report (`phys_footprint_peak_mb`), but is another quantity: the footprint, not resident memory |

- **`peak_rss` stays as it is**, and both must pass. One of them passing never
  hides the other failing.
- **MB** is bytes / 1,048,576, compared unrounded: exactly 192 MB passes, one byte
  over fails.
- **It covers the whole life of the process**: the start, the time between the
  samples, and what the suite itself allocates, such as its screenshot before
  the simulated loss (3 MB of pixels, and a copy in the driver on a graphics
  card). That can only make the check stricter than the app deserves.
- **Without a figure the check fails**, with the reason in the report's
  `failures`. So it does if the figure is below the largest sample (both rounded
  to 0.01 MB), because then one of the two is wrong.
- **When it is read:** once, after the suite has ended and its window is gone,
  so it is in no frame, idle count, growth figure or sample. On Windows a short
  PowerShell process asks for it (at most 60 s), which needs no `unsafe` code
  and no new dependency.
- **In the report:** the check is among `checks`; the figure with its source, its
  bytes and any error is `memory.peak_os`. `--device-check` prints it beside the
  samples' peak, `scripts/perf-summary.py` on a line of its own.
- **On Linux the two are not the same count.** The samples add up the process's
  pages (`smaps`); `VmHWM` comes from the kernel's running counters, which
  are approximate. It can be below the largest sample: one local run had 152.58
  against 153.84. The rule that such a figure is wrong would not suit it.
- A run without budgets (`"target": null`) reports the figure and judges nothing.

### Desktop GPU memory targets (not budgets)

The owner set two targets on 2026-12-26 for the desktop GPU renderer (Windows
and Linux, `--renderer=gpu --perf-check`). They change no budget in this file.

**A GPU report is already judged at 192 MB.** The basis of the Windows and Linux
rows above describes the CPU renderer, but the suite applies them to every
`--perf-check` on those systems. A GPU run whose process peaks over 192 MB fails
its `peak_rss` check: `pass` is false and the exit code is 1. That was so before
the targets, and it stays so. (On Windows the peak that Windows counted is judged
too, [`peak_rss_os`](#the-systems-own-peak-added-2026-12-27).) The process target is the same figure and the same
limit, so missing it is never a pass. Only the GPU resources target has no check
behind it: nothing passes or fails on it yet.

| Figure | Target | Judged? | What is measured |
| --- | --- | --- | --- |
| Process peak | ≤ 192 MB | **Yes**, by `peak_rss` | Resident memory of the process (`memory-stats`; the working set on Windows), the largest sample |
| GPU resources peak | ≤ 128 MB | No, report only | What Skia counts in its GPU resource cache, in use or not, the largest sample. The driver's own memory and the window's buffers are not in it |

- **Units** are the reports' units: "MB" is MiB (bytes / 1,048,576). The peaks
  come from the same samples as the peak-memory budget, and are compared in
  bytes: exactly at the target is met, one byte over is not.
- **In the report** they are under `gpu_targets`, apart from `checks`, each
  with the measured value, the target, `met`, `not met` or `not measured`, and
  `judged_by` (the check on the same figure, or null). The rows are added after
  the verdict and do not decide it; `peak_rss` does. `scripts/perf-summary.py` and `--device-check` print them apart too.
- **What makes them firm:** a run on the Intel laptop, whose graphics share
  the PC's memory. After it the owner makes them the desktop GPU's own budgets,
  tighter if the results allow it.
- **On record:** the RTX A2000 peaked at 196.36 MB on build `800e8c6`, which
  **misses** the 192 MB target and fails the judged check. On `9f27c0e` five
  processes peaked at 129.50 to 141.84 MB, which meets it. The GPU resources
  peaked at 97.78 MB on both ([DEVICE-RESULTS.md](DEVICE-RESULTS.md#windows-desktop-pc-2026-12-26)).
- **A first launch usually misses it:** with a cold driver shader cache, as a
  new user has, 8 of 9 launches on that card peaked over 192 MB (184.84 to
  198.09) and failed `peak_rss`. Later launches peak near 130 MB
  ([figures](DEVICE-RESULTS.md#first-launch-driver-shader-cache-cold-against-warm)).
  Since the bundled fonts are read without a copy and each asset is in the
  program once, 9 of 9 such launches meet it, at up to 187.04 MB
  ([figures](DEVICE-RESULTS.md#first-launch-a-smaller-demo)), and with the demo
  built for size at up to 176.77
  ([figures](DEVICE-RESULTS.md#first-launch-the-build-settings-undisturbed)).
- A software GL (llvmpipe in CI) keeps textures in the process's memory. It
  prints the rows too, and they say nothing about a graphics card.

### Growth, cache and idle (every target)

- **Plateau**: across runs 2…N (run 1 warms caches), the cache's entries,
  bytes and live offscreen surfaces are **identical** at the end of each run,
  GPU resource count does not increase, and RSS / wasm heap grows by **≤ 8 MB**
  between the end of run 2 and the end of run N (allocator noise; annotations
  added by each run are a few KB). On macOS the 8 MB is judged on the
  physical footprint less the medium zone's dirty pages plus any rise in live
  malloc bytes, with a Core Animation leak guard (departures 13 and 15, below).
- **Cache bound**: cache bytes never exceed the 64 MiB budget; evictions occur
  (the workload visits more pages than fit) and hits outnumber misses over the
  whole workload.
- **Culling**: off-screen pages are neither laid out nor painted; the recorded
  frames paint at most the pages intersecting the viewport (plus one prefetch).
- **Idle**: **0** frames requested in the 2 s after the last repaint.
- **Recovery** (where the platform can lose resources): after a simulated loss
  the document and every annotation render identically: recorded draw ops
  equal and raster difference **0** against the pre-loss frame.
- **Earlier milestones**: M0 parity max 0, M8 geometry byte-identical, M9
  print ops identical; every earlier `--*-check` still passes.

### Growth metric on macOS (departure 13, added after measurement)

This changes **which figure** the 8 MB growth budget is judged on for the two
macOS targets. It changes **no number**, and it was approved by the project
manager after the evidence below; it is not a tightening.

- **macOS demo and macOS app**: growth from the end of run 2 to the end of
  run N is judged on the process's **physical footprint** (`phys_footprint`,
  read with `vmmap -summary` on the suite's own pid at the end of each run,
  outside every timed frame; the figure Activity Monitor and jetsam use).
  Budget unchanged: **≤ 8 MB**. A missing footprint reading **fails** the
  check. RSS is still sampled and reported for every run.
- **Real-leak guard (macOS, judged)**: the resident size of the
  `CoreAnimation` region at the end of runs 3…N may not exceed its size at
  the end of run 2 by more than **0.25 MB**, and must be readable. A leaked
  layer holding a frame adds about 3 MB per run. The cache and surface
  plateau above still applies.
- **Every other target** keeps its metric: RSS on Windows and Linux, the
  wasm heap on the web.

Why: on macOS, `resident_size` (RSS) also counts pages that libmalloc's
medium zone has freed and keeps resident but **clean** (reusable). Across
identical runs that figure moved by +0.64 to +13.87 MB between runs 2 and 3
while the physical footprint moved by under 1 MB, and with the medium zone
turned off (`MallocMediumZone=0`, diagnosis only) RSS growth fell to
+0.56 MB. Evidence, run ids and figures:
[M10-ACCEPTANCE.md](M10-ACCEPTANCE.md), departure 13.

### Growth figure on macOS (departure 15, added after measurement)

This narrows **which part** of the footprint departure 13 judges. It changes
**no number**. The project manager approved it after the evidence below.

- **Judged figure (macOS demo and app)**: the growth from the end of run 2
  to the end of run N of
  `phys_footprint − MALLOC_MEDIUM dirty`, plus `max(0, growth of the
  allocated bytes in every malloc zone)` (the `TOTAL` row of
  `vmmap -summary`). Budget unchanged: **≤ 8 MB**.
- A rise in live malloc bytes is always counted; a fall never offsets
  growth elsewhere. A missing footprint, zone total or Core Animation reading
  **fails** the check. The Core Animation guard of departure 13 is unchanged.
- Raw `phys_footprint` growth and RSS are still reported for every run.

Why: the end-of-run sample is taken just after the loss purge frees the
17 cached page images (about 52 MB). libmalloc's medium zone keeps freed
blocks **dirty** until it hands them back to the system, and
`phys_footprint` counts those pages. In Apple run 49939119016 attempt 1 the
demo's footprint rose +9.9 MB over runs 2 → 3 while `MALLOC_MEDIUM` dirty
rose 8.56 → 18.3 MB and live malloc bytes rose +0.14 MB. Evidence:
[M10-ACCEPTANCE.md](M10-ACCEPTANCE.md), departure 15.

### Aggregation (added before the first measurement)

This clarifies how the figures above are reduced; it changes no number.

- A **frame** is one tick of the workload's controlled 60 Hz clock that
  presents pixels (input delivered, `frame(t)` if the view asked for one,
  cache refresh, render, present). Ticks that draw nothing are not frames.
- **First input latency** is measured once per gesture (each scroll, zoom,
  stroke, resize, key turn and drag turn of every run, about 30 per run).
  The budget applies to the **p95 over gestures**; the max is reported.
- **Steady input latency** is the **median over every other input** of every
  gesture of every run; p95 is reported.
- **Peak memory** is the largest sample taken every 10 frames and at the end
  of each run. On Windows the system's own peak is judged beside it
  ([above](#the-systems-own-peak-added-2026-12-27)).
- **Idle** runs the controlled clock for 2 s after the final run has come to
  rest and counts the frames the view asks for.

## Hands-on (pending, Devon's devices)

Feel rows cannot be measured on a runner: 100-page scroll and page-turn feel
on the iPad with Pencil and touch, a trackpad pinch on the Mac, and the GL web
build on a real GPU. They are recorded as **pending** in the acceptance
document with the same budgets as the nearest CI target where a number exists.
