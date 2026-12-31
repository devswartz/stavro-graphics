# Device results

What each machine measured against the budgets of [M10-BUDGETS.md](M10-BUDGETS.md) and [M11-BUDGETS.md](M11-BUDGETS.md). The budgets are the same on every device: a row that misses one says **FAIL**.

The hosted CI runners have no graphics card. Their GPU rows are Skia's GPU code running on a software driver (Mesa llvmpipe, SwiftShader), so they show that the path works, not how fast a card is. The four devices under [To measure](#to-measure) are the ones that answer that.

## Results

Times are in ms. "Frame" is median / p95 / p99. "Latency" is the first input's p95 / the steady median for M10, and the first / the steady median for M11. "Create" is a new window or area to its first frame, cold / warm median / warm p95. Memory is in MB.

### CI runners

Desktop run 51474258776, web run 51474258738 and Apple run 51474258678, all on commit `46ac6db`. Every judged step passed. The hosted runners differ from run to run by a factor of 1.3 or more, so compare rows of one run and not of two.

**M10, the 100-page document**

| Machine | Renderer | Frame | Latency | Peak memory | Growth | Result |
| --- | --- | --- | --- | --- | --- | --- |
| Windows Server 2025, EPYC 9V45, 4 cores, 16 GB | CPU | 7.11 / 10.96 / 13.18 | 13.22 / 5.86 | 147.60 | 0.31 | pass |
| Ubuntu 24.04, Xeon Platinum 8573C, 4 cores, 15.61 GB | CPU | 11.54 / 16.79 / 18.77 | 18.14 / 9.44 | 153.42 | 0.44 | pass |
| macOS 15, Apple M1 (virtual), 3 cores, 7 GB, the app | CPU | 12.55 / 17.90 / 22.53 | 22.80 / 11.49 | 279.72 | 1.01 | pass |
| the same, the winit demo | CPU | 11.50 / 19.44 / 23.82 | 23.38 / 10.41 | 264.52 | 0.37 | pass |
| Headless Chrome 159 on Ubuntu, EPYC 9V74 | WebGL 2 on SwiftShader | 9.4 / 18.7 / 23.6 | 29.0 / 7.3 | heap 160.06, GPU 95.97 | 0 | pass |
| the same | CPU (wasm) | 65.0 / 94.9 / 125.2 | 105.4 / 58.4 | heap 160.06 | 0 | pass |

**M11, windows and areas opened and closed**

| Machine | Renderer | Frame | Create | Dispose median / p95 | Growth | Result |
| --- | --- | --- | --- | --- | --- | --- |
| Windows shell | CPU (`auto`: no usable GL) | 0.80 / 3.12 / 3.74 | 77.9 / 27.0 / 29.3 | 0.6 / 1.8 | 0.55 | pass |
| Windows shell | GL on llvmpipe | 2.66 / 4.55 / 22.96 | 379.3 / 28.6 / 30.5 | 0.6 / 2.1 | 1.11 | pass (not a judged CI step) |
| Linux winit shell | CPU | 1.12 / 3.02 / 3.22 | 33.3 / 16.0 / 16.7 | 0.2 / 0.4 | 0.0 | pass |
| Linux winit shell | GL on llvmpipe | 3.25 / 6.63 / 7.05 | 102.6 / 21.3 / 21.9 | 0.1 / 0.2 | 0.0 | pass (not a judged CI step) |
| Linux GTK, scale 1 | CPU raster, shown by GSK on llvmpipe | 6.76 / 13.55 / 64.38 | 271.6 / 110.3 / 115.2 | 3.7 / 4.0 | 0.0 | pass |
| Linux GTK, scale 2 | the same | 23.37 / 41.24 / 75.87 | 300.1 / 140.4 / 145.1 | 4.6 / 5.0 | 0.0 | pass, but see below |
| macOS app | CPU | 13.93 / 18.75 / 25.79 | 434.6 / 105.2 / 160.3 | 17.0 / 29.0 | 0.46 | pass |
| Web | WebGL 2 on SwiftShader | 3.9 / 9.5 / 12.1 | warm median 69 | 48 / — (max 70) | 0 | pass, but see below |
| Web | CPU (wasm) | 4.9 / 27.3 / 149.5 | warm median 44 | 17 / — (max 28) | 0 | pass |

- A dash is a figure the report does not have. The GTK cold create runs on the Mesa shader cache that an earlier launch filled; on an empty cache it took 1472 ms.
- **GTK at scale 2 had little room under its 25 ms frame median** (it has more since `af2e94a`, see the next point). On the commit before, `e97f51f` (run 51471224320), it was 25.84 ms and that step failed. The runner was slow, not the code: five alternating local runs of each gave a median of 14.41 ms on `afa65e6` and 14.38 ms on `e97f51f`. Most of a frame is GSK showing the picture on a software driver.
- **Where that time went, and the change after it.** Two parts of a full repaint were avoidable. The window's CSS leaves GTK without an opaque region (`SOLID_CSD_CSS` in `gtk/src/window.rs`), so GSK cleared the whole area before drawing over it. And a frame whose every tile changed was uploaded as one 10 MB texture, which costs more on llvmpipe than its tiles do. The host now declares its area opaque, always presents tiles, and draws the one-colour parts of a tile without a texture. The budgets and the way frame time is measured are unchanged. Screenshots of the whole window from both builds are identical in 14 states (first frame, zoom, scroll, two resizes, unfocused, unfocused scroll; scale 1 and 2).

  Local runs at scale 2, the two builds alternating, in the Ubuntu 24.04 container (GTK 4.14) on 4 CPUs of a shared machine under heavy load (15 to 35):

  | Measure | Before | After |
  | --- | --- | --- |
  | Process CPU per full-area frame, median of each run, 5 runs (ms) | 56.9, 57.0, 56.4, 53.5, 47.8 (middle 56.4) | 36.8, 50.0, 48.7, 38.5, 33.2 (middle 38.5) |
  | The same, 10th percentile of each run (ms) | 39.1, 33.4, 39.1, 38.6, 32.1 (middle 38.6) | 26.2, 31.5, 31.0, 25.9, 24.3 (middle 26.2) |
  | Judged frame median, first series, 6 runs (ms) | 26.49, 26.33, 28.69, 26.07, 28.27, 29.90 (middle 27.38) | 24.93, 29.91, 25.71, 27.11, 27.21, 31.37 (middle 27.16) |
  | Judged frame median, second series, 6 runs (ms) | 25.26, 26.24, 26.31, 24.28, 28.09, 26.56 (middle 26.28) | 22.24, 29.57, 23.11, 20.05, 24.07, 26.96 (middle 23.59) |

  The CPU time is the sum over all threads, with a `glFinish` before each swap, and only shows the cost of the work. The judged median is wall time and moves with the load; another check of ours ran during part of the first series.

  The judged CI runs, frame median / p95 / p99 in ms (one run each, and the runners differ):

  | Commit | Run | Scale 1 | Scale 2 |
  | --- | --- | --- | --- |
  | `e97f51f`, before | 51471224320 | 7.89 / 15.61 / 68.95 | 25.84 / 45.43 / 79.82 (failed) |
  | `46ac6db`, before | 51474258776 | 6.76 / 13.54 / 64.38 | 23.36 / 41.24 / 75.87 |
  | `fb2609c`, before | 51479063379 | 6.33 / 13.75 / 87.12 | 22.87 / 40.26 / 78.59 |
  | `af2e94a`, after | 51735777870 | 5.31 / 11.65 / 46.69 | 16.87 / 31.78 / 58.82 |
- **The Windows GL shell can miss the 500 ms cold create.** It took 581 ms on `e97f51f`, on a Xeon Platinum 8573C runner, and 379 ms here.
- **Where the web's WebGL create and close time goes, and the change after it.** A closed area's `loseContext()` waits in the browser's GPU process until that context's queued work is done. Nearly all of that work is SwiftShader compiling the two shader programs of the first frame (solid shapes and text), which every new context does again. Three parts were avoidable:
  - The programs were only queued when the first frame was submitted. They now start before the page is laid out, so the compile runs beside the layout.
  - Each new context asked for 16 WebGL extensions, about 1 ms of round trip each. It now asks for the three that Skia uses: context setup took 26 ms before and 13 ms after.
  - The first area's background shader warm-up ran between the open and close cycles of the device check: 24 slices, whose compiles held up other areas. This was most of the dispose p95. The warm-up now rests until no area has opened or closed for 500 ms. The slices still run, later, and the page does not report idle before they are done.

  The budgets and the measuring code are unchanged. Local runs on 8 threads of a shared machine under heavy load (13 to 42), headless Chromium with the CI flags. "Before" is commit `fb2609c`. "After" also contains the page turn change `6907820` that was merged from main.

  `?device-check`, M11 areas, WebGL 2 on SwiftShader, 6 runs of each build, alternating (ms):

  | Measure (budget) | Before | After |
  | --- | --- | --- |
  | Dispose median (50) | 55.9, 39.3, 53.3, 44.7, 49.1, 41.0 (middle 46.9) | 14.7, 18.2, 14.9, 25.7, 24.6, 12.5 (middle 16.6) |
  | Dispose p95 (100) | 212.4, 121.5, 178.5, 124.8, 185.8, 111.0 (middle 151.7) | 27.3, 32.7, 40.6, 39.7, 50.7, 28.4 (middle 36.2) |
  | Create, cold (1000) | 71.6, 59.5, 115.1, 64.8, 62.3, 44.8 (middle 63.6) | 38.7, 54.0, 44.9, 88.0, 64.6, 50.6 (middle 52.3) |
  | Create, warm median (300) | 67.2, 49.5, 63.7, 58.6, 63.9, 50.4 (middle 61.2) | 35.7, 50.7, 39.4, 75.7, 58.5, 40.6 (middle 45.7) |
  | Create, warm p95 (500) | 85.0, 59.5, 79.2, 72.3, 79.3, 62.3 (middle 75.8) | 45.5, 60.7, 47.3, 94.8, 76.7, 48.5 (middle 54.6) |

  Heap growth was 0 in every run.

- **The dispose figure of `web/parity/run.mjs` improves only a little, and has no comfortable margin.** That is the 48 ms in the table above; it was 57 ms on `afa65e6` and 41 ms on `e97f51f`. The script records it without judging it, and its clock includes the test driver's round trips to the browser. It closes each area as soon as the first frame is reported, so the rest of the two compiles is still ahead, and page code cannot avoid or share them: each area has its own context, which the loss recovery needs. The figure follows the load of the machine: the same build gave medians from 41 to 148 ms. In 6 separate runs of each build the two could not be told apart (middle of the medians 49 before, 50 after). With both builds open at once and their cycles alternating, 30 of each per round:

  | Close to gone (ms) | Before | After |
  | --- | --- | --- |
  | WebGL, median of each round, 6 rounds | 118, 148, 109, 93, 107, 41 (middle 108) | 89, 138, 93, 83, 92, 33 (middle 90.5) |
  | WebGL, p95 | 135, 196, 142, 126, 162, 53 (middle 138.5) | 146, 192, 144, 116, 161, 46 (middle 145) |
  | CPU renderer, median, 5 rounds | 10, 8, 14, 15, 11 (middle 11) | 11, 10, 12, 13, 12 (middle 12) |

  The CPU renderer's create median did not change either (middle 42 before, 38 after).

**`--device-check` in the same runs** (informational: it does not decide whether CI passes)

| Machine | Suite and renderer | Frame | Latency | Create | Peak memory / growth | Result |
| --- | --- | --- | --- | --- | --- | --- |
| Windows | M10, GL on llvmpipe | 3.34 / 13.40 / 27.43 | 46.16 / 2.94 | — | 342.11 (GPU cache 191.39) / −7.27 | **FAIL**: peak memory (budget 192) |
| | M11 shell, GL on llvmpipe | 3.23 / 5.71 / 25.71 | 33.61 / 2.84 | 427.0 / 32.5 / 38.0 | — / 3.63 | pass |
| | M10, CPU | 7.35 / 11.78 / 14.45 | 14.48 / 6.11 | — | 150.55 / 0.29 | pass |
| | M11 shell, CPU | 0.77 / 2.92 / 3.34 | 0.76 / 0.23 | 60.7 / 25.4 / 29.5 | — / 0.31 | pass |
| Linux | M10, GL on llvmpipe | 4.15 / 13.87 / 19.17 | 29.13 / 3.21 | — | 455.73 (GPU cache 191.39) / 75.49 | **FAIL**: peak memory (budget 192) and growth (budget 8) |
| | M11 shell, GL on llvmpipe | 3.21 / 6.55 / 7.79 | 7.88 / 3.44 | 102.1 / 21.1 / 21.7 | — / 0.0 | pass |
| | M10, CPU | 11.29 / 16.14 / 17.99 | 18.32 / 9.38 | — | 153.20 / 0.41 | pass |
| | M11 shell, CPU | 1.11 / 2.86 / 3.32 | 1.80 / 0.51 | 32.8 / 15.9 / 16.5 | — / 0.0 | pass |
| macOS app | M10, CPU | 13.09 / 19.77 / 24.11 | 22.10 / 12.90 | — | 262.08 / 0.24 | pass |
| | M11, CPU | 14.45 / 19.61 / 23.98 | 18.77 / 15.85 | 247.2 / 98.8 / 171.2 | — / −0.08 | pass |
| Web | M10, WebGL 2 on SwiftShader | 9.4 / 18.5 / 23.4 | 27.8 / 7.3 | — | heap 160.06 / 0 | pass |
| | M11 areas, WebGL 2 on SwiftShader | — | — | 49.9 / 48.9 / 58.0 | — / 0 | **FAIL**: dispose p95 108.4 (budget 100); its median was 31.3 |

### On the development machine

One local run of `--device-check` with the shared GL context, on the development machine (Debian 13, Core i9-13900T limited to 8 threads, 24 GB, Xvfb, Mesa llvmpipe). Other work can share this machine, so read the pattern and not the exact times.

| Suite | Renderer | Frame | Latency | Create | Memory | Result |
| --- | --- | --- | --- | --- | --- | --- |
| M10 | GL on llvmpipe | 2.64 / 11.18 / 16.15 | 19.41 / 2.31 | — | peak 433.13 (GPU cache 191.39), growth 58.92 | **FAIL**: peak memory (budget 192) and growth (budget 8) |
| M11 shell | GL on llvmpipe | 2.30 / 5.55 / 7.78 | 5.60 / 2.26 | 93.0 / 18.1 / 23.4 | growth 0.0 | pass |
| M10 | CPU | 9.45 / 14.35 / 17.98 | 16.18 / 8.46 | — | peak 152.42 | pass |
| M11 shell | CPU | 0.83 / 2.84 / 5.06 | 1.30 / 0.34 | 25.9 / 12.0 / 19.3 | growth 0.0 | pass |

A software driver keeps its textures in the process's own memory, which is why the M10 memory rows miss (measured [below](#where-the-memory-growth-comes-from)). A graphics card may keep them elsewhere; the rows below will show it. The 192 MB memory budget was set for the CPU renderer, and GPU runs are judged at it too: there is no separate one for GL on the desktop.

### Where the memory growth comes from

Two rows needed an explanation: the Windows core check, once at 7.47 MB against its budget of 8 MB, and the Linux GL row above, over both memory budgets. The budgets and the way they are measured are unchanged.

**Windows, the headless core check (`--integration-check`): no leak found, and no code changed for it.** The check opens and closes an area 5 times as a warm-up and then 50 times more, and reports the change in resident memory over the 50.

- The figure flips between two levels from one CI run to the next. In 24 runs, resident memory after the warm-up was always about 28 to 29 MB. In 10 of them it grew by 0.2 to 0.7 MB. In 13 it grew by 5.3 to 7.0 MB, and in one by 3.7 MB. Run 51474258776 on `46ac6db` gave 6.26 MB and run 51479063379 on `fb2609c` gave 0.69 MB, and only documentation differs between them.
- The same shared code on Linux grows by 0.01 MB in each of 10 runs. A heap tracker put the live heap at 6.72 MB before the 50 cycles and 6.73 MB after, in the same number of blocks. The check's own counts of areas, surfaces and cache entries return to 0 on every platform.
- So this looks like the Windows allocator keeping freed pages, not something the library holds. That is an inference: the Windows heap itself was not inspected. A run can still come close to 8 MB.

**Linux, M10 on GL (`--perf-check --renderer=gpu`): the allocator, plus a cache that was too large.**

- The live heap at the end of the three runs was 255.6, 253.9 and 253.8 MB, so nothing leaks. Resident memory rose because free memory inside glibc's heap went from 4 to 40 to 99 MB.
- llvmpipe keeps textures in the process's heap. Each run ends by losing the GL context and drawing again on a new one. The 6.5 MB page textures are freed and allocated again, the driver's small blocks land in the holes, and the new textures no longer fit. With glibc told to give every large block its own mapping (`MALLOC_MMAP_THRESHOLD_=131072`, a diagnostic run only) the growth was 2.46 MB before the change below and 8.19 MB after it (one run each). It is bounded: over 8 runs the figure levels off.
- Skia's cache of GPU resources had its default limit of 256 MiB, and 191 MB of it was full. About half was left over from earlier pages and free to drop. **The desktop's shared GL context now has a limit of 96 MiB, the value the web page already used.** What a frame uses is never dropped.

Before is the CI build of `fb2609c`; after is the same tree with the limit. Development machine, Mesa llvmpipe, in MB, median (lowest to highest):

| Suite | | Runs | GPU cache | After run 1 | Peak | Growth | Result |
| --- | --- | --- | --- | --- | --- | --- | --- |
| M10, GL | before | 10 | 191.39 | 361 (360 to 367) | 438 (426 to 448) | 66.0 (50.2 to 73.6) | **FAIL**: both budgets |
| | after | 11 | 97.78 | 275 (274 to 284) | 420 (411 to 438) | 55.4 (36.3 to 69.8) | **FAIL**: both budgets |
| M10, CPU | before | 5 | — | 117 | 151.2 (147.1 to 151.3) | 0.44 (0.36 to 0.63) | pass |
| | after | 5 | — | 117 | 151.8 (150.4 to 151.8) | 0.35 (0.34 to 0.49) | pass |
| Core check | before | 5 | — | — | — | 0.01 (all) | pass |
| | after | 5 | — | — | — | 0.01 (all) | pass |

- **The limit halves the GPU cache and the live heap falls by about 70 MB, but the Linux GL row still fails.** Fragmentation takes most of the saving back by run 3. Only an allocator setting removes that part, and setting it from the program needs `unsafe`, which is not approved here. The peak would miss its budget even without fragmentation: with large blocks mapped separately, run 1 still ended at 266 MB.
- A graphics card's driver may keep textures outside the process. On the one card measured so far it does not appear: growth 0.32 MB, though one build peaked at 196.36 MB, over the judged 192 MB budget, so it fails (a later build stayed under 192; [Named devices](#named-devices)).
- Frame times did not change: over five before and after runs side by side, the frame medians were 10.6, 11.1, 13.6, 17.0 and 20.3 ms before and 11.1, 11.1, 13.7, 15.7 and 20.7 ms after. The machine was busy, so only the pairs compare; for the same reason some of these runs missed the frame-time budget, and "Result" is about memory.

### Named devices

Rows with no figures are empty until someone runs them. The Windows desktop PC and browser rows are from 2026-12-26; [the desktop runs](#windows-desktop-pc-2026-12-26) and [the browser runs](#browser-on-the-same-pc-2026-12-26) are described below.

| Device | Identity (GPU, CPU, OS) | Suite and renderer | Frame | Latency | Create | Peak memory / growth | Result | Date, commit |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Windows desktop PC | NVIDIA RTX A2000 12GB (driver 597.21), Intel i9-14900, 64 GB, Windows 11 Pro 10.0.26300 | M10, GPU | 0.28 / 5.91 / 8.47 | 9.63 / 0.37 | — | 196.36 MB (GPU cache 97.78) / 0.32 MB | **FAIL: peak over the judged 192 MB** (196.36) | 2026-12-26, `800e8c6` |
| | | M11 shell, GPU | 0.51 / 2.88 / 3.54 | 1.84 / 0.48 | cold 200.19; warm 35.05 / 43.38 | — / 0.5 MB | pass | 2026-12-26, `800e8c6` |
| | | M10, CPU | 7.16 / 11.16 / 13.40 | 12.81 / 5.77 | — | 155.34 MB / 0.59 MB | pass | 2026-12-26, `800e8c6` |
| | | M11 shell, CPU | 1.18 / 4.03 / 5.07 | 1.65 / 0.42 | cold 64.34; warm 32.84 / 41.67 | — / −4.88 MB | pass | 2026-12-26, `800e8c6` |
| Intel laptop | | M10, GPU | | | | | | |
| | | M11 shell, GPU | | | | | | |
| | | M10, CPU | | | | | | |
| | | M11 shell, CPU | | | | | | |
| Mac | | M10, CPU | | | | | | |
| | | M11 app, CPU | | | | | | |
| iPad | | M10, CPU | | | | | | |
| | | M11 areas, CPU | | | | | | |
| Browser with a real GPU | Chrome for Testing 159, same PC; WebGL 2 is ANGLE Direct3D11 on the RTX A2000 12GB | M10, WebGL 2 | 1.5 / 21.8 / 33.4 | 33.4 / 2.0 | — | heap 160.06 MB, GPU 86.64 MB / 0 MB | pass | 2026-12-26, `800e8c6` |
| | | M11 areas, WebGL 2 | — | — | cold 27.1; warm 28.4 / 36.7 | — / 0 MB | pass | 2026-12-26, `800e8c6` |
| | | M10, CPU | 73.3 / 150.0 / 187.9 | 135.5 / 63.2 | — | heap 160.06 MB / 0 MB | pass | 2026-12-26, `800e8c6` |
| | | M11 areas, CPU | — | — | cold 51.1; warm 41.1 / 53.8 | — / 0 MB | pass | 2026-12-26, `800e8c6` |

The Mac and the iPad have CPU rows only: the Apple hosts have no Metal renderer yet ([METAL-PROPOSAL.md](METAL-PROPOSAL.md)).

#### Windows desktop PC, 2026-12-26

The Windows x64 demo from CI run 51795928331 (commit `800e8c6`), not built locally. Frame is median / p95 / p99 and latency is first p95 / steady median, in ms. Main display 2560 × 1440 at 143 Hz and 100 % scale. The PC was not used during the runs (no keyboard or mouse input), but it was not empty: a game client and a remote-desktop service stayed running.

- **The GPU rows ran on the graphics card.** The program's reports name only the GL platform (`WGL`), not `GL_RENDERER`, so this was checked from outside. Each GPU process loaded NVIDIA's GL driver (`nvoglv64.dll`) and was listed by `nvidia-smi pmon`; the CPU processes did neither. A separate WGL context on the same PC reported `NVIDIA RTX A2000 12GB/PCIe/SSE2`, version `4.6.0 NVIDIA 597.21`.
- **M10 on the GPU: peak resident memory 196.36 MB, over the judged 192 MB budget, so it fails** ([M10-BUDGETS.md](M10-BUDGETS.md)). It was reached in the first of the three runs (runs 2 and 3 ended at 178.59 and 178.91 MB). The program's "MB" here and below is MiB (bytes / 1,048,576). Growth is 0.32 MB against 8. On llvmpipe the same suite peaked near 420 MB and grew about 55 MB.
- **Graphics memory:** Skia's own count peaked at 97.78 MiB, just above its 96 MiB cache limit (which Skia may exceed while resources are in use), and stayed flat over the runs (93.48, 93.54, 93.54 MiB at the end of each). Windows' per-process counter, sampled once a second, read 136.8 MB dedicated and 23.4 MB shared in the one sample that fell inside the M10 run, so that is not a measured peak. The budgets have no separate figure for graphics memory on the desktop.
- **Idle:** 0 frames requested at rest in all four suites.
- **Context loss:** `scripts/recovery-summary.py` passes on the GPU shell and M10 reports: a new GL context per loss (1 in the shell, 3 in M10) with the same pixels, and the CPU fallback keeps the state.

#### Windows desktop PC, 2026-12-26, second build

The Windows x64 demo from CI run 51965403102 (commit `9f27c0e`), which asks the driver for the GL reset status at every present. Same PC and driver, with other programs running: the lock that keeps other timed work off the PC was held, but in the three held periods (55, 142 and 36 s) other processes still used about 6.5, 2.5 and 4.3 CPU cores on average (game engine and Python processes, and a game client). Memory is the Windows working set; every "MB" from the program is MiB. No keyboard or mouse input.

M10 `--perf-check`, one row per process. Each process has three runs. Frame is median / p95 / p99 in ms (budgets 25 / 50 / 100), latency is first p95 / steady median. "Peak" names the run whose end sample equals the process peak; the report does not time-stamp samples, so "between samples" means no end sample equals it.

| Process | Frame | Latency | Process peak, run | End of run 1 / 2 / 3 | GPU cache peak | Growth | Idle frames |
| --- | --- | --- | --- | --- | --- | --- | --- |
| GPU 1 | 0.68 / 16.02 / 28.49 | 19.77 / 0.97 | 141.84, run 3 | 139.88 / 141.02 / 141.84 | 97.78 | 0.82 | 0 |
| GPU 2 | 0.60 / 13.73 / 23.57 | 15.71 / 0.81 | 129.50, run 3 | 128.88 / 128.78 / 129.50 | 97.78 | 0.72 | 0 |
| GPU 3 | 0.63 / 11.89 / 24.51 | 18.63 / 0.91 | 130.49, run 3 | 127.62 / 130.05 / 130.49 | 97.78 | 0.44 | 0 |
| GPU 4 | 1.10 / 22.30 / 33.99 | 22.46 / 1.50 | 129.67, run 3 | 128.28 / 129.14 / 129.67 | 97.78 | 0.53 | 0 |
| GPU 5 | 1.08 / 19.52 / 33.49 | 26.23 / 1.31 | 129.79, run 3 | 127.96 / 129.75 / 129.79 | 97.78 | 0.04 | 0 |
| CPU 1 | 19.05 / 35.53 / 45.27 | 43.56 / 17.54 | 142.63, between samples | 122.63 / 123.85 / 124.10 | — | 0.25 | 0 |
| CPU 2 | 17.97 / 35.78 / 46.32 | 38.42 / 16.24 | 142.46, between samples | 122.49 / 123.83 / 123.93 | — | 0.10 | 0 |

- **All seven M10 processes pass every check they judge.** The five GPU peaks are under the judged 192 MB ([M10-BUDGETS.md](M10-BUDGETS.md#desktop-gpu-memory-targets-not-budgets)). The 196.36 MB of the first build did not recur, and it stays on record.
- **The reset check is available** on this driver as `glGetGraphicsResetStatus`. Each M10 GPU process made 2,481 reset queries over 4 contexts; `--smoke --renderer=gpu` made 75 queries with no loss. The statuses in the loss tests are injected; no driver was reset.
- **`--smoke --renderer=gpu` passes:** `recovery` has `"pass": true`, `"failed": []` and 5 new contexts. Draw median 1.05 ms, steady latency median 0.95 ms, 153.8 MiB resident, 0 idle frames requested.
- **The GPU runs used the graphics card:** each loaded `nvoglv64.dll` and was listed by `nvidia-smi pmon`; the CPU runs did neither.

The M11 shell GPU check ran four times. Once was planned; the first missed, so it was repeated.

| Run | Cold create (budget 500 ms) | Warm median / p95 (150 / 250) | Frame median / p95 / p99 | Latency first / steady | Growth, MiB (8) | Result |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | **751.60** | 101.93 / 120.02 | 1.57 / 5.21 / 11.89 | 4.63 / 1.84 | 1.25 | **FAIL** (cold create) |
| 2 | 199.88 | 51.51 / 103.44 | 0.77 / 3.86 / 6.52 | 1.02 / 0.44 | −0.75 | pass |
| 3 | **573.21** | 91.75 / 117.96 | 1.49 / 5.19 / 7.95 | 1.83 / 0.54 | −0.50 | **FAIL** (cold create) |
| 4 | 256.47 | 82.70 / 102.94 | 1.33 / 5.25 / 10.57 | 3.59 / 1.51 | −0.23 | pass |

**Cold create on the GPU missed in two of four runs.** Every other check passed in all four. The first build's one run measured 200.19 ms. The cause is not known; [28 more runs](#cold-create-28-more-runs) did not repeat it.

##### Cold create, 28 more runs

A follow-up on the two misses above: the same check (`--shell-smoke --renderer=gpu`), a fresh process each time, on the CI builds of `800e8c6` and `9f27c0e` in turn (old, new, old, new). Holds 1 and 2 ran the two builds from where they were unpacked; hold 3 also ran each build from a new copy of its folder, then from that copy again. An update of the job runner fell between holds 2 and 3 and cut no run.

"Other cores" is all CPU time on the PC except the demo process, in cores, over the 2 s before the launch and over the run; it includes the antivirus scanner, the driver and the sampling tool. "GPU %" is the mean over the 2 s before and the highest sample during the run (every 200 ms, the demo included). Defender is its CPU time over the run in seconds.

| Run | Hold | Build | Launched from | Cold create ms (budget 500) | Other cores before / during | GPU % before / during | Defender CPU s |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 1 | `800e8c6` | installed path | 273.8 | 0.47 / 2.46 | 7 / 13 | 1.09 |
| 2 | 1 | `9f27c0e` | installed path | 231.2 | 1.60 / 2.37 | 4 / 14 | 1.45 |
| 3 | 1 | `800e8c6` | installed path | 254.8 | 2.42 / 2.68 | 3 / 13 | 0.98 |
| 4 | 1 | `9f27c0e` | installed path | 250.3 | 1.85 / 2.60 | 2 / 12 | 0.41 |
| 5 | 1 | `800e8c6` | installed path | 244.1 | 1.82 / 2.65 | 1 / 22 | 0.84 |
| 6 | 1 | `9f27c0e` | installed path | 232.5 | 0.91 / 2.62 | 3 / 12 | 0.67 |
| 7 | 1 | `800e8c6` | installed path | 252.1 | 0.65 / 2.21 | 2 / 13 | 0.97 |
| 8 | 1 | `9f27c0e` | installed path | 235.3 | 1.63 / 2.55 | 2 / 13 | 1.31 |
| 9 | 2 | `800e8c6` | installed path | 272.7 | 1.26 / 2.28 | 7 / 16 | 0.86 |
| 10 | 2 | `9f27c0e` | installed path | 248.5 | 1.77 / 2.43 | 2 / 12 | 0.64 |
| 11 | 2 | `800e8c6` | installed path | 237.0 | 1.32 / 2.46 | 1 / 12 | 0.66 |
| 12 | 2 | `9f27c0e` | installed path | 232.1 | 1.64 / 2.27 | 4 / 12 | 0.59 |
| 13 | 2 | `800e8c6` | installed path | 249.6 | 0.86 / 2.29 | 2 / 16 | 0.89 |
| 14 | 2 | `9f27c0e` | installed path | 265.0 | 2.09 / 2.62 | 2 / 12 | 1.23 |
| 15 | 2 | `800e8c6` | installed path | 231.4 | 1.77 / 2.35 | 4 / 12 | 0.64 |
| 16 | 2 | `9f27c0e` | installed path | 244.8 | 1.77 / 2.64 | 2 / 12 | 0.94 |
| 17 | 3 | `800e8c6` | new copy, 1st launch | 347.1 | 4.65 / 6.44 | 7 / 9 | 8.31 |
| 18 | 3 | `9f27c0e` | new copy, 1st launch | 243.9 | 1.66 / 3.55 | 5 / 12 | 4.97 |
| 19 | 3 | `800e8c6` | same copy, 2nd launch | 242.0 | 2.93 / 4.10 | 4 / 10 | 6.73 |
| 20 | 3 | `9f27c0e` | same copy, 2nd launch | 284.2 | 1.67 / 3.55 | 5 / 12 | 4.19 |
| 21 | 3 | `800e8c6` | new copy, 1st launch | 275.4 | 2.34 / 3.34 | 4 / 17 | 4.39 |
| 22 | 3 | `9f27c0e` | new copy, 1st launch | 251.2 | 1.57 / 3.52 | 3 / 11 | 4.19 |
| 23 | 3 | `800e8c6` | same copy, 2nd launch | 268.5 | 1.42 / 2.68 | 5 / 14 | 1.92 |
| 24 | 3 | `9f27c0e` | same copy, 2nd launch | 275.9 | 1.19 / 2.96 | 3 / 13 | 3.48 |
| 25 | 3 | `800e8c6` | new copy, 1st launch | 264.6 | 2.54 / 2.78 | 3 / 12 | 3.23 |
| 26 | 3 | `9f27c0e` | new copy, 1st launch | 302.2 | 1.33 / 3.98 | 2 / 16 | 6.45 |
| 27 | 3 | `800e8c6` | same copy, 2nd launch | 274.5 | 3.00 / 4.61 | 2 / 14 | 7.66 |
| 28 | 3 | `9f27c0e` | same copy, 2nd launch | 253.3 | 2.44 / 3.49 | 5 / 12 | 4.02 |

What the runs show:

- **The miss did not recur.** All 28 runs pass, 231.2 to 347.1 ms, and every other shell check passed in them. This does not clear the two misses: they **stay recorded as FAIL** and their cause is not known.
- **Build:** no sign that the newer build is slower. In the 16 alternating runs the median is 250.9 ms for `800e8c6` and 240.1 ms for `9f27c0e`. In all, `9f27c0e` has missed in 2 of 18 shell runs on this PC and `800e8c6` in 0 of 15; that is too few to tell the builds apart.
- **Load:** the slowest run here (347.1 ms) was also the most loaded (6.44 other cores, the most Defender time), and over the 28 runs cold create rises with the other cores during the run (correlation 0.72), so load seems to add to it (inference). It did not produce a miss. The PC was not quiet: every run had at least 2.2 other cores busy.
- **Run order and first launch:** (these launches probably had a warm driver shader cache, see below) neither the first launch after download of each build (runs 1 and 2) nor the first launch of a new copy came near the budget.
- **Driver shader cache:** no file in NVIDIA's `GLCache` folder was written during any run. That fits the later finding that the driver knows a program by its file name and content, not its folder. So all 28 runs probably had a warm cache (inference; [first launch](#first-launch-driver-shader-cache-cold-against-warm)).
- **GPU clocks:** the card was in its idle state (P8) before every run, so that state alone does not explain a miss.

What the timer covers, read from the code (`App::open_window`): creating the window, the GL display, context and surfaces, Skia's GL interface, the drawing area, and the first paint and present. Process start is outside it. The reset check added after `800e8c6` falls inside it: the context is asked for with reset notification, one extension and one function are looked up, and the driver is asked once before the first swap. The reports carry one total and no phases, so which step was slow in the two misses cannot be told. The shell report now records a time for each step ([below](#cold-create-step-by-step)), so the next miss will show it.

##### Cold create, step by step

The same check on the CI build of `99b97b1` (M0 run 52005578115), the first with step times. Six GPU processes and one CPU process ran one after another in one held quiet period of 58 s on 2026-12-26. Other programs' load and the GL renderer's name were not recorded in this period. All seven pass every check. In ms; the budget is 500 for the cold create and 150 / 250 for the warm one.

| Run | Cold create | GL display and hidden window | Drawing area | Show window | First present | First paint | Native menu | Remaining named steps | Other | Warm median / p95 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 407.3 | 271.7 | 43.9 | 31.9 | 28.5 | 8.1 | 7.2 | 15.4 | 0.7 | 53.0 / 71.2 |
| 2 | 233.0 | 143.2 | 27.9 | 28.0 | 15.5 | 4.6 | 4.2 | 8.7 | 0.9 | 40.1 / 54.7 |
| 3 | 212.6 | 135.3 | 25.1 | 23.2 | 12.8 | 3.8 | 3.8 | 8.3 | 0.4 | 35.0 / 55.3 |
| 4 | 200.4 | 120.5 | 26.7 | 20.3 | 13.7 | 4.7 | 4.4 | 9.6 | 0.4 | 34.5 / 51.3 |
| 5 | 207.3 | 128.1 | 24.8 | 25.3 | 12.7 | 4.3 | 3.9 | 7.7 | 0.4 | 35.0 / 70.6 |
| 6 | 203.4 | 116.6 | 26.0 | 31.1 | 13.4 | 4.5 | 3.3 | 7.9 | 0.6 | 37.5 / 60.4 |

- **The GL display and its hidden window take most of it:** 57 to 67 % in every run. Run 1 was the first launch of this copy; it was the slowest, and most of the difference is in that step (271.7 against 116.6 to 143.2). The step creates the first window and the WGL display, so loading the graphics driver probably falls there (inference).
- **The reset check's lookup took 2 to 4 µs,** and creating the context, which now asks for reset notification, 0.4 to 0.8 ms. The query before the first swap is part of the first present (12.7 to 28.5 ms) and is not timed alone.
- **CPU, one run:** cold 166.4: show window 68.5, drawing area 53.9, window 21.6, native menu 9.5, first paint and present 8.1, accessibility adapter 3.7, small steps 0.4, other 0.7.
- **This does not explain the two misses.** No run here missed; a later run with step times did ([below](#first-launch-driver-shader-cache-cold-against-warm)). The misses came from a build without step times, so which step was slow in them is still not known.

##### First launch: driver shader cache cold against warm

A first launch is what a new user gets. NVIDIA's driver keeps compiled shaders per program on this PC. A new pair of files appears in its `GLCache` folder when the demo runs under a **new file name** (the same bytes) or with **new content** under a known name; a byte copy in a **new folder** under a known name writes none. So a fresh copy under a new name gives this process alone a cold cache. The shared cache was not cleared and no driver setting was changed. Fresh processes on 2026-12-26, 18:32 to 18:36, cold, warm and folder copy mixed; other programs used 9 to 32 % of the CPU.

M10 on the GPU (local release build of `5b26f59`), MB as in the reports; judged budget 192 (`peak_rss`):

| Launch | New `GLCache` files | Process peak | End of the run | Result |
| --- | --- | --- | --- | --- |
| Cold (new name), 4 runs | 2 each | 197.50, 195.38, 196.15, 198.09 | 176.30 to 176.71 | **FAIL, 4 of 4** |
| Cold (first launch of the five builds of the [cache-size test](#gpu-cache-size-on-this-pc)) | 2 each | 184.84, 196.77, 196.37, 197.28, 197.04 | 164.77 to 177.39 | 1 pass, **4 FAIL** |
| Warm (same file again), 5 runs | 0 | 129.80 to 130.87 | not listed | pass, 5 of 5 |
| Known name in a new folder, 2 runs | 0 | 141.78, 141.06 | 139.83, 138.21 | pass, 2 of 2 |

- **A first launch does not reliably pass the judged 192 MB: 8 of 9 cold launches failed it** (exit code 1), by 3.4 to 6.1 MB. Speed and growth passed in all of them. The check is unchanged.
- **What the extra is, as far as measured.** One snapshot each of the process's modules: 62.2 MB resident cold, 44.0 warm, 56.1 in a new folder. Of about 67 MB extra, about 11 is the demo's own file being paged in (any first launch of a file has it, which explains the 11 to 12 MB of the folder copies), about 6 is more of the driver's DLLs, and about 48 is private or mapped memory outside any module. It appears when drawing starts, and most of it stays to the end.
- **Inference:** those 48 MB are the driver's shader compiler and its results. They come only with a cold cache and together with the new files; which allocation belongs to what was not traced. The same programs on an NVIDIA T1000 under Linux support it: about 50 MB, nearly all of it taken when the first program is compiled ([FIRST-LAUNCH-MEMORY.md](FIRST-LAUNCH-MEMORY.md), with candidates to lower it), and so does a probe on this PC ([below](#first-launch-options-compared)).

M11 shell on the GPU (CI build of `99b97b1`), in ms; budget 500 for the cold create. Shell reports do not judge the process peak; it is given in MiB from Windows.

| Launch | Cold create | GL display and hidden window | Drawing area | Show window | First paint | First present | Rest | Process peak |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Cold 1 | 429.7 | 156.0 | 37.0 | 35.1 | 6.1 | 172.1 | 23.4 | 210.6 |
| Cold 2 | 388.6 | 138.5 | 28.1 | 93.2 | 5.3 | 109.2 | 14.3 | 212.1 |
| Cold 3 | 276.7 | 134.3 | 27.2 | 14.5 | 3.9 | 82.9 | 13.9 | 211.9 |
| Cold 4 | 409.5 | 214.4 | 33.3 | 23.1 | 6.2 | 114.4 | 18.2 | 212.4 |
| Cold 5 | 302.1 | 141.3 | 26.6 | 23.1 | 5.2 | 91.7 | 14.3 | 211.2 |
| Warm 1 | 203.7 | 125.5 | 25.8 | 20.9 | 4.6 | 13.7 | 13.2 | 165.8 |
| Warm 2 | 412.1 | 234.0 | 57.6 | 42.7 | 9.4 | 39.6 | 28.8 | 164.4 |
| Warm 3 | 280.8 | 176.5 | 35.3 | 27.4 | 5.9 | 17.0 | 18.7 | 164.2 |
| Warm 4 | 237.7 | 145.8 | 27.4 | 29.0 | 4.5 | 15.4 | 15.6 | 164.9 |
| Warm 5 | 207.2 | 120.9 | 26.1 | 23.9 | 5.1 | 15.6 | 15.7 | 165.2 |
| New folder 1 | 422.4 | 244.0 | 49.1 | 42.2 | 14.4 | 39.9 | 32.8 | 175.1 |
| New folder 2 | 293.0 | 206.6 | 28.3 | 17.5 | 6.1 | 17.0 | 17.5 | 173.8 |
| New folder 3 | **560.3 FAIL** | 331.0 | 60.0 | 76.9 | 13.0 | 41.2 | 38.2 | 174.4 |

- **A cold shader cache slows the first present:** 82.9 to 172.1 ms against 13.7 to 41.2 with a warm one. The median cold create was 388.6 ms cold and 237.7 warm. All five cold launches still pass 500 ms.
- **A new miss: 560.3 ms (FAIL)** in the third folder copy, at 18:35:16 with 17 % other CPU load. Its shader cache was warm: no new `GLCache` file, and a first present of 41.2 ms. Every step was slower than in the usual run, most of all the GL display and hidden window (331.0 ms). Shader compiling did not cause this miss. Paging in a new file, the antivirus scan or load are guesses.
- **The two older misses:** 751.60 was the first launch of a new build, so its shader cache was probably cold and may have added to it (inference). 573.21 was the third launch of the same build, so a cold shader cache does not explain it. Neither report has step times.

##### First launch: options compared

Can drawing early (`early`) or replacing the GL context (`renew`) lower the peak of a cold launch? **No: neither median cold peak is more than 3 MB below that of `stock`** (early +0.62, renew -0.36 MB), so by the rule fixed beforehand there was no deciding stage. What it means, and the medians: [FIRST-LAUNCH-MEMORY.md](FIRST-LAUNCH-MEMORY.md#results-on-the-rtx-a2000-2026-12-27).

Release build of `8f8c244`, 2026-12-27, times in UTC. Judged peak is the suite's own figure (budget 192, `peak_rss`); whole launch is the highest reading at any present or step, which the demo does not take; Windows is the peak working set the system counted. Added is the time before the first frame. CPU is the whole PC's during the launch. MB is MiB. Round 1 stands here as repeated, which is why it is later than the others.

| Round | Start | Option | Cache | Judged peak | Whole launch | Windows | p95 ms | Added ms | CPU % | New files | Result |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 13:05:37 | `demo` | cold | 195.01 | - | 201.03 | 9.26 | - | 41 | 2 | **FAIL** `peak_rss` |
| 1 | 13:05:46 | `demo` | warm | 130.46 | - | 136.99 | 7.71 | - | 33 | 0 | pass |
| 1 | 13:05:52 | `stock` | cold | 189.50 | 192.51 | 195.52 | 5.77 | 0 | 16 | 2 | pass |
| 1 | 13:05:57 | `stock` | warm | 128.88 | 131.89 | 188.90 | 7.43 | 0 | 20 | 0 | pass |
| 1 | 13:06:03 | `default` | cold | 190.43 | 193.45 | 196.45 | 5.67 | 0 | 10 | 2 | pass |
| 1 | 13:06:08 | `default` | warm | 129.36 | 132.36 | 188.56 | 5.51 | 0 | 8 | 0 | pass |
| 1 | 13:06:13 | `early` | cold | 190.48 | 193.04 | 196.50 | 5.59 | 274 | 10 | 2 | pass |
| 1 | 13:06:18 | `early` | warm | 130.81 | 133.81 | 188.56 | 5.49 | 153 | 8 | 0 | pass |
| 1 | 13:06:22 | `renew` | cold | 190.92 | 193.93 | 196.94 | 5.63 | 311 | 11 | 2 | pass |
| 1 | 13:06:27 | `renew` | warm | 130.15 | 133.15 | 188.49 | 5.56 | 221 | 11 | 0 | pass |
| 1 | 13:06:32 | `probe` | cold | 137.73 (highest reading) | - | 138.30 | - | - | 5 | 2 | not judged |
| 2 | 13:02:55 | `stock` | cold | 189.94 | 192.95 | 195.95 | 5.61 | 0 | 13 | 2 | pass |
| 2 | 13:03:00 | `stock` | warm | 128.80 | 131.80 | 188.60 | 5.67 | 0 | 12 | 0 | pass |
| 2 | 13:03:05 | `demo` | cold | 196.71 | - | 202.73 | 5.70 | - | 11 | 2 | **FAIL** `peak_rss` |
| 2 | 13:03:10 | `demo` | warm | 129.42 | - | 135.67 | 5.43 | - | 9 | 0 | pass |
| 2 | 13:03:14 | `renew` | cold | 189.50 | 192.52 | 195.52 | 5.65 | 338 | 12 | 2 | pass |
| 2 | 13:03:19 | `renew` | warm | 129.82 | 132.82 | 136.41 | 5.63 | 215 | 14 | 0 | pass |
| 2 | 13:03:24 | `early` | cold | 190.43 | 193.44 | 196.44 | 5.31 | 318 | 9 | 2 | pass |
| 2 | 13:03:29 | `early` | warm | 130.90 | 133.90 | 136.93 | 5.67 | 168 | 11 | 0 | pass |
| 2 | 13:03:33 | `default` | cold | 188.69 | 191.70 | 194.71 | 5.45 | 0 | 9 | 2 | pass |
| 2 | 13:03:38 | `default` | warm | 128.96 | 131.96 | 134.99 | 5.47 | 0 | 7 | 0 | pass |
| 2 | 13:03:42 | `probe` | cold | 137.58 (highest reading) | - | 138.19 | - | - | 7 | 2 | not judged |
| 3 | 13:03:52 | `default` | cold | 188.89 | 191.90 | 194.91 | 5.57 | 0 | 12 | 2 | pass |
| 3 | 13:03:57 | `default` | warm | 129.58 | 132.59 | 135.84 | 5.44 | 0 | 9 | 0 | pass |
| 3 | 13:04:02 | `early` | cold | 191.04 | 194.05 | 197.05 | 5.62 | 304 | 11 | 2 | pass |
| 3 | 13:04:07 | `early` | warm | 130.97 | 133.98 | 137.62 | 5.55 | 172 | 11 | 0 | pass |
| 3 | 13:04:11 | `renew` | cold | 189.15 | 192.16 | 195.17 | 5.47 | 324 | 7 | 2 | pass |
| 3 | 13:04:16 | `renew` | warm | 130.43 | 133.43 | 136.71 | 5.31 | 209 | 9 | 0 | pass |
| 3 | 13:04:21 | `demo` | cold | 196.07 | - | 202.09 | 5.49 | - | 10 | 2 | **FAIL** `peak_rss` |
| 3 | 13:04:26 | `demo` | warm | 130.29 | - | 136.62 | 5.37 | - | 12 | 0 | pass |
| 3 | 13:04:30 | `stock` | cold | 189.86 | 192.87 | 195.88 | 5.51 | 0 | 8 | 2 | pass |
| 3 | 13:04:35 | `stock` | warm | 129.09 | 132.09 | 135.50 | 5.46 | 0 | 10 | 0 | pass |

**Left out, and repeated once as round 1 above.** The first two started before 13:01:30, while another project's test suite ran. The other nine belong to the same interleaved round and were repeated with them, so that every option keeps the same number of launches. The choice follows the start times; the figures were already visible when it was made.

| Round | Start | Option | Cache | Judged peak | Whole launch | Windows | p95 ms | Added ms | CPU % | New files | Result |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 13:00:53 | `demo` | cold | 195.29 | - | 201.31 | 24.70 | - | 63 | 2 | **FAIL** `frame_p99`, `peak_rss` |
| 1 | 13:01:23 | `demo` | warm | 129.92 | - | 135.96 | 31.73 | - | 54 | 0 | **FAIL** `frame_p99` |
| 1 | 13:01:49 | `stock` | cold | 189.48 | 191.86 | 194.86 | 12.70 | 0 | 28 | 2 | pass |
| 1 | 13:01:59 | `stock` | warm | 129.04 | 132.04 | 188.97 | 7.70 | 0 | 19 | 0 | pass |
| 1 | 13:02:06 | `default` | cold | 188.44 | 191.45 | 194.46 | 6.93 | 0 | 14 | 2 | pass |
| 1 | 13:02:12 | `default` | warm | 128.96 | 131.96 | 188.45 | 6.96 | 0 | 15 | 0 | pass |
| 1 | 13:02:18 | `early` | cold | 191.10 | 193.66 | 197.11 | 9.12 | 372 | 18 | 2 | pass |
| 1 | 13:02:25 | `early` | warm | 131.11 | 134.11 | 188.12 | 10.11 | 241 | 20 | 0 | pass |
| 1 | 13:02:33 | `renew` | cold | 189.13 | 192.15 | 195.15 | 6.18 | 816 | 17 | 2 | pass |
| 1 | 13:02:39 | `renew` | warm | 130.03 | 133.04 | 188.66 | 6.11 | 434 | 16 | 0 | pass |
| 1 | 13:02:45 | `probe` | cold | 137.70 (highest reading) | - | 138.29 | - | - | 7 | 2 | not judged |

- **The two sets agree on memory** (within 2 MB, the same verdict). The disturbed one is slower: a p95 up to 31.73 ms, and up to 816 ms added.
- **In the repeated round** a Python process of unknown origin used about 11 cores at its start, which shows in the first pair's CPU and p95. Frame times play no part in the screening rule.
- **Trial launches, not counted either.** At 12:42 other projects' jobs ran: `demo` 129.51 MB (p95 35.98 ms) and `stock` 128.73 (21.50) passed; `default`, `renew` and `probe` hung and were ended at 45 s. At 12:47, inside the time that was ruled out afterwards: `demo` 129.95 (5.44) and `stock` 129.21 (5.41) passed; `default` hung and was ended at 70 s. Before those, `default` and `renew` hung for 90 s, `demo` took 17.6 s and peaked at 141.64 MB, and `stock` was ended after about 27 s. The hang was a fault of the example, mended before the screening; afterwards `default`, `early`, `renew` and `probe` each finished a trial.
- **A quiet period at 12:57** measured nothing, because another project's program was still running.

##### First launch: a smaller demo

Does the demo peak lower without a copy of the bundled fonts (`fonts`), with each large asset in the program once (`exe`), or with both? **Yes, both changes help and are kept. The aim of 189 MB for the whole launch is missed:** a cold launch of `both` peaks at up to 193.05 MB as Windows counts it. The suite judges the same launches at up to 187.04, so they pass its 192. What it means: [FIRST-LAUNCH-MEMORY.md](FIRST-LAUNCH-MEMORY.md#results-of-the-first-comparison-2026-12-27).

Release builds, one quiet period on 2026-12-27, times in UTC. `base` is `fa5aecb`; `both` has the library and chart code of `4563e61`; `lto` and `small` are `both` with other build settings and count for the record only. Windows is the peak working set the system counted, on which the rule decides; judged peak is the suite's own figure (budget 192, `peak_rss`). CPU is the whole PC's during the launch. MB is MiB.

Nine launches each cold and warm, three for `lto` and `small`; lowest / **median** / highest:

| Build | File, bytes | Windows, cold | Judged, cold | Fails 192, cold | Windows, warm | Judged, warm |
| --- | --- | --- | --- | --- | --- | --- |
| `base` | 43,261,440 | 201.98 / **203.54** / 203.82 | 195.96 / **197.51** / 197.80 | 9 of 9 | 135.70 / **136.29** / 137.08 | 129.21 / **130.05** / 130.76 |
| `fonts` | 43,266,560 | 193.60 / **194.41** / 195.22 | 187.58 / **188.39** / 189.20 | 0 of 9 | 127.87 / **128.18** / 129.10 | 121.86 / **121.99** / 122.65 |
| `exe` | 26,697,216 | 196.86 / **197.75** / 199.65 | 190.84 / **191.73** / 193.64 | 3 of 9 | 133.54 / **134.11** / 134.96 | 127.14 / **127.93** / 128.45 |
| `both` | 26,702,336 | 190.89 / **192.54** / 193.05 | 184.88 / **186.52** / 187.04 | 0 of 9 | 125.88 / **126.05** / 126.37 | 119.52 / **119.90** / 120.29 |
| `lto` | 26,081,792 | 180.17 / **181.19** / 181.66 | 174.10 / **175.13** / 175.59 | 0 of 3 | 124.70 / **125.06** / 125.55 | 118.61 / **118.82** / 119.36 |
| `small` | 25,649,152 | 181.05 / **182.12** / 182.75 | 174.99 / **176.06** / 176.68 | 0 of 3 | 125.46 / **125.54** / 125.67 | 119.27 / **119.34** / 119.39 |

- **192 MB on the figure Windows counts** (not judged, listed for comparison): cold, `base`, `fonts` and `exe` stay under it in 0 of 9 launches each, `both` in 3 of 9, `lto` and `small` in 3 of 3 each. Warm, every build does in every launch.
- **Frame times** do not differ: the medians of p95 lie between 5.34 and 5.53 ms.
- **Pixels:** nine frames per build; none of 28,311,552 colour values differs from `base` in `fonts`, `exe` or `both`.
- **Nothing was left out.** No Godot, dotnet or cargo process ran during the period; no other program used more than about 0.2 of a core. Every cold launch added two cache files, no warm one added any.
- **84 launches, not 72:** the 72 decide, the other 12 are `lto` and `small`, planned beforehand for the record. They ran after the others, not among them.

Every launch:

| Round | Start | Build | Cache | Windows | Judged peak | p95 ms | CPU % | New files | Result |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 14:40:17 | `base` | cold | 203.82 | 197.80 | 5.42 | 9 | 2 | **FAIL** `peak_rss` |
| 1 | 14:40:22 | `base` | warm | 136.36 | 130.04 | 5.33 | 7 | 0 | pass |
| 1 | 14:40:27 | `fonts` | cold | 194.62 | 188.60 | 5.56 | 9 | 2 | pass |
| 1 | 14:40:32 | `fonts` | warm | 128.45 | 121.92 | 5.35 | 11 | 0 | pass |
| 1 | 14:40:36 | `exe` | cold | 197.75 | 191.73 | 5.40 | 7 | 2 | pass |
| 1 | 14:40:41 | `exe` | warm | 134.96 | 128.32 | 5.38 | 8 | 0 | pass |
| 1 | 14:40:45 | `both` | cold | 191.29 | 185.27 | 5.38 | 9 | 2 | pass |
| 1 | 14:40:50 | `both` | warm | 126.02 | 119.96 | 5.34 | 9 | 0 | pass |
| 2 | 14:40:54 | `fonts` | cold | 194.07 | 188.05 | 5.33 | 9 | 2 | pass |
| 2 | 14:40:59 | `fonts` | warm | 128.18 | 122.17 | 5.47 | 11 | 0 | pass |
| 2 | 14:41:04 | `base` | cold | 203.15 | 197.13 | 5.45 | 8 | 2 | **FAIL** `peak_rss` |
| 2 | 14:41:09 | `base` | warm | 136.05 | 130.05 | 5.34 | 10 | 0 | pass |
| 2 | 14:41:13 | `both` | cold | 193.05 | 187.04 | 5.45 | 9 | 2 | pass |
| 2 | 14:41:18 | `both` | warm | 126.04 | 119.90 | 5.39 | 7 | 0 | pass |
| 2 | 14:41:22 | `exe` | cold | 196.92 | 190.91 | 5.49 | 8 | 2 | pass |
| 2 | 14:41:27 | `exe` | warm | 133.54 | 127.30 | 5.34 | 9 | 0 | pass |
| 3 | 14:41:31 | `exe` | cold | 197.27 | 191.25 | 5.43 | 8 | 2 | pass |
| 3 | 14:41:36 | `exe` | warm | 133.82 | 127.57 | 5.45 | 7 | 0 | pass |
| 3 | 14:41:40 | `both` | cold | 191.21 | 185.19 | 5.52 | 11 | 2 | pass |
| 3 | 14:41:45 | `both` | warm | 126.13 | 120.13 | 5.62 | 8 | 0 | pass |
| 3 | 14:41:50 | `base` | cold | 203.60 | 197.57 | 5.47 | 7 | 2 | **FAIL** `peak_rss` |
| 3 | 14:41:55 | `base` | warm | 136.29 | 130.29 | 5.24 | 7 | 0 | pass |
| 3 | 14:41:59 | `fonts` | cold | 193.60 | 187.58 | 5.41 | 7 | 2 | pass |
| 3 | 14:42:04 | `fonts` | warm | 128.18 | 121.97 | 5.34 | 7 | 0 | pass |
| 4 | 14:42:08 | `both` | cold | 192.65 | 186.63 | 5.40 | 8 | 2 | pass |
| 4 | 14:42:13 | `both` | warm | 126.30 | 120.29 | 5.36 | 12 | 0 | pass |
| 4 | 14:42:17 | `exe` | cold | 197.87 | 191.85 | 5.47 | 8 | 2 | pass |
| 4 | 14:42:22 | `exe` | warm | 133.67 | 127.53 | 5.43 | 8 | 0 | pass |
| 4 | 14:42:26 | `fonts` | cold | 194.17 | 188.15 | 5.50 | 10 | 2 | pass |
| 4 | 14:42:31 | `fonts` | warm | 129.10 | 122.65 | 5.45 | 8 | 0 | pass |
| 4 | 14:42:36 | `base` | cold | 201.98 | 195.96 | 5.54 | 9 | 2 | **FAIL** `peak_rss` |
| 4 | 14:42:41 | `base` | warm | 136.66 | 130.65 | 5.45 | 11 | 0 | pass |
| 5 | 14:42:45 | `base` | cold | 203.54 | 197.51 | 5.50 | 8 | 2 | **FAIL** `peak_rss` |
| 5 | 14:42:50 | `base` | warm | 137.08 | 130.76 | 5.43 | 10 | 0 | pass |
| 5 | 14:42:55 | `fonts` | cold | 194.99 | 188.96 | 5.52 | 9 | 2 | pass |
| 5 | 14:42:59 | `fonts` | warm | 127.87 | 121.86 | 5.40 | 9 | 0 | pass |
| 5 | 14:43:04 | `exe` | cold | 197.58 | 191.57 | 5.51 | 9 | 2 | pass |
| 5 | 14:43:09 | `exe` | warm | 134.31 | 127.93 | 5.40 | 10 | 0 | pass |
| 5 | 14:43:13 | `both` | cold | 193.04 | 187.02 | 5.39 | 10 | 2 | pass |
| 5 | 14:43:18 | `both` | warm | 126.35 | 119.90 | 5.32 | 6 | 0 | pass |
| 6 | 14:43:22 | `fonts` | cold | 194.41 | 188.39 | 5.46 | 9 | 2 | pass |
| 6 | 14:43:27 | `fonts` | warm | 128.00 | 121.99 | 5.37 | 8 | 0 | pass |
| 6 | 14:43:32 | `base` | cold | 203.68 | 197.66 | 5.38 | 8 | 2 | **FAIL** `peak_rss` |
| 6 | 14:43:37 | `base` | warm | 135.86 | 129.86 | 5.41 | 7 | 0 | pass |
| 6 | 14:43:41 | `both` | cold | 192.89 | 186.88 | 5.43 | 9 | 2 | pass |
| 6 | 14:43:46 | `both` | warm | 126.37 | 120.08 | 5.41 | 9 | 0 | pass |
| 6 | 14:43:50 | `exe` | cold | 199.15 | 193.13 | 5.54 | 9 | 2 | **FAIL** `peak_rss` |
| 6 | 14:43:55 | `exe` | warm | 133.57 | 127.14 | 5.40 | 7 | 0 | pass |
| 7 | 14:43:59 | `exe` | cold | 198.70 | 192.68 | 5.56 | 9 | 2 | **FAIL** `peak_rss` |
| 7 | 14:44:04 | `exe` | warm | 134.11 | 128.11 | 5.26 | 8 | 0 | pass |
| 7 | 14:44:09 | `both` | cold | 192.15 | 186.13 | 5.43 | 9 | 2 | pass |
| 7 | 14:44:14 | `both` | warm | 126.05 | 119.52 | 5.47 | 10 | 0 | pass |
| 7 | 14:44:18 | `base` | cold | 203.75 | 197.73 | 5.40 | 6 | 2 | **FAIL** `peak_rss` |
| 7 | 14:44:23 | `base` | warm | 135.70 | 129.21 | 5.44 | 7 | 0 | pass |
| 7 | 14:44:27 | `fonts` | cold | 194.27 | 188.25 | 5.46 | 7 | 2 | pass |
| 7 | 14:44:32 | `fonts` | warm | 128.13 | 121.93 | 5.40 | 7 | 0 | pass |
| 8 | 14:44:37 | `both` | cold | 192.54 | 186.52 | 5.40 | 9 | 2 | pass |
| 8 | 14:44:42 | `both` | warm | 125.97 | 119.61 | 5.41 | 7 | 0 | pass |
| 8 | 14:44:46 | `exe` | cold | 199.65 | 193.64 | 5.45 | 9 | 2 | **FAIL** `peak_rss` |
| 8 | 14:44:51 | `exe` | warm | 134.71 | 128.45 | 5.40 | 7 | 0 | pass |
| 8 | 14:44:55 | `fonts` | cold | 195.22 | 189.20 | 5.55 | 8 | 2 | pass |
| 8 | 14:45:00 | `fonts` | warm | 128.77 | 122.55 | 5.47 | 8 | 0 | pass |
| 8 | 14:45:05 | `base` | cold | 203.36 | 197.34 | 5.42 | 8 | 2 | **FAIL** `peak_rss` |
| 8 | 14:45:09 | `base` | warm | 137.05 | 130.38 | 5.33 | 7 | 0 | pass |
| 9 | 14:45:14 | `base` | cold | 203.04 | 197.02 | 5.43 | 9 | 2 | **FAIL** `peak_rss` |
| 9 | 14:45:19 | `base` | warm | 135.99 | 129.98 | 5.30 | 9 | 0 | pass |
| 9 | 14:45:23 | `fonts` | cold | 195.07 | 189.04 | 5.40 | 7 | 2 | pass |
| 9 | 14:45:28 | `fonts` | warm | 128.72 | 122.64 | 5.46 | 9 | 0 | pass |
| 9 | 14:45:33 | `exe` | cold | 196.86 | 190.84 | 5.45 | 8 | 2 | pass |
| 9 | 14:45:38 | `exe` | warm | 134.38 | 128.08 | 5.32 | 9 | 0 | pass |
| 9 | 14:45:42 | `both` | cold | 190.89 | 184.88 | 5.59 | 6 | 2 | pass |
| 9 | 14:45:47 | `both` | warm | 125.88 | 119.75 | 5.41 | 8 | 0 | pass |

For the record only:

| Round | Start | Build | Cache | Windows | Judged peak | p95 ms | CPU % | New files | Result |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 14:46:11 | `lto` | cold | 181.66 | 175.59 | 5.55 | 9 | 2 | pass |
| 1 | 14:46:16 | `lto` | warm | 124.70 | 118.61 | 5.41 | 8 | 0 | pass |
| 1 | 14:46:21 | `small` | cold | 182.75 | 176.68 | 5.45 | 7 | 2 | pass |
| 1 | 14:46:26 | `small` | warm | 125.46 | 119.27 | 5.49 | 10 | 0 | pass |
| 2 | 14:46:30 | `small` | cold | 181.05 | 174.99 | 5.51 | 8 | 2 | pass |
| 2 | 14:46:35 | `small` | warm | 125.54 | 119.39 | 5.61 | 6 | 0 | pass |
| 2 | 14:46:39 | `lto` | cold | 181.19 | 175.13 | 5.38 | 9 | 2 | pass |
| 2 | 14:46:44 | `lto` | warm | 125.06 | 118.82 | 5.37 | 6 | 0 | pass |
| 3 | 14:46:48 | `lto` | cold | 180.17 | 174.10 | 5.53 | 8 | 2 | pass |
| 3 | 14:46:53 | `lto` | warm | 125.55 | 119.36 | 5.21 | 9 | 0 | pass |
| 3 | 14:46:58 | `small` | cold | 182.12 | 176.06 | 5.47 | 9 | 2 | pass |
| 3 | 14:47:02 | `small` | warm | 125.67 | 119.34 | 5.50 | 7 | 0 | pass |

##### First launch: the demo's build settings

Is a demo built for size (`small`, `opt-level = "s"`) or with fat LTO (`lto`) really lower than `both`, when the three run among each other? **Every launch of both stayed under 189 MB as Windows counts it, but the comparison was disturbed under the letter of its rule, so it does not decide (see below the tables); [the next one](#first-launch-the-build-settings-undisturbed) does, and agrees.** What it means: [FIRST-LAUNCH-MEMORY.md](FIRST-LAUNCH-MEMORY.md#results-of-the-second-comparison-2026-12-27).

One quiet period on 2026-12-27, times in UTC, the program files and columns as above. Lowest / **median** / highest of 9 launches each, 3 for `base`:

| Build | Windows, cold | Judged, cold | Windows, warm | Judged, warm | p95 ms, cold | p95 ms, warm |
| --- | --- | --- | --- | --- | --- | --- |
| `base` | 201.64 / **201.83** / 201.94 | 195.61 / **195.91** / 196.18 | 135.89 / **136.26** / 136.61 | 129.71 / **130.20** / 130.61 | 5.54 | 5.45 |
| `both` | 190.69 / **191.73** / 193.18 | 184.67 / **185.71** / 187.17 | 125.42 / **126.12** / 127.34 | 119.20 / **120.06** / 121.21 | 5.45 | 5.35 |
| `small` | 180.59 / **181.91** / 182.68 | 174.52 / **175.84** / 176.61 | 125.74 / **126.17** / 126.63 | 119.18 / **119.87** / 120.16 | 5.57 | 5.34 |
| `lto` | 179.72 / **180.93** / 182.16 | 173.66 / **174.86** / 176.10 | 124.89 / **126.00** / 126.29 | 118.67 / **119.50** / 120.16 | 5.51 | 5.37 |

- **192 MB on the figure Windows counts** (not judged): `small` and `lto` stay under it in every launch, `base` in no cold one, `both` in 6 of 9 cold ones.
- **Saved against `both` in each round, cold:** `small` 8.84 to 11.32 MB (median 10.10), `lto` 8.53 to 13.46 (11.05). These are the medians of the nine savings; the medians in the table differ by 9.82 and 10.80.
- **Speed on this GPU, a second reading from the same 60 launches** (the rule was about memory; the budgets in CI decide). Medians, and the median difference to `both` within each round, with its range:

  | ms | State | `both` | `small` | `lto` | `small` − `both` | `lto` − `both` |
  | --- | --- | --- | --- | --- | --- | --- |
  | Frame p95 | cold | 5.45 | 5.57 | 5.51 | +0.10 (−0.05 to +0.28) | +0.02 (−0.22 to +0.16) |
  | Frame p95 | warm | 5.35 | 5.34 | 5.37 | 0.00 (−0.20 to +0.15) | −0.03 (−0.50 to +0.10) |
  | Frame median | cold | 0.22 | 0.23 | 0.22 | +0.01 (−0.03 to +0.02) | 0.00 (−0.03 to +0.02) |
  | Opening the document | cold | 29.02 | 32.20 | 28.63 | +2.54 (−1.35 to +9.58) | −0.47 (−2.20 to +5.32) |
  | Opening the document | warm | 14.08 | 15.48 | 14.02 | +1.27 (+0.26 to +2.30) | −0.24 (−0.48 to +3.46) |

  So `small` draws at most about 2 % slower, and only on a cold start. It does open the 100-page document (making it, its first layouts and pages, and showing the first frame of it) about 9 to 11 % slower, once per opening: warm in 9 of 9 rounds, cold in 8 of 9. `lto` shows neither. The time from launch to the first frame was not recorded.
- **Speed on the CPU renderer in CI, `small` against the four runs before it** (`f0a91a4`, `fa5aecb`, `4f1bf82`, `8c3bc69`; `small` is `26eb991` and the two pushes after it, which build the same demo). Every budget passes. **The first run with `small` pointed to slower drawing on the CPU on Windows and macOS. The next two did not repeat it, so CI shows no slowdown and does not rule out a small one:**

  | ms | The four runs before | `small`, three runs | Budget |
  | --- | --- | --- | --- |
  | Windows, frame p95 | 18.11, 14.12, 16.75, 17.95 | 20.82, 14.59, 18.03 | 50 |
  | Windows, frame median | 11.89, 9.29, 10.46, 11.83 | 13.78, 9.78, 11.94 | |
  | Windows, `--device-check` p95 | 17.49, 13.79, 16.30, 17.90 | 20.31, 14.49, 17.78 | 50 |
  | Windows, frame p95 on llvmpipe | 18.87, 15.43, 16.67, 18.99 | 21.51, 15.91, 19.28 | |
  | macOS, frame p95 | 15.23, 16.89, 17.97, 15.34 | 18.32, 12.60, 15.86 | 50 |
  | macOS, frame median | 9.73, 9.85, 9.94, 9.59 | 10.75, 8.57, 9.64 | |
  | macOS, opening the document (once per run) | 32.47, 26.01, 28.93, 31.21 | 73.16, 26.36, 28.31 | |
  | macOS app, frame p95: not built with `small` | 17.20, 20.01, 18.82, 19.03 | 18.94, 13.43, 21.42 | 50 |
  | Linux, frame p95 | 12.38, 10.79, 16.17, 12.62 | 10.04, 10.66, 10.89 | 50 |
  | Windows, cold create | 114, 109, 89, 99 | 94, 74, 97 | 500 |
  | Linux, cold create, CPU | 29.7, 27.1, 24.4, 17.2 | 15.7, 17.4, 16.9 | 500 |
  | Linux, cold create, GPU | 92, 85, 103, 74 | 70, 76, 72 | 500 |

  The runners differ by up to 50 % from run to run. On macOS the app is a control in the same run: in the first run with `small` it stayed level while the demo got slower, in the other two the demo's p95 was 0.94 and 0.74 of the app's, within or below the range before (0.81 to 0.95). Windows has no such control. On Linux the controls of the first run were faster too. So a difference is not resolvable on any of the three. In the first run with `small`, the step that builds and packs the demo took 349 s on Linux, 207 s on Windows and 106 s on macOS, against 322, 233 and 99 s in the run before.
- **Pixels:** nine frames per build, no colour value differs.

Every launch that counts. Rounds count from 0 here and in the comparison after this one, as the script does; the tables of the first comparison count the same rounds from 1. Round 0 is the repeated one:

| Round | Start | Build | Cache | Windows | Judged peak | p95 ms | CPU % | New files | Result |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 16:03:13 | `small` | cold | 181.59 | 175.52 | 5.75 | 10 | 2 | pass |
| 1 | 16:03:18 | `small` | warm | 126.57 | 119.92 | 5.72 | 15 | 0 | pass |
| 1 | 16:03:22 | `both` | cold | 192.82 | 186.80 | 5.65 | 8 | 2 | pass |
| 1 | 16:03:27 | `both` | warm | 126.67 | 120.29 | 5.92 | 17 | 0 | pass |
| 1 | 16:03:32 | `lto` | cold | 181.44 | 175.37 | 5.59 | 11 | 2 | pass |
| 1 | 16:03:37 | `lto` | warm | 124.89 | 118.67 | 5.42 | 11 | 0 | pass |
| 2 | 16:03:41 | `lto` | cold | 180.67 | 174.60 | 5.54 | 9 | 2 | pass |
| 2 | 16:03:46 | `lto` | warm | 125.77 | 119.50 | 5.25 | 9 | 0 | pass |
| 2 | 16:03:51 | `both` | cold | 191.25 | 185.24 | 5.45 | 7 | 2 | pass |
| 2 | 16:03:56 | `both` | warm | 126.59 | 120.29 | 5.33 | 11 | 0 | pass |
| 2 | 16:04:00 | `small` | cold | 182.29 | 176.22 | 5.57 | 9 | 2 | pass |
| 2 | 16:04:05 | `small` | warm | 125.88 | 119.70 | 5.33 | 9 | 0 | pass |
| 3 | 16:04:09 | `both` | cold | 191.70 | 185.68 | 5.38 | 9 | 2 | pass |
| 3 | 16:04:14 | `both` | warm | 126.00 | 119.72 | 5.40 | 11 | 0 | pass |
| 3 | 16:04:19 | `lto` | cold | 179.83 | 173.76 | 5.40 | 10 | 2 | pass |
| 3 | 16:04:24 | `lto` | warm | 126.29 | 119.89 | 5.49 | 13 | 0 | pass |
| 3 | 16:04:28 | `small` | cold | 181.23 | 175.16 | 5.58 | 8 | 2 | pass |
| 3 | 16:04:33 | `small` | warm | 126.17 | 120.16 | 5.55 | 14 | 0 | pass |
| 4 | 16:04:38 | `small` | cold | 182.68 | 176.61 | 5.48 | 11 | 2 | pass |
| 4 | 16:04:42 | `small` | warm | 126.63 | 120.08 | 5.47 | 10 | 0 | pass |
| 4 | 16:04:47 | `base` | cold | 201.94 | 195.91 | 5.60 | 11 | 2 | **FAIL** `peak_rss` |
| 4 | 16:04:52 | `base` | warm | 136.26 | 130.20 | 5.45 | 10 | 0 | pass |
| 4 | 16:04:56 | `lto` | cold | 181.62 | 175.55 | 5.51 | 11 | 2 | pass |
| 4 | 16:05:01 | `lto` | warm | 126.03 | 120.02 | 5.42 | 9 | 0 | pass |
| 0 | 16:05:06 | `base` | cold | 201.83 | 196.18 | 5.48 | 9 | 2 | **FAIL** `peak_rss` |
| 0 | 16:05:11 | `base` | warm | 136.61 | 130.61 | 5.43 | 11 | 0 | pass |
| 0 | 16:05:15 | `both` | cold | 190.69 | 184.67 | 5.53 | 10 | 2 | pass |
| 0 | 16:05:20 | `both` | warm | 126.58 | 120.48 | 5.28 | 8 | 0 | pass |
| 0 | 16:05:24 | `small` | cold | 180.59 | 174.52 | 5.48 | 8 | 2 | pass |
| 0 | 16:05:29 | `small` | warm | 125.83 | 119.82 | 5.29 | 11 | 0 | pass |
| 0 | 16:05:34 | `lto` | cold | 182.16 | 176.10 | 5.35 | 8 | 2 | pass |
| 0 | 16:05:38 | `lto` | warm | 125.41 | 119.41 | 5.35 | 9 | 0 | pass |
| 4 | 16:05:43 | `both` | cold | 191.73 | 185.71 | 5.45 | 10 | 2 | pass |
| 4 | 16:05:48 | `both` | warm | 125.42 | 119.20 | 5.32 | 13 | 0 | pass |
| 5 | 16:05:52 | `lto` | cold | 181.27 | 175.21 | 5.26 | 12 | 2 | pass |
| 5 | 16:05:57 | `lto` | warm | 126.17 | 120.16 | 5.40 | 8 | 0 | pass |
| 5 | 16:06:01 | `small` | cold | 181.91 | 175.84 | 5.59 | 11 | 2 | pass |
| 5 | 16:06:06 | `small` | warm | 125.74 | 119.73 | 5.36 | 10 | 0 | pass |
| 5 | 16:06:11 | `both` | cold | 193.03 | 187.02 | 5.48 | 10 | 2 | pass |
| 5 | 16:06:16 | `both` | warm | 126.00 | 119.37 | 5.44 | 10 | 0 | pass |
| 6 | 16:06:20 | `both` | cold | 191.08 | 185.06 | 5.36 | 9 | 2 | pass |
| 6 | 16:06:25 | `both` | warm | 127.34 | 121.21 | 5.33 | 8 | 0 | pass |
| 6 | 16:06:30 | `small` | cold | 182.24 | 176.17 | 5.46 | 10 | 2 | pass |
| 6 | 16:06:35 | `small` | warm | 126.27 | 120.13 | 5.33 | 9 | 0 | pass |
| 6 | 16:06:39 | `lto` | cold | 180.70 | 174.64 | 5.52 | 8 | 2 | pass |
| 6 | 16:06:44 | `lto` | warm | 126.00 | 119.67 | 5.37 | 10 | 0 | pass |
| 7 | 16:06:48 | `small` | cold | 182.55 | 176.49 | 5.64 | 10 | 2 | pass |
| 7 | 16:06:53 | `small` | warm | 126.42 | 119.87 | 5.34 | 9 | 0 | pass |
| 7 | 16:06:58 | `both` | cold | 191.98 | 185.96 | 5.36 | 12 | 2 | pass |
| 7 | 16:07:03 | `both` | warm | 125.80 | 119.61 | 5.44 | 14 | 0 | pass |
| 7 | 16:07:07 | `lto` | cold | 180.93 | 174.86 | 5.52 | 13 | 2 | pass |
| 7 | 16:07:12 | `lto` | warm | 125.86 | 119.43 | 5.31 | 8 | 0 | pass |
| 8 | 16:07:17 | `lto` | cold | 179.72 | 173.66 | 5.39 | 11 | 2 | pass |
| 8 | 16:07:21 | `lto` | warm | 126.20 | 119.23 | 5.32 | 10 | 0 | pass |
| 8 | 16:07:26 | `both` | cold | 193.18 | 187.17 | 5.44 | 9 | 2 | pass |
| 8 | 16:07:31 | `both` | warm | 126.12 | 120.06 | 5.35 | 9 | 0 | pass |
| 8 | 16:07:35 | `small` | cold | 181.86 | 175.79 | 5.44 | 9 | 2 | pass |
| 8 | 16:07:40 | `small` | warm | 125.77 | 119.18 | 5.33 | 13 | 0 | pass |
| 8 | 16:07:44 | `base` | cold | 201.64 | 195.61 | 5.54 | 9 | 2 | **FAIL** `peak_rss` |
| 8 | 16:07:49 | `base` | warm | 135.89 | 129.71 | 5.53 | 12 | 0 | pass |

**Left out, and repeated as a whole:** the first round 0. A Python process that was not ours used about 0.95 of a core until about 16:03:00, and the rule leaves out a round during which another project's work ran. The choice follows start times and the process log; the figures were already visible when it was made. They would have changed nothing.

| Round | Start | Build | Cache | Windows | Judged peak | p95 ms | CPU % | New files | Result |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 16:02:35 | `base` | cold | 203.03 | 197.00 | 5.35 | 10 | 2 | **FAIL** `peak_rss` |
| 0 | 16:02:40 | `base` | warm | 135.87 | 129.86 | 5.42 | 19 | 0 | pass |
| 0 | 16:02:44 | `both` | cold | 192.55 | 186.54 | 5.30 | 12 | 2 | pass |
| 0 | 16:02:49 | `both` | warm | 127.33 | 120.50 | 5.39 | 12 | 0 | pass |
| 0 | 16:02:54 | `small` | cold | 183.22 | 177.16 | 5.56 | 12 | 2 | pass |
| 0 | 16:02:59 | `small` | warm | 125.60 | 119.24 | 5.62 | 15 | 0 | pass |
| 0 | 16:03:03 | `lto` | cold | 180.27 | 174.20 | 5.38 | 8 | 2 | pass |
| 0 | 16:03:08 | `lto` | warm | 125.16 | 119.09 | 5.38 | 11 | 0 | pass |

- **Short steps of others in rounds that count.** The other project later gave exact times for what its people did meanwhile: searches, file reads, two small scripted edits and looks at the state of the lock, seconds each, on one core, without the GPU. The log is taken every 5 s from 0.1 of a core and cannot show such steps for certain. By their times they overlap these launches that count: round 1 `both` warm (an edit); round 5 `small` cold and warm (searches); round 8 `lto` warm and `both` cold and warm (searches); and, looks at the lock only, `lto` cold in round 1, `small` warm in 3, `lto` cold and warm in 7 and `lto` cold in 8. Besides these, one look at the lock about every 15 s, two idle scripts and now and then a file read ran through nearly the whole period, so through every round. Some small commands of our own read the results too.
- **So the comparison is disturbed under the letter of its rule** and decides nothing. The rule leaves out a round if another team's work ran, "by its start times and the process log", and names no smallest size: rounds 1, 3, 5, 7 and 8 fall out, and with the regular looks at the lock all of them. We had counted the rounds in which the process log shows no work of the other project, a reading not written down beforehand. [A third comparison](FIRST-LAUNCH-MEMORY.md#the-build-settings-once-more-undisturbed) decides.
- **No page snapshots:** they were planned for the time left and failed to start, so the cause of the lower peak stays unknown.

##### First launch: the build settings, undisturbed

The deciding comparison, by the rule in [FIRST-LAUNCH-MEMORY.md](FIRST-LAUNCH-MEMORY.md#the-build-settings-once-more-undisturbed), committed and pushed before it ([the commits were recreated later](FIRST-LAUNCH-MEMORY.md#results-of-the-third-comparison-2026-12-27), the rule unchanged). **`small` passes on memory and on speed and stays.** `lto` passes too.

One quiet period on 2026-12-27, 23:25 to 23:31 UTC, with the program files of the comparison before. 60 launches and 3 timing rounds; **none was left out, cut off or repeated.** MB, lowest / **median** / highest of 9 launches each, 3 for `base`; p95 in ms on the graphics card; the last two columns count the launches at 192 MB or less on the figure Windows counts, which is not judged:

| Build | Windows, cold | Judged, cold | Windows, warm | Judged, warm | p95, cold | p95, warm | 192 on Windows' figure, cold | Warm |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `base` | 201.23 / **202.96** / 203.58 | 195.20 / **196.94** / 197.55 | 136.32 / **136.33** / 136.75 | 129.93 / **130.01** / 130.57 | 5.38 | 5.30 | 0 of 3 | 3 of 3 |
| `both` | 191.19 / **191.96** / 193.40 | 185.18 / **185.95** / 187.39 | 125.52 / **126.04** / 126.88 | 119.24 / **119.65** / 120.52 | 5.38 | 5.36 | 5 of 9 | 9 of 9 |
| `small` | 180.22 / **181.61** / 182.84 | 174.15 / **175.54** / 176.77 | 125.21 / **126.04** / 127.16 | 119.08 / **119.58** / 121.10 | 5.48 | 5.39 | 9 of 9 | 9 of 9 |
| `lto` | 179.42 / **180.82** / 182.27 | 173.35 / **174.76** / 176.20 | 125.25 / **125.62** / 126.48 | 119.07 / **119.19** / 119.89 | 5.42 | 5.35 | 9 of 9 | 9 of 9 |

- **Saved against `both` in each round, cold, on Windows' figure:** `small` 8.98 to 13.05 MB (median 10.88), `lto` 9.69 to 13.62 (11.43). These are the medians of the nine savings; the medians in the table differ by 10.35 and 11.14.
- **Other programs** used 0.23 to 1.32 cores together during a launch or timing round (limit 2), and no single one more than 0.22 (limit 0.5). At least 44 GB of memory were free. The GPU was at 7 % before and 1 % after.
- **From start to visible window** (seen from outside, not the first frame), median ms, cold / warm: `base` 488 / 35, `both` 446 / 30, `small` 427 / 33, `lto` 420 / 35. No setting makes the window appear clearly later.
  **These figures and that conclusion are unreliable** (found on 2026-12-28): the runner timed the first window with Windows' "visible" style, and winit makes one of 0 x 0 when its event loop starts, long before the demo's window is shown. So they are probably the time until the event loop, for all four builds. They were not measured again. Nothing else in this section uses them: memory, frame times, the load of other programs and the verdicts are read separately.
- **Opening the 100-page document**, median ms, cold / warm: `both` 28.79 / 14.32, `small` 29.69 / 15.74, `lto` 28.59 / 14.81.

**Frame p95 on the CPU renderer**, the three builds side by side, in ms, with the pair of cores in brackets. These only compare the builds with each other:

| Round | Start | `both` | `small` | `lto` | Cores used by others |
| --- | --- | --- | --- | --- | --- |
| 0 | 23:29:53 | 11.06 (1) | 10.93 (2) | 10.84 (3) | 0.56 |
| 1 | 23:30:13 | 11.12 (2) | 11.16 (3) | 11.43 (1) | 0.80 |
| 2 | 23:30:34 | 11.11 (3) | 11.41 (1) | 11.14 (2) | 0.77 |
| **Median** | | **11.11** | **11.16** (+0.5 %) | **11.14** (+0.3 %) | |

Every launch, in the order they ran:

| Round | Start | Build | Cache | Windows | Judged peak | p95 ms | Cores used by others | New files | Result |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 23:25:16 | `base` | cold | 203.58 | 197.55 | 5.38 | 0.58 | 2 | **FAIL** `peak_rss` |
| 0 | 23:25:22 | `base` | warm | 136.32 | 130.01 | 5.30 | 0.25 | 0 | pass |
| 0 | 23:25:26 | `both` | cold | 193.04 | 187.02 | 5.36 | 0.43 | 2 | pass |
| 0 | 23:25:31 | `both` | warm | 126.88 | 120.52 | 5.41 | 1.32 | 0 | pass |
| 0 | 23:25:35 | `small` | cold | 182.29 | 176.22 | 5.44 | 0.32 | 2 | pass |
| 0 | 23:25:40 | `small` | warm | 126.71 | 120.30 | 5.28 | 0.40 | 0 | pass |
| 0 | 23:25:44 | `lto` | cold | 179.42 | 173.35 | 5.42 | 0.94 | 2 | pass |
| 0 | 23:25:49 | `lto` | warm | 125.41 | 119.09 | 5.25 | 0.27 | 0 | pass |
| 1 | 23:25:53 | `small` | cold | 180.35 | 174.29 | 5.42 | 0.35 | 2 | pass |
| 1 | 23:25:58 | `small` | warm | 126.02 | 119.80 | 5.42 | 0.52 | 0 | pass |
| 1 | 23:26:02 | `both` | cold | 193.40 | 187.39 | 5.38 | 0.47 | 2 | pass |
| 1 | 23:26:07 | `both` | warm | 125.61 | 119.36 | 5.29 | 1.02 | 0 | pass |
| 1 | 23:26:11 | `lto` | cold | 180.82 | 174.76 | 5.36 | 0.67 | 2 | pass |
| 1 | 23:26:16 | `lto` | warm | 125.25 | 119.07 | 5.35 | 0.50 | 0 | pass |
| 2 | 23:26:20 | `lto` | cold | 181.48 | 175.41 | 5.51 | 0.60 | 2 | pass |
| 2 | 23:26:25 | `lto` | warm | 125.84 | 119.83 | 5.38 | 0.45 | 0 | pass |
| 2 | 23:26:29 | `both` | cold | 191.19 | 185.18 | 5.38 | 0.52 | 2 | pass |
| 2 | 23:26:34 | `both` | warm | 126.04 | 120.01 | 5.45 | 0.58 | 0 | pass |
| 2 | 23:26:39 | `small` | cold | 180.31 | 174.24 | 5.48 | 0.50 | 2 | pass |
| 2 | 23:26:43 | `small` | warm | 125.56 | 119.47 | 5.46 | 0.41 | 0 | pass |
| 3 | 23:26:48 | `both` | cold | 191.30 | 185.28 | 5.42 | 0.47 | 2 | pass |
| 3 | 23:26:53 | `both` | warm | 126.11 | 119.46 | 5.42 | 0.30 | 0 | pass |
| 3 | 23:26:57 | `lto` | cold | 180.87 | 174.80 | 5.46 | 0.52 | 2 | pass |
| 3 | 23:27:02 | `lto` | warm | 125.64 | 119.58 | 5.31 | 0.49 | 0 | pass |
| 3 | 23:27:06 | `small` | cold | 181.99 | 175.93 | 5.49 | 0.30 | 2 | pass |
| 3 | 23:27:11 | `small` | warm | 127.16 | 121.10 | 5.36 | 1.08 | 0 | pass |
| 4 | 23:27:15 | `small` | cold | 182.52 | 176.45 | 5.48 | 0.45 | 2 | pass |
| 4 | 23:27:20 | `small` | warm | 126.12 | 119.58 | 5.47 | 0.72 | 0 | pass |
| 4 | 23:27:24 | `base` | cold | 201.23 | 195.20 | 5.36 | 0.45 | 2 | **FAIL** `peak_rss` |
| 4 | 23:27:29 | `base` | warm | 136.33 | 129.93 | 5.46 | 0.61 | 0 | pass |
| 4 | 23:27:33 | `lto` | cold | 181.17 | 175.11 | 5.32 | 0.62 | 2 | pass |
| 4 | 23:27:38 | `lto` | warm | 125.75 | 119.18 | 5.40 | 0.62 | 0 | pass |
| 4 | 23:27:42 | `both` | cold | 191.50 | 185.93 | 5.44 | 0.32 | 2 | pass |
| 4 | 23:27:47 | `both` | warm | 126.04 | 119.67 | 5.36 | 0.44 | 0 | pass |
| 5 | 23:27:51 | `lto` | cold | 180.36 | 174.29 | 5.43 | 0.57 | 2 | pass |
| 5 | 23:27:56 | `lto` | warm | 126.48 | 119.89 | 5.35 | 0.38 | 0 | pass |
| 5 | 23:28:01 | `small` | cold | 180.44 | 174.37 | 5.37 | 0.23 | 2 | pass |
| 5 | 23:28:05 | `small` | warm | 125.23 | 119.22 | 5.33 | 0.37 | 0 | pass |
| 5 | 23:28:10 | `both` | cold | 191.79 | 185.78 | 5.42 | 0.38 | 2 | pass |
| 5 | 23:28:14 | `both` | warm | 125.52 | 119.24 | 5.25 | 0.47 | 0 | pass |
| 6 | 23:28:18 | `both` | cold | 192.58 | 186.56 | 5.37 | 0.52 | 2 | pass |
| 6 | 23:28:23 | `both` | warm | 125.81 | 119.80 | 5.36 | 0.43 | 0 | pass |
| 6 | 23:28:27 | `small` | cold | 181.61 | 175.54 | 5.55 | 0.26 | 2 | pass |
| 6 | 23:28:32 | `small` | warm | 125.21 | 119.08 | 5.39 | 0.55 | 0 | pass |
| 6 | 23:28:36 | `lto` | cold | 180.18 | 174.11 | 5.43 | 0.59 | 2 | pass |
| 6 | 23:28:41 | `lto` | warm | 125.51 | 119.17 | 5.36 | 0.35 | 0 | pass |
| 7 | 23:28:46 | `small` | cold | 182.84 | 176.77 | 5.52 | 0.65 | 2 | pass |
| 7 | 23:28:50 | `small` | warm | 126.04 | 119.60 | 5.34 | 0.80 | 0 | pass |
| 7 | 23:28:55 | `both` | cold | 192.73 | 186.71 | 5.42 | 0.51 | 2 | pass |
| 7 | 23:28:59 | `both` | warm | 126.17 | 119.65 | 5.53 | 0.45 | 0 | pass |
| 7 | 23:29:04 | `lto` | cold | 180.07 | 174.01 | 5.40 | 0.24 | 2 | pass |
| 7 | 23:29:09 | `lto` | warm | 125.62 | 119.41 | 5.29 | 0.56 | 0 | pass |
| 8 | 23:29:13 | `lto` | cold | 182.27 | 176.20 | 5.40 | 0.24 | 2 | pass |
| 8 | 23:29:18 | `lto` | warm | 125.61 | 119.19 | 5.30 | 0.32 | 0 | pass |
| 8 | 23:29:22 | `both` | cold | 191.96 | 185.95 | 5.36 | 0.68 | 2 | pass |
| 8 | 23:29:27 | `both` | warm | 125.60 | 119.37 | 5.35 | 0.50 | 0 | pass |
| 8 | 23:29:31 | `small` | cold | 180.22 | 174.15 | 5.49 | 0.55 | 2 | pass |
| 8 | 23:29:36 | `small` | warm | 126.11 | 119.50 | 5.41 | 0.50 | 0 | pass |
| 8 | 23:29:40 | `base` | cold | 202.96 | 196.94 | 5.43 | 0.33 | 2 | **FAIL** `peak_rss` |
| 8 | 23:29:45 | `base` | warm | 136.75 | 130.57 | 5.29 | 0.59 | 0 | pass |

##### GPU cache size on this PC

Would a smaller limit on Skia's GPU cache save memory without making drawing less smooth? The shipped limit is 96 MiB (`GPU_CACHE_LIMIT`); 64, 48, 32 and, as a control, 0 were tried in local release builds of `5b26f59` that differ only in that constant. A fresh process per run, sizes interleaved, on 2026-12-26 between 16:11 and 20:55, in held quiet periods. Other programs still used 5 to 32 % of the CPU; the last rounds were the busiest, which shows in their frame times. MB is MiB.

**M10 on the GPU** (`--renderer=gpu --perf-check`, the judged suite). Round 1 is each build's first launch, with a cold driver shader cache ([above](#first-launch-driver-shader-cache-cold-against-warm)). This suite reports no window create time.

| Limit MiB | Round | Frame ms: median / p95 / p99 / worst | Process peak / end | Skia cache peak | Growth (budget 8) | Other CPU % | Result |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 96 | 1 | 0.23 / 5.46 / 7.87 / 17.34 | 184.84 / 164.77 | 97.78 | -0.35 | 6 | pass |
| 96 | 2 | 0.23 / 5.51 / 7.56 / 13.06 | 129.70 / 127.44 | 97.78 | 0.21 | 6 | pass |
| 96 | 3 | 0.24 / 5.47 / 7.50 / 12.26 | 129.34 / 127.07 | 97.78 | 0.41 | 6 | pass |
| 96 | 4 | 0.22 / 5.40 / 7.66 / 13.22 | 130.83 / 127.78 | 97.78 | 0.60 | 7 | pass |
| 96 | 5 | 0.24 / 5.49 / 7.53 / 13.94 | 130.20 / 127.36 | 97.78 | 0.33 | 6 | pass |
| 96 | 6 | 0.76 / 12.32 / 22.66 / 56.10 | 129.36 / 126.60 | 97.78 | -0.36 | 20 | pass |
| 96 | 7 | 0.47 / 9.58 / 15.58 / 52.07 | 130.30 / 127.61 | 97.78 | 0.55 | 18 | pass |
| 64 | 1 | 0.26 / 5.55 / 7.90 / 15.63 | 196.77 / 176.41 | 97.78 | 0.59 | 5 | **FAIL** (peak_rss) |
| 64 | 2 | 0.25 / 5.46 / 7.36 / 29.35 | 129.46 / 126.95 | 97.78 | -0.22 | 7 | pass |
| 64 | 3 | 0.27 / 5.55 / 7.32 / 13.12 | 130.19 / 127.13 | 97.78 | -0.14 | 7 | pass |
| 64 | 4 | 0.26 / 5.51 / 7.42 / 12.46 | 130.19 / 127.09 | 97.78 | -0.75 | 7 | pass |
| 64 | 5 | 0.26 / 5.47 / 7.32 / 12.79 | 129.71 / 127.06 | 97.78 | 0.66 | 6 | pass |
| 64 | 6 | 0.34 / 7.27 / 11.78 / 33.27 | 130.13 / 127.76 | 97.78 | 0.79 | 12 | pass |
| 64 | 7 | 0.57 / 12.90 / 23.03 / 39.94 | 129.86 / 127.13 | 97.78 | -0.32 | 21 | pass |
| 48 | 1 | 0.25 / 5.59 / 7.68 / 15.01 | 196.37 / 177.39 | 97.78 | 0.66 | 6 | **FAIL** (peak_rss) |
| 48 | 2 | 0.27 / 5.53 / 7.46 / 12.28 | 130.61 / 127.65 | 97.78 | 0.56 | 6 | pass |
| 48 | 3 | 0.26 / 5.50 / 7.59 / 14.24 | 130.28 / 127.86 | 97.78 | -0.30 | 7 | pass |
| 48 | 4 | 0.27 / 5.55 / 7.38 / 13.13 | 129.75 / 127.68 | 97.78 | 0.41 | 9 | pass |
| 48 | 5 | 0.26 / 5.52 / 7.39 / 12.49 | 129.78 / 127.27 | 97.78 | 0.01 | 6 | pass |
| 48 | 6 | 0.40 / 8.90 / 14.78 / 25.90 | 130.69 / 128.44 | 97.78 | 0.32 | 15 | pass |
| 48 | 7 | 0.54 / 9.43 / 15.39 / 68.87 | 129.73 / 127.04 | 97.78 | 0.20 | 18 | pass |
| 32 | 1 | 0.27 / 5.55 / 7.75 / 20.75 | 197.28 / 177.16 | 97.78 | 0.47 | 7 | **FAIL** (peak_rss) |
| 32 | 2 | 0.27 / 5.56 / 7.45 / 12.06 | 129.30 / 126.51 | 97.78 | 0.42 | 6 | pass |
| 32 | 3 | 0.27 / 5.42 / 7.47 / 12.15 | 129.80 / 127.39 | 97.78 | 0.68 | 6 | pass |
| 32 | 4 | 0.25 / 5.43 / 7.46 / 12.58 | 129.64 / 127.07 | 97.78 | 0.47 | 5 | pass |
| 32 | 5 | 0.26 / 5.57 / 7.70 / 38.60 | 129.59 / 126.89 | 97.78 | -0.28 | 7 | pass |
| 32 | 6 | 0.54 / 8.73 / 13.75 / 34.90 | 129.29 / 126.92 | 97.78 | -0.08 | 16 | pass |
| 32 | 7 | 0.75 / 10.52 / 18.47 / 101.43 | 129.38 / 126.70 | 97.78 | 0.24 | 19 | pass |
| 0 (control) | 1 | 0.26 / 5.53 / 7.89 / 14.52 | 197.04 / 177.10 | 97.78 | 0.47 | 6 | **FAIL** (peak_rss) |
| 0 (control) | 2 | 0.27 / 5.46 / 7.52 / 12.88 | 130.04 / 126.93 | 97.78 | -0.76 | 7 | pass |
| 0 (control) | 3 | 0.25 / 5.43 / 7.23 / 95.61 | 129.59 / 127.12 | 97.78 | 0.41 | 5 | pass |
| 0 (control) | 6 | 0.39 / 8.13 / 12.62 / 36.23 | 129.08 / 127.19 | 97.78 | 0.02 | 12 | pass |
| 0 (control) | 7 | 0.60 / 9.46 / 14.50 / 35.19 | 129.40 / 126.42 | 97.78 | 0.15 | 18 | pass |

- **The 0 (control) build has no rounds 4 and 5:** they are missing from the table, and no reason is recorded.
- **No limit changed the process's memory, not even 0:** warm runs peak at 129.08 to 130.83 MB at every size, and Skia's cache at 97.78 MB.
- **M10 does not exercise the limit, so it cannot justify a smaller one.** It scrolls once in one direction in a small window. Nearly all the counted memory is page pictures the demo holds; Skia cannot free resources that are in use, whatever the limit.

**A heavier scenario** (example `gpu_cache`, a report without budgets): a 2240 × 1300 pixel window at scale 2, scrolling back over pages, zooming, pages drawn directly, page turns both ways, resizing, reopening; 4 rounds. "Resources made" is a lower bound, counted between frames. Every run drew 150 page pictures and dropped 94 from the demo's own page cache.

| Limit MiB | Run | Frame ms: median / p95 / p99 / worst | Frames over 16.7 ms | Process peak | Skia peak | Graphics memory (Windows, dedicated) | Resources made | Other CPU % |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 96 | 1 | 0.44 / 2.56 / 7.31 / 35.82 | 2 | 123.6 | 114.9 | 198 | 164 | 14 |
| 96 | 2 | 0.46 / 2.94 / 9.04 / 34.34 | 7 | 123.5 | 114.9 | 186 | 164 | 15 |
| 96 | 3 | 0.62 / 3.41 / 9.82 / 47.47 | 14 | 124.2 | 114.9 | 191 | 164 | 24 |
| 96 | 4 | 0.47 / 3.27 / 8.55 / 60.56 | 6 | 123.2 | 114.9 | 195 | 164 | 19 |
| 96 | 5 | 0.47 / 2.30 / 8.29 / 44.43 | 10 | 123.4 | 114.9 | 188 | 164 | 18 |
| 64 | 1 | 0.40 / 2.21 / 7.47 / 41.29 | 5 | 123.7 | 114.9 | 188 | 126 | 14 |
| 64 | 2 | 0.37 / 2.24 / 7.58 / 38.53 | 2 | 123.4 | 114.9 | 197 | 126 | 11 |
| 64 | 3 | 0.43 / 2.46 / 7.85 / 69.28 | 3 | 123.3 | 114.9 | 197 | 126 | 13 |
| 64 | 4 | 0.49 / 2.83 / 8.72 / 35.02 | 4 | 123.9 | 114.9 | 195 | 126 | 17 |
| 64 | 5 | 0.72 / 3.48 / 11.31 / 82.81 | 16 | 123.3 | 114.9 | 192 | 126 | 23 |
| 48 | 1 | 0.37 / 2.30 / 6.53 / 26.20 | 2 | 123.5 | 114.9 | 188 | 112 | 13 |
| 48 | 2 | 0.41 / 2.74 / 7.59 / 50.40 | 5 | 123.1 | 114.9 | 191 | 112 | 12 |
| 48 | 3 | 0.41 / 2.45 / 7.10 / 52.07 | 2 | 123.6 | 114.9 | 186 | 112 | 12 |
| 48 | 4 | 0.52 / 2.96 / 9.08 / 53.38 | 6 | 123.5 | 114.9 | 199 | 112 | 18 |
| 48 | 5 | 0.47 / 2.73 / 7.81 / 44.06 | 5 | 123.2 | 114.9 | 195 | 112 | 17 |
| 32 | 1 | 0.44 / 2.96 / 9.20 / 44.57 | 7 | 123.7 | 114.9 | 197 | 114 | 15 |
| 32 | 2 | 0.41 / 2.57 / 7.19 / 38.55 | 1 | 123.1 | 114.9 | 197 | 114 | 11 |
| 32 | 3 | 0.92 / 6.12 / 15.47 / 132.57 | 33 | 122.9 | 114.9 | 197 | 114 | 32 |
| 32 | 4 | 0.46 / 3.26 / 7.48 / 78.04 | 7 | 123.6 | 114.9 | 190 | 114 | 19 |
| 32 | 5 | 0.42 / 2.63 / 6.75 / 40.25 | 2 | 124.0 | 114.9 | 197 | 114 | 12 |
| 0 (control) | 1 | 0.35 / 3.63 / 6.93 / 39.28 | 3 | 122.7 | 114.9 | 188 | 29 | 9 |
| 0 (control) | 2 | 0.40 / 3.86 / 8.01 / 66.96 | 1 | 123.1 | 114.9 | 195 | 29 | 14 |
| 0 (control) | 3 | 0.49 / 4.13 / 7.56 / 44.49 | 3 | 123.1 | 114.9 | 188 | 29 | 13 |
| 0 (control) | 4 | 0.59 / 5.10 / 10.51 / 52.45 | 6 | 123.3 | 114.9 | 202 | 29 | 22 |
| 0 (control) | 5 | 0.48 / 4.65 / 8.43 / 41.72 | 11 | 123.5 | 114.9 | 188 | 29 | 19 |

By size:

| Limit MiB | Runs | Median of p95 | Median of p99 | Lowest / highest p95 | Scroll back and forth p95 | Page turns p95 | Page turns, Skia peak MiB |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 96 | 5 | 2.94 | 8.55 | 2.30 / 3.41 | 3.34 | 1.06 | 95.9 |
| 64 | 5 | 2.46 | 7.85 | 2.21 / 3.48 | 2.99 | 1.02 | 68.5 |
| 48 | 5 | 2.73 | 7.59 | 2.30 / 2.96 | 2.86 | 1.14 | 68.5 |
| 32 | 5 | 2.96 | 7.48 | 2.57 / 6.12 | 3.14 | 1.20 | 68.5 |
| 0 (control) | 5 | 4.13 | 8.01 | 3.63 / 5.10 | 3.91 | 1.14 | 68.5 |

- **The scenario does react to the limit:** the control, 0, has a higher p95 than every other size in the median (4.13 ms against 2.46 to 2.96). At 32, resources are freed and made again while scrolling back and forth (26 each in a run; none at 48 and above).
- **96, 64, 48 and 32 cannot be told apart in smoothness.** The differences are smaller than the spread between runs, and follow the other CPU load.
- **What a smaller limit saves here is graphics memory during page turns only:** Skia held at most 68.5 MiB instead of 95.9. The peak over the whole scenario is 114.9 MiB at every size, over every limit tried and under the 128 MB target, because those page pictures are in use.
- **Process memory and graphics memory are separate on this card.** The process peaked at 122.7 to 124.2 MB at every size while Windows counted 186 to 202 MB of the card's own memory for it. On a laptop whose graphics share the PC's memory, the 27 MiB would come out of system memory (inference; not measured).

**Recommendation: keep 96 MiB for now.** No smaller limit lowered the process's memory or either peak, so none helps with the 192 or 128 MB figures. 64 and 48 showed no cost either, so they are the sizes to try again on the Intel laptop. 32 already makes resources again while scrolling. The shipped constant is unchanged.

##### Where the 196 MB peak comes from

From the reports of the first two builds:

- In the first build's process the peak equals the end-of-run-1 sample (196.36 MiB). That sample is taken after the page turns and before the resource loss and recovery step, so the loss did not cause it.
- Skia's cache at that sample was 93.48 MiB, the same as at the end of run 1 in all five processes of the second build, whose process memory there was 127.62 to 139.88 MiB. The difference of about 57 to 69 MiB was therefore outside Skia's counted cache.
- The CPU processes of the second build ended run 1 near 122.5 MiB and peaked near 142.5 between samples; the first build's CPU peak was 155.34.
- Tested since: a launch with a cold driver shader cache peaks at 184.84 to 198.09 MB and a warm one near 130 ([first launch](#first-launch-driver-shader-cache-cold-against-warm)). The 196.36 MB run was the first GPU M10 launch of its build, which fits; that its shader cache was cold is inference, because nobody looked at the time.

#### Windows desktop PC, 2026-12-28, `b5601b1`

The CI build of `b5601b1` (M0 run 52202247277), the first whose M10 suite also judges the peak that Windows itself counted (`peak_rss_os`). Same PC, card and driver (597.21). Seven runs from 01:56 to 02:00 UTC: three `--device-check` and three `--perf-check` on the GPU, and one `--perf-check` on the CPU. None was dropped or repeated. The screen and the GPU were locked for them, but the PC was not reserved as quiet, and a watching program polled throughout.

Memory, in MB as the suite reports it (budget 192 for both figures):

| Run | M10 GPU: `peak_rss` / `peak_rss_os` | M10 CPU: `peak_rss` / `peak_rss_os` |
| --- | --- | --- |
| Device check 1 | 174.35 / 179.48 | 132.40 / 132.40 |
| Device check 2 | 120.03 / 126.95 | 132.03 / 132.03 |
| Device check 3 | 119.64 / 125.71 | 132.32 / 132.32 |
| Perf check 1 | 119.64 / 125.86 | 132.63 / 132.63 |
| Perf check 2 | 119.91 / 125.91 | — |
| Perf check 3 | 119.86 / 125.99 | — |

- **All of them pass.** Graphics resources peaked at 97.78 MB in every GPU run. On the GPU Windows counted 5.13 to 6.92 MB more than the suite's samples; on the CPU the two agree.
- **Device check 1 is about 54 MB higher.** It was the first launch of that unpacked program. That this is the reason was not established.
- **Not tested:** starting the program with no console at all, for the PowerShell process that reads Windows' figure.

M11 shell, cold create in ms (budget 500):

| Device check | GPU | Of it, GL display and hidden window | First present | CPU | Exit code |
| --- | --- | --- | --- | --- | --- |
| 1 | **552.41 FAIL** | 345.66 | not listed | 122.34 | 1 |
| 2 | **720.27 FAIL** | 392.26 | 158.18 | 138.51 | 1 |
| 3 | 372.46 | 289.06 | 29.17 | 139.69 | 0 |

- **Two of three GPU runs miss the budget.** They stay recorded as FAIL. All perf checks end with exit code 0.
- **Most of the time is the GL display and its hidden window:** 54 to 78 %. In run 2 the first present was slow as well, in the range seen with a cold shader cache (82.9 to 172.1); whether the cache was cold was not recorded.
- What that step does, and a change that was measured here and not kept: [COLD-CREATE.md](COLD-CREATE.md).

#### Windows desktop PC, 2026-12-28, `3cf50f9`

The CI build of `3cf50f9` (M0 run 52211537323), which loads the card's driver on a second thread (since taken out). Same PC, card and driver (597.21). Three `--device-check` runs from 12:14 to 12:16 UTC, with the PC locked as quiet. None was dropped or repeated. All pass with exit code 0 and no failed check.

| Run | M10 GPU: `peak_rss` / `peak_rss_os`, MB (budget 192) | M10 CPU: `peak_rss` / `peak_rss_os`, MB | M11 GPU cold create, ms (budget 500) | M11 CPU cold create, ms |
| --- | --- | --- | --- | --- |
| 1 | 120.00 / 126.74 | 132.74 / 132.74 | 176.19 | 51.91 |
| 2 | 119.29 / 125.50 | 133.05 / 133.05 | 189.05 | 55.75 |
| 3 | 120.28 / 126.77 | 132.61 / 132.61 | 173.70 | 57.36 |

- Graphics resources peaked at 97.78 MB in every GPU run. The program had been started before, so these are not first launches with a cold shader cache.
- The faster cold creates than those of `b5601b1` above are not the thread's doing: in 144 launches of both builds in turn on the same day it saved about 15 ms there, and the first frame came later. That comparison: [COLD-CREATE.md](COLD-CREATE.md#result-on-the-real-card).

#### Windows desktop PC, 2026-12-31, `c634697`

A local build (profile `demo`) of `c634697`, which keeps one live GL context per thread. Same PC, card and driver (597.21), locked as quiet, 19:28 to 19:34 UTC. Three `--device-check` runs; all pass with exit code 0 and no failed check.

| Run | M10 GPU: frame median / p95 / p99, ms (budget 25 / 50 / 100) | M10 GPU: `peak_rss` / `peak_rss_os`, MB (budget 192) | M10 CPU: `peak_rss`, MB | M11 GPU cold create, ms (budget 500) | M11 CPU cold create, ms |
| --- | --- | --- | --- | --- | --- |
| 1 | 0.21 / 4.38 / 6.32 | 120.36 / 126.55 | 127.71 | 217.42 | 45.44 |
| 2 | 0.22 / 4.29 / 6.35 | 119.30 / 125.39 | 128.03 | 204.74 | 55.38 |
| 3 | 0.22 / 4.25 / 6.21 | 119.16 / 126.08 | 127.82 | 206.55 | 45.18 |

- **The change costs no measurable frame time.** `--renderer=gpu --perf-check` in 8 pairs with `c7161e1`, the commit before it, in alternating order. Medians, before and after: frame p95 4.35 and 4.33 ms (ranges 4.33 to 4.52 and 4.26 to 4.45), `peak_rss_os` 126.15 and 126.34 MB.
- Rule set before the run: a pair is left out and repeated once if another program used more than half a processor core. That took out the first three pairs. They passed too, and with them instead of their repeats the p95 medians are 4.38 and 4.36 ms.
- `caret_gpu`, `first_launch probe` and the smoke runs of the M0 window and the shell on the GPU pass, with the line `gl_shares`.
- The programs had been started before, so these are not cold first launches.

#### Browser on the same PC, 2026-12-26

The web ZIP from CI run 51795928242 (commit `800e8c6`), served on localhost and opened with `?device-check`, then `?renderer=cpu&device-check`. The browser was Chrome for Testing 159.0.8154.112 (Google Chrome is not installed on this PC) with a new, empty profile; the flags that stop Chrome pausing a covered window were set. The window was 1264 × 749 at device pixel ratio 1, in front and visible. No keyboard or mouse input during the runs; another program's Python process used about one CPU core, and the game client and remote-desktop service stayed running.

- **WebGL ran on the graphics card:** `ANGLE (NVIDIA, NVIDIA RTX A2000 12GB (0x00002571) Direct3D11 vs_5_0 ps_5_0, D3D11)`, `gpu_is_software` false. The CPU run reports renderer `cpu`.
- **Every check passes on both renderers.** Budgets: M10 frame 16 / 50 / 100 ms on WebGL 2 and 120 / 200 / 300 on the CPU; wasm heap 256 MB peak on WebGL 2 and 288 on the CPU, 8 MB growth; idle 0 frames.
- **Graphics memory** on WebGL 2 peaked at 86.64 MB (Skia's count; budget 160).
- **Close times** (M11 areas, median / p95): 2.4 / 3.4 ms on WebGL 2 and 3.1 / 4.4 on the CPU (budgets 50 / 100).
- **Context loss:** M10's three recovery rounds pass on both, with the same draw ops and no differing pixels.

## To measure

For every device:

1. Plug it in, turn battery saver off and close other programs.
2. Use a build of the commit being measured. Open the run under the repository's **Actions** tab, then its **Summary**, and download the app from there. [README.md](../README.md#trying-the-builds) says how to get past the unsigned-app warnings.
3. Leave the window in front until the result appears. It opens and closes many windows or areas; that is the test.
4. Keep the JSON file. It holds the whole result and what the machine is: OS, CPU, memory and GPU names. It has no user, computer or network name and no serial number.
5. Send the file, or copy its figures into the table above. **A miss is a result too.**

### Intel laptop, Windows

1. From the **Stavro Graphics M0** run, download `stavro-graphics-demo-windows-x86_64-…zip` and extract it.
2. Open PowerShell in the extracted `stavro-graphics-demo` folder and run:

   ```powershell
   .\stavro-graphics-demo.exe --device-check
   ```

3. The last lines printed are the rows for the table. The file is `stavro-device-check\device-check-windows.json`.

If a GPU row says `unavailable`, the driver has no OpenGL that Skia can use. That is the answer for that laptop: the app itself then runs on the CPU.

### Intel laptop, Linux

1. From the same run, download `stavro-graphics-demo-linux-x86_64-…tar.gz` and extract it.
2. Install `pciutils` and `mesa-utils`, so that the check can name the graphics card and the GL driver.
3. In a desktop session, in the extracted folder:

   ```sh
   ./stavro-graphics-demo --device-check
   ```

4. The file is `stavro-device-check/device-check-linux.json`. If `gl_renderer_is_software` is `true`, GL did not use the graphics card.

### Mac (Apple silicon)

1. From the **Stavro Graphics Apple** run, download `Stavro-Graphics-M0-macos-arm64-…tar.gz` and double-click it.
2. In Terminal, in the folder with the app:

   ```sh
   xattr -dr com.apple.quarantine "Stavro Graphics M0.app"
   "Stavro Graphics M0.app/Contents/MacOS/Stavro Graphics M0" --device-check
   ```

3. The report is printed and saved as `stavro-device-check/device-check-macos.json`.

### iPad

This needs a TestFlight build made from a commit that has the check. Build 149 does not have it.

1. Open the app. In the toolbar's overflow menu (**…**), choose **Device Check**, then **Start**.
2. Do not touch the iPad while it runs. The app does not answer for a minute or more.
3. In the results, choose **Save Report** and save `device-check-ipados.json` to Files, or share it.

### Browser with a real GPU

1. From the **Stavro Graphics M0 · web** run, download `stavro-graphics-web-…zip` and extract it.
2. In the extracted folder, start a web server, for example `python3 -m http.server 8000`.
3. Open <http://localhost:8000/index.html?device-check> and keep the tab in front. After the results appear, choose **Save report**.
4. Open <http://localhost:8000/index.html?renderer=cpu&device-check> and save that report too, under another name.

If the results say that WebGL runs in software, turn on hardware acceleration in the browser's settings and run it again.

## How the check works

| Platform | Command | What runs |
| --- | --- | --- |
| Windows, Linux | `stavro-graphics-demo --device-check [dir]` | `--perf-check` and `--shell-smoke`, each on the GPU and then the CPU renderer, each in its own process |
| macOS app | `--device-check [dir]` | the app's `--perf-check` and `--integration-check`, each in its own process |
| iPad app | **Device Check** in the toolbar | the M10 suite on a layer, then 5 + 50 chart views |
| Web | `?device-check` | the M10 suite on the page's canvas, then 5 + 50 drawing areas |

- The figures come from the same code as the CI suites. The exit status is 0 only when every suite that this build has a renderer for passes.
- **Peak MB** of a desktop M10 row is three figures: the largest of the suite's samples, the peak as the system itself counted it (judged on Windows, reported on Linux, a dash on macOS; [what it is](M10-BUDGETS.md#the-systems-own-peak-added-2026-12-27)), and the GPU cache. The results above are from before the second one existed.
- The iPad is judged by the macOS app's budgets, the nearest CI target's, as the budget documents say. Its memory growth is read from resident memory, because `vmmap` does not exist there.
- A fact about the machine that cannot be read is `null`.
- CI runs the desktop and macOS checks as informational steps and uploads them as `device-check-…`. The web test runs the page's check and requires it to finish and report; it does not judge its figures.
