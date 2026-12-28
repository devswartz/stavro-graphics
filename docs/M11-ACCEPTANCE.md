# M11 acceptance, per target

This file covers roadmap M11, "Native integration" ([ROADMAP.md](ROADMAP.md)). The budgets were committed before any measuring code existed ([M11-BUDGETS.md](M11-BUDGETS.md), commit 0b659a7) and were not changed afterwards. A milestone is complete only when **all four targets pass**.

**Result: every judged CI row passes on all four targets.** Windows, macOS and web are measured on `b0c925c`, one commit, with every CI run on it. Linux failed on `b0c925c` and is re-measured on `6c9052d`, the GTK scale-2 fix (see "GTK at scale 2: the fix"):

| Target | Result | Run |
| --- | --- | --- |
| Windows | **PASS** (every judged row) | desktop 49971219716, Windows job |
| Linux | **PASS** (every judged row) on `6c9052d`. The GTK host at `GDK_SCALE=2` on llvmpipe measures frame 16.71 / 26.36 / 47.05 (≤ 25 / 50 / 100), first-input max 50.51 (≤ 100) and warm create median 95.26 (≤ 150). On `b0c925c` it failed 4 figures in 3 rows: frame median **25.41** and p95 **58.63**, first-input max **107.98**, warm create median **184.21** | desktop 50164047058, Linux job (`6c9052d`); the failure was 49971219716 |
| macOS | **PASS** (every judged row) | apple 49971219730 |
| Web GL | **PASS** (every judged row, frame p95 and p99 now measured) | web 49971219718 |
| Web CPU | **PASS** (every judged row) | web 49971219718 |
| iPad (extra) | simulator and device builds **pass**; hands-on rows pending | apple 49971219730 |

The hands-on rows below are pending.

All three workflows also ran on `6c9052d` and passed: desktop 50164047058 (Windows and Linux), web 50164047088 and Apple 50164047327 (TestFlight not dispatched). `6c9052d` changes only the GTK host, the demo's chart construction and one raster readback (see "GTK at scale 2: the fix"). Its web run measured GL 4.1 / 14.6 / 87.6 and CPU 21.4 / 41.1 / 119.8 for the area frame, and 0 MB heap growth on both renderers.

**Revision under test:** `b0c925c`. This is the combined M11 tree (`6fb69d6` and the GTK performance work `7d441f8`), with:
- section 14's frame percentiles (`a17b278`);
- main at `5b27748` merged in. The merge brings the M10 flake fixes: the overdraw cuts in `demo/src/doc.rs` and `skia/src/gl.rs`, M10 departure 15 (macOS growth) in `demo/src/perf_check.rs`, and the **Runner CPU** line in `scripts/perf-summary.py`.

The next commit fills in this file's results and changes no code.

**CI runs on `b0c925c`.** All three were triggered by the push and run on hosted runners. None was rerun.

| Run | Workflow | Conclusion | Runner CPU (the summary's **Runner CPU** line) |
| --- | --- | --- | --- |
| 49971219716 | Desktop (Windows and Linux) | **failure**: Windows passed every step. Linux failed one step, "M11 integration, regression, GTK host and AT-SPI checks", on the GTK smoke at scale 2. Every M0–M10 step passed. | Windows: AMD EPYC 9V45, 4 logical cores. Linux: AMD EPYC 7763, 4 logical cores |
| 49971219718 | Web (WebGL 2 and CPU) | success: sections 1–14 on both renderers | AMD EPYC 9V74, 4 logical cores |
| 49971219730 | Apple (macOS demo and app, iPad build) | success: the macOS demo's M0–M10 steps; the core's `--integration-check` and `--regression-check`; the AppKit app's own `--integration-check`; the iPad simulator and device builds. TestFlight was not dispatched. | Apple M1 (Virtual), 3 logical cores |

Runs 49970079277, 49970079726 and 49970079664 (on `61be586`, before the main merge) were superseded before completion.

**Web GL frame median (M10 budget 16 ms) in every combined-tree web run:**

| Run | Revision | M10 WebGL 2 frame median | Runner CPU | Result |
| --- | --- | --- | --- | --- |
| 49960194019 | f1672f2 (Windows shell branch) | 16.7 ms | AMD EPYC 7763 | **FAIL** |
| 49962749642 | 6fb69d6 | 13.1 ms | Intel Xeon 6975P-C | pass |
| 49966130707, attempt 1 | a17b278 | 16.7 ms | AMD EPYC 7763 | **FAIL** |
| 49966130707, attempt 2 | a17b278 | 12.9 ms | Intel Xeon 6975P-C | pass |
| **49971219718** | **b0c925c** (measured) | **11.6 ms** | AMD EPYC 9V74 | **pass** |

Across these runs the median spans 11.6 to 16.7 ms on SwiftShader, a spread of 5.1 ms against a 16 ms budget. Both misses were on an AMD EPYC 7763. Attempt 2 of 49966130707 was a rerun on a branch run, not on the measured commit; it does not cancel attempt 1, which stays a FAIL. The measured commit includes main's two overdraw cuts. M10-ACCEPTANCE ("Two flaky misses on 56b5e46") shows that the cuts lowered the median on every SKU measured again, the 7763 from 16.6 to 15.1 ms. This run drew an EPYC 9V74, so the cuts have not yet been measured on the 7763 in an M11 run. A run over 16 ms is a fail; nothing here is waived ([KNOWN-GAPS.md](KNOWN-GAPS.md), runner-SKU risk).

Earlier runs on the M11 code, and what changed after them:
- **Windows growth, f075c97.** Desktop run 49945610628 measured **144 MB** of RSS growth over the 50 Windows shell cycles (Linux 0). Every cycle ran inside one winit callback, so Windows never pumped the destroyed windows' messages, and their teardown (about one client-sized frame each) never ran. bf6a1c4 opens each area in one event-loop turn and closes it in the next (departure 16). Windows shell growth has measured between −2.82 and +4.27 MB since.
- **Windows UIA hang, bf6a1c4.** Desktop run 49947785324 hung for 30 minutes after the word check. `SendKeys.SendWait` waits for the foreground window to take the key, and the decoy form lived on the script's own thread, which did not pump messages. d7c7a0a moves the decoy into its own process, with a 5-minute watchdog and a timeout per step (departure 19).
- **Windows UIA menu check, 0ab4ba7.** Desktop run 49957331633 added a judged check: "screen reader: the F10 drop-down is a UIA Menu with named MenuItems".
  - **It failed.** UIA sees the drop-down as an unnamed `Pane` (class `#32768`), and the window's UIA tree has no `MenuBar`.
  - **It was replaced, not dropped silently.** 2f330c9 judges what a screen reader gets through MSAA: the menu bar (`OBJID_MENU`) with every menu by name. f1672f2 adds the F10 drop-down (`MENUPOPUP`) with its rows by name.
  - **The UIA gaps stay open.** They are recorded in the report's `screen_reader` block (`gap_uia_menu_bar`, `gap_uia_dropdown_items`) and in [KNOWN-GAPS.md](KNOWN-GAPS.md).
  - **Check count.** The UIA script has run 13 checks (590ee94, run 49956498796), then 14 (0ab4ba7 with the failing check; 18fc499, run 49958021068, with the MSAA menu bar instead), then **15** (f1672f2 and this revision). A sixteenth, "script ran to the end", is written only when the script throws.
- **Web heap growth.** The web host built a new `FontBook` for each area. Skia's HarfBuzz face cache (100 faces, not cleared by `purge_all_caches`) kept every closed area's fonts, so the wasm heap grew **17.56 MB** over the loop (87.56 → 105.12 MB), a FAIL. 6f74f29 loads the bundled fonts once per thread (departure 21). Section 14 now measures 0 MB on both renderers. 2281a8e keeps the judged row at the budget as written. The growth after cycle 10 is reported beside it as a diagnostic only (departure 20).
- **Web section 14 frame percentiles, a17b278.** Until then section 14 reported the area's frame time as min, median and max only, so the web GL area's p95 and p99 were **not measured** on `6fb69d6`: its max, 143.7 ms, is over the p99 budget. a17b278 computes median, p95 and p99 by nearest rank and judges them against the M10 web budgets. A missing reading fails. In the branch run the values were GL 3 / 10.2 / 74 and CPU 21.2 / 40.3 / 115 ms.
- **The GTK host under llvmpipe.** 3db662e, 988eea8 and 5c8273d measure frame time as M10 defines it and split each number into Stavro's own work and GTK/GSK. They upload frames premultiplied and run an unjudged Cairo-renderer smoke beside the judged default. On `6fb69d6` (run 49962749582) the GTK smoke failed cold create at scale 1 (980.8 ms, an empty Mesa shader cache), and frame median 27.14 and steady latency 36.45 ms at scale 2. The GTK performance work (`7d441f8`) then:
  - presents the area in 256 px tiles and makes only the changed ones again; the one-colour parts of a tile are colour nodes, the rest textures;
  - judges the first create on a Mesa shader cache filled by a prior launch (departure 22);
  - samples memory after the host's own window has drawn (departure 29).

  Before tiling (run 49952273666) the scale-2 frame was 37.1 / 50.4 / 127.8 ms. Tiling alone pushed the scale-2 warm create to 152.8–156.2 ms (FAIL); the adaptive one-texture policy brought it back. The scale-2 frame median was 26.3 ms in run 49961775940 and 32.04 ms in run 49964550573 (`7d441f8`, on an Intel Xeon 6975P-C). It is 25.41 ms on the measured commit. "The GTK rows" below compares the last two.

Cell values:
- **pass**: ran in CI on that target and met the budget.
- **FAIL**: ran and missed.
- **pending**: needs Devon's hardware.
- **n/a**: no such path.

Every judged figure on `b0c925c` is measured; no cell is "not measured".

## What is under test

### The drawing area

The unit is the demo's embeddable chart view, `DrawingArea` (`demo/src/area.rs`). It shows the chart, staff and text card, with the eight cards of the command catalog (Chart, Gallery, Board, Desk, Book, Text, Page, Document). The area offers each host one API:
- `resize`, `set_scale`, `input`, `key`, `focus`, `command`, `command_state`;
- `frame` and `wants_frame`;
- `render_rgba` and `render_with`;
- `access_tree` and `access_action`;
- `takes_shortcut` and `dispose`, with `area::live()` counting live areas, surfaces, offscreens and cache entries.

`demo/src/commands.rs` holds the catalog: 33 commands with ids, labels, groups, shortcuts and check or radio state, read by every host's menus and toolbar.

The library adds `src/access.rs`: `AccessTree`, `AccessRole` (`Document`, `Group`, `Heading`, `StaticText`, `Button`, `Image`, `Figure`, `TextInput`), `AccessAction` and `AccessText`. `View` gains two defaulted methods, `access` and `on_access_action`, so a static view still needs only `render`.

| Target | Host | Menus and toolbar | Accessibility API | Surface |
| --- | --- | --- | --- | --- |
| Windows | winit window (`demo/src/shell.rs`) | native Win32 menu bar and context menu through muda (`edge/win-menu`) | UI Automation through AccessKit; MSAA for the menus | Skia CPU raster into softbuffer |
| Linux | GTK 4 application (`gtk/`) | `GtkHeaderBar` with the primary menu (`GMenu` from the catalog), a pen toolbar row | AT-SPI through GTK's accessible widgets | Skia CPU raster uploaded as GDK textures (256 px tiles, only the changed ones; one-colour parts are colour nodes), presented by GSK (GL renderer by default) |
| macOS | AppKit app (`apple/`) through the FFI, one engine per window | File, Edit, View, Navigate, Pen, Window menus from the catalog; `NSToolbar` | NSAccessibility elements by node id ([apple/ACCESSIBILITY.md](../apple/ACCESSIBILITY.md)) | Skia CPU raster set on the view's `CALayer` |
| Web GL and CPU | the wasm page (`web/`) | HTML toolbar from the catalog | ARIA mirror of the area's tree (DOM nodes under the focusable canvas), checked with axe-core | Skia Ganesh on WebGL 2, or Skia raster with `putImageData` |
| iPad (extra) | UIKit app through the FFI | toolbar: Previous, card menu, Next, zoom % | UIAccessibility elements (flat list) | Skia CPU raster on the layer |

### Evidence names

- **I**: `--integration-check [dir]` (`demo/src/integration_check.rs`), the shared core check on a controlled clock with Skia's CPU raster. Parts: parity, commands, focus routing, access, display change, gestures, lifecycle (5 warm-up and 50 measured cycles), idle. The JSON is `m11-integration-<os>.json`. It runs on Windows, Linux and macOS, and inside the wasm build on both web renderers.
- **R**: `--regression-check [dir]`. It reruns replay and motion (M2), viewport (M3), paths (M4), images (M5), nested (M6), curl (M7), text (M8), print (M9) and integration (M11) in one process. The JSON is `regression-<os>.json`, with a step summary from `scripts/regression-summary.py`.
- **WS**: the Windows shell smoke (`--shell-smoke`, `m11-windows.json`) and the UIA script (`scripts/windows-uia.ps1`, `m11-windows-uia.json`). The script uses real keys and mouse from outside the process, judged against the `HMENU` and the UIA tree.
- **G**: the GTK smoke (`stavro-graphics-gtk --smoke`, `m11-gtk-linux.json`) in the real main loop with XTEST input, at scale 1 and at `GDK_SCALE=2`. **A**: `scripts/linux-a11y.py`, an AT-SPI walk from outside the process.
- **M**: the macOS app's own `--integration-check` (`m11-integration-macos-app.json`) with real `NSWindow`s, menus and toolbar.
- **W**: `web/parity/run.mjs` section 14 on both renderers (see [WEB.md](WEB.md)), `m11-web-<renderer>.json`, ARIA snapshots and axe results.
- The M10 suite (`--perf-check`, [M10-ACCEPTANCE.md](M10-ACCEPTANCE.md)) runs unchanged in the same jobs.

All of it is uploaded as `m11-comparison-<platform>-<sha>-r<attempt>` (`windows`, `linux`, `macos`, `web`).

## Reference hardware

The hosted runners of [M10-ACCEPTANCE.md](M10-ACCEPTANCE.md): `windows-2025`, `ubuntu-24.04` (GTK 4 under Xvfb on Mesa llvmpipe, no GPU), `macos-15` (Apple M1, virtual) and headless Chromium on `ubuntu-24.04` (WebGL 2 is ANGLE on SwiftShader).

## Budgets against measurements

All times in ms. Budgets in brackets. Every figure is from the runs on `b0c925c` listed above, except the Linux GTK scale-2 rows marked `6c9052d` (desktop run 50164047058), which give the `b0c925c` failure beside them, and the web frame and input-latency rows and web M10 figures marked `3d43d8f` (web run 51353420860, the first CI run with the shader warm-up of departure 34).

### Create → first frame and dispose (50 measured cycles after 5 warm-up)

| Target | Cold | Warm median / p95 (max) | Dispose median / p95 (max) | Result |
| --- | --- | --- | --- | --- |
| Windows shell (WS) | 77.6 (≤ 500) | 36.37 / 39.70 (≤ 150 / 250; max 41.42) | 0.90 / 1.35 (≤ 20 / 50; max 2.62) | pass |
| Windows core (I) | 41.29 | 23.02 / 29.85 (max 43.63) | 0.64 / 0.81 | pass |
| Linux GTK, scale 1 (G) | first create, Mesa cache filled by a prior launch: 312.9 (≤ 500; departure 22). Empty cache: **2022.1** (FAIL on a fresh llvmpipe cache, reported, not judged) | 138.39 / 151.42 (≤ 150 / 250; max 158.71) | 6.05 / 6.85 (≤ 20 / 50; max 7.56) | pass |
| Linux GTK, scale 2 (G), on `6c9052d` | first create, cache filled: 214.6 (≤ 500) | 95.26 / 106.85 (≤ 150 / 250; max 126.15) | 3.49 / 3.89 (≤ 20 / 50; max 5.06) | pass. On `b0c925c`: warm **184.21** / 193.29 (max 207.15), first create 358.5, dispose 6.66 / 7.38: **FAIL** (warm median) |
| Linux core (I) | 33.66 | 20.65 / 21.19 (max 21.33) | 0.51 / 0.57 (max 0.60) | pass |
| macOS app (M) | 328.83 (≤ 600) | 88.33 / 106.6 (≤ 200 / 300) | 11.34 / 18.65 (≤ 20 / 50) | pass |
| macOS FFI engine (M) | 53.08 | 39.16 / 50.06 | 0.47 / 0.96 | pass |
| macOS core (I) | 32.50 | 15.03 / 17.12 (max 18.29) | 0.19 / 0.27 (max 0.29) | pass |
| Web GL page (W) | n/a (see below) | 74 / max 95 (≤ 300 / 500) | 47 / max 68 (≤ 50 / 100) | pass |
| Web GL core in wasm (I) | 59 (≤ 1000) | 34 / 35.2 | 0.1 / 0.2 | pass |
| Web CPU page (W) | n/a (see below) | 61 / max 143 (≤ 400 / 600) | 38 / max 83 (≤ 50 / 100) | pass |
| Web CPU core in wasm (I) | 43.4 (≤ 1000) | 33 / 33.9 | 0.1 / 0.1 | pass |

Section 14 times the page's own cycle with the browser clock. It counts from creating an area until its first frame, and from closing it until the live count is back. It reports the median and max, not p95. A max within the p95 budget bounds the p95. The page's first area is created at load, so the page has no separate cold figure. The judged cold create is the core's in the wasm build.

The scale-2 warm create split at the median, by phase:

| Run (revision, runner CPU) | Warm median | GTK window and widgets | Area construct | First render | Realize | GTK present, layout and GSK (rest) |
| --- | --- | --- | --- | --- | --- | --- |
| 49964550573 (`7d441f8`, Intel Xeon 6975P-C) | 140.09 (pass) | 10.51 | 14.84 | 8.68 | 10.28 | 95.3 |
| 49971219716 (`b0c925c`, AMD EPYC 7763) | **184.21** | 24.59 | 18.28 | 8.77 | 13.20 | 117.91 |
| 50112336302 (`6be8a0a`, main, Intel Xeon Platinum 8573C) | **158.02** | 20.1 | 16.25 | 8.47 | 11.0 | 102.02 |
| 50153204494 (`d3b6739`, AMD EPYC 7763) | **168.0** | 23.8 | 17.8 | 8.8 | 12.6 | 101.7 |
| 50160720070 (`1397b46`, Intel Xeon 6975P-C) | 124.08 (pass) | 17.76 | 14.17 | 4.16 | 9.71 | 77.67: present after realize 3.67, wait for the first clock frame 1.37, clock frame to after-paint minus render 72.49 |
| 50164047058 (`6c9052d`, AMD EPYC 9V45) | 95.26 (pass) | 4.62 | 10.33 | 1.89 | 9.71 | 68.62: 2.93, 1.44 and 64.27 |

**The macOS app's cold create: 3 misses of 71 runs.** The budget is 600 ms. The latest miss is Apple run 51996077362 (`34de05a`, 2026-12-26): **688.28 ms** in the job macos-15, step "M11 integration and regression checks". The commit changes only documentation. The latest run was not repeated. Run 50112336558 was rerun three times on 17 December: two attempts were cancelled and the last failed before the M11 step, so no rerun gave another reading. The budget and the condition are unchanged.

*Measured.* The 71 Apple runs from `26efb25` to `34de05a` (17 to 26 December) whose report still exists:

| | Cold create |
| --- | --- |
| lowest / median / 90th percentile | 185.54 / 323.59 / 453.84 |
| highest pass | 598.54 (run 51783983266, `0273f5c`) |
| misses | **697.87** (run 50112336558, `6be8a0a`, 17 December), **624.33** (run 51337218308, `0cd0661`, 23 December), **688.28** (run 51996077362, `34de05a`, 26 December) |

- In each of the three runs it was the only failure of that check.
- **No commit owns a rise.** The median was 328.83 on 17 December (18 runs), 352.74 on 23 and 24 December (18), and 314.81 on 25 and 26 December (35). In the 13 runs since `9f27c0e` it is 292.63.
- **The same commit passes.** A later run of `34de05a` itself (52005520511) gave 357.39. That run is not among the 71. `4e9cbf3` gave 266.1 and 266.2, `ee24eb8` 246.9 and `9363807` 323.6. They differ from `34de05a` only in documentation.
- **The runner does not separate the misses.** Every report that names its machine says Apple M1 (Virtual), 3 cores, 7 GB, macOS 15.8.3. The last miss ran on the same image version (20261215.0602.1) as 59 other runs.
- **That job was slow in other rows too.** Its warm median (113.1) and warm p95 (176.4) are each the fourth highest of the 71, and its lifecycle section took the longest (23.2 s). Over all runs the cold create rises and falls with the warm median (rank correlation 0.69).

*Inferred.* A slow virtual machine probably contributed. That is not proven, and the cause of the misses is not known: those reports do not say which step was slow.

**Where the time goes.** From this revision the reports split each create into steps. The steps and "other" add up to the judged time, which is taken as before.
- **Desktop shell:** `breakdown` in the detail of the two create checks. The run also checks that the steps add up. On Windows the GL display and its hidden window are three steps since 2026-12-27: `hidden_window`, `gl_display` and `pixel_format` ([COLD-CREATE.md](COLD-CREATE.md)). The run checks that the first GPU window reports all its GL steps, in order; `scripts/recovery-summary.py` makes a miss fail CI. `launch` in the report gives process start to first frame; it judges nothing.
- **macOS app:** `create_breakdown` in the lifecycle section, with the same check.
- **iPad Device Check:** `create_breakdown` in its M11 part.
- **GTK:** `other` in the first create's `split_ms`, worked out after the gestures are judged, and `cycles_by_step_ms` for the warm create.

The warm rows are single cycles (the median, the 95th percentile and the slowest), because medians of steps do not add up. A step ends when the thing it names is done. AppKit asks for the first frame when it chooses to, so `until_first_frame_drawn` holds the wait and the drawing together.

*One real breakdown per host, CI on `99b97b1`* (Apple run 52005578141, M0 run 52005578115), in ms. Steps under 3 ms are summed as "small steps". None of these runs missed a judged budget, so they do not explain an earlier miss.

| Host | Create | Total | Steps |
| --- | --- | --- | --- |
| macOS app | cold | 251.56 | toolbar and controls 84.93, until the first frame is drawn 46.47, show window 37.68, engine 31.09, NSWindow 28.25, chart view 8.29, small steps 0.74, other 14.11 |
| macOS app | warm, median cycle | 92.13 | engine 39.92, toolbar and controls 13.49, until the first frame is drawn 13.32, show window 11.30, NSWindow 3.58, small steps 0.68, other 9.84 |
| Windows shell, CPU (judged) | cold | 118.76 | drawing area 49.68, show window 37.53, GPU attempt that falls back 12.60, first paint and present 7.48, native menu 6.54, small steps 4.93, other 0.01 |
| Windows shell, llvmpipe (informational) | cold | **653.87** (over 500) | **first present 442.65**, GL display and hidden window 74.36, drawing area 48.42, show window 40.23, GL context 27.49, first paint 8.27, native menu 5.44, accessibility adapter 3.10, small steps 3.88, other 0.04 |
| Linux shell, llvmpipe (informational) | cold | 115.03 | first present 41.24, drawing area 30.54, GL display and hidden window 23.91, GL context 13.93, small steps 5.40, other 0.01 |
| Linux GTK, scale 2 (judged) | warm, median cycle | 142.07 | clock frame to after-paint minus render 95.97, drawing area 16.89, window realize with GSK's renderer 13.39, GTK window and widgets 6.87, present after realize 4.17, small steps 4.77, other 0.00 |

- **On a real Windows driver** (the PC with the NVIDIA RTX A2000; six runs, 200 to 407 ms) most of the cold create is the GL display and its hidden window: [DEVICE-RESULTS.md](DEVICE-RESULTS.md#cold-create-step-by-step).
- **Windows on llvmpipe** misses the cold budget in most runs: 9 of the 12 earlier reports from this step that were read, 611 to 667 ms. The new steps put two thirds of the time in the first present. The present includes Skia's flush, so the first compile of its GL programs falls there.
- **Informational macOS device check.** In the same job its cold create was 185.69, but its warm p95 was **313.70** (over 300), the highest of the 42 device-check reports that were read (the next is 189.79). In that cycle every step over 1 ms was longer than in the median cycle, the engine included (99.15 against 38.05). The judged run in the same job gave 114.75. One sample; the cause is not known.

### Live resources, growth and idle

| Target | Live after every dispose | Growth over 50 cycles (≤ 8 MB) | Idle: frames in 2 s at rest (0) | Result |
| --- | --- | --- | --- | --- |
| Windows | back to baseline after every dispose, 0 leaks (WS); core areas, surfaces, offscreens, cache entries and bytes 0 → 0 (I) | shell RSS +0.46 MB (63.18 → 63.63, one cycle per event-loop turn); core **+7.47 MB** (27.59 → 35.07; within 8, with 0.53 MB to spare) | 0 frames, 0 OS repaints | pass |
| Linux | GTK: 55 cycles, 0 mismatches at both scales (G); core 0 → 0 (I) | GTK RSS 0.0 MB at both scales (463.07 → 463.07 and 492.81 → 492.81; sampling in departure 29); core −3.32 MB | 0 renders, 0 ticks, 0 window paints, with 68 access nodes attached | pass |
| macOS | app: FFI engines, workers, surfaces, areas and cache, plus views, controllers and windows, 0 → 0, 0 count misses over 55 cycles; three windows have three independent engines and all are released on close; core 0 → 0 (I) | judged growth **2.49 MB** under M10 departure 15 (`phys_footprint − MALLOC_MEDIUM dirty`, plus any rise in allocated malloc bytes; computed by `perf_check::memory_growth`, which the app's check calls, so the main merge applies it here too). Raw physical footprint −30.9 MB and the process's total memory +8.92 MB are reported, not judged. Core Animation +0 MB (flat at 1.2; guard ≤ 0.25). Core +0.90 MB | 0 frames, 0 ticks | pass |
| Web GL | live areas and canvases back to 1 and 1; WebGL contexts 1 → 1, 55 lost on dispose; 0 "too many contexts" warnings | wasm heap +0 MB (88 MB flat; after cycle 10, −0.44 MB, diagnostic) | 0 `requestAnimationFrame` requests, 0 frames | pass |
| Web CPU | live areas and canvases back to 1 and 1 | wasm heap +0 MB (88 MB flat) | 0 requests, 0 frames | pass |

The Windows core growth was +0.66 MB on `6fb69d6` and is +7.47 MB here. It passes, but close to the budget. One run does not show whether this is a trend. Later runs show that it is not: the figure flips between two levels on unchanged code ([DEVICE-RESULTS.md](DEVICE-RESULTS.md#where-the-memory-growth-comes-from)).

### Frame time and input latency of an embedded area (M10 budgets unchanged)

| Target | Frame median / p95 / p99 (max) | Input latency first / steady median | Result |
| --- | --- | --- | --- |
| Windows shell (WS) | 2.05 / 5.03 / 5.77 (≤ 25 / 50 / 100; max 7.25, 302 frames) | 2.17 / 1.90 (≤ 100 / 33; 47 samples) | pass |
| Linux GTK, scale 1 (G) | 11.86 / 19.48 / 93.55 (≤ 25 / 50 / 100; max 260.55, 529 frames at 990 × 620 px) | first max 34.59 / steady 17.14 (≤ 100 / 33; p95 31.20) | pass |
| Linux GTK, scale 2 (G), on `6c9052d` | 16.71 / 26.36 / 47.05 (≤ 25 / 50 / 100; max 115.78, 489 frames at 1980 × 1240 px) | first max 50.51 / steady 17.51 (≤ 100 / 33; p95 36.35, 127 samples) | pass. On `b0c925c`: frame **25.41** / **58.63** / 91.97 (max 169.02, 323 frames), first max **107.98**, steady 28.66: **FAIL** (frame median, frame p95, first-input latency) |
| macOS app (M) | 13.97 / 23.1 / 24.63 (≤ 33 / 66 / 120; 66 frames at backing scale 1) | 14.41 / 16.18 (≤ 120 / 50; 40 samples) | pass |
| Web GL (W), on `3d43d8f` | 2.9 / 7.5 / 9.7 (≤ 16 / 50 / 100; max 153.8, 122 frames) | 17.5 / 3.8 (≤ 150 / 33; 34 samples, max 18.9) | pass |
| Web CPU (W), on `3d43d8f` | 20.9 / 36.6 / 157.6 (≤ 120 / 200 / 300; max 157.6, 88 frames) | 35.1 / 20.4 (≤ 300 / 150; 35 samples, max 46.6) | pass |

**One first-input miss at scale 1, 2026-12-26.** M0 run 52016162881 (`2b6aca3`, Intel Xeon Platinum 8573C) failed `input_latency` in the step "M11 integration, regression, GTK host and AT-SPI checks": first max **133.51 ms** against 100. The steady median, 16.09, passed. The run was not rerun, and the budget and the condition are unchanged. The commit changes only documentation; `99b97b1`, with the same code, gave 24.85.

*Measured.*
- **How unusual.** It is the only scale-1 miss in the 80 M0 runs that have the report. The next highest is 36.28 and the middle value 25.38. At scale 2 three older runs missed (107.41, 115.09 and 117.66); this run gave 54.34.
- **Which gesture: not recorded.** The report kept only totals over the 11 first samples: the inputs before the first marked gesture, three pen drags, four wheel or Ctrl+wheel gestures and three clicks on words.
- **Which part.** The largest own-work time among the 11 is 104.84 ms (middle value over the 80 runs 3.74, next highest 6.22). The largest time outside own work is only 28.67, so the slow sample is mostly own work. Own work is the input handlers, `frame(t)`, the render and the tiles; the report did not separate them for one sample.
- **The rest of the run was ordinary.** The first samples' median is 10.16. The frame is 6.00 / 12.63 / 55.97, and the p99 of the raster (10.56) and of own work (10.83) rank 21st and 26th of the 80. The report has no figure for the CPU's load.
- **Code before the gestures.** That build and `99b97b1` did a little more than `4e9cbf3` there: once, after the first frame and before any input, the smoke added up seven durations and put one more figure in the report. No such code ran during a gesture.

*Inferred.* The process or the machine probably stalled once, rather than being slow throughout. That extra arithmetic is an unlikely cause, but it was not ruled out by a test.

**The cause is not known**, and a later passing run does not explain it. The arithmetic now runs after the check is judged; that is not a fix for the miss. From this revision `input_latency` also has `first_samples_ms`: each first sample with its gesture's name, its total and its parts. It is report only.

Section 14 reports the web area's frame median, p95 and p99 by nearest rank (a17b278), judged against the M10 web budgets. A missing reading fails.

The M10 suite on this revision, for reference, all passing. Figures are frame median / p95 / p99, then first-input p95 and steady median. The CPU of each runner is the summary's **Runner CPU** line (M10-ACCEPTANCE, "Two flaky misses on 56b5e46"):
- Windows (AMD EPYC 9V45): 8.48 / 12.81 / 15.4; 15.23 and 6.46.
- Linux (AMD EPYC 7763): 10.76 / 15.17 / 17.54; 17.16 and 8.42.
- Web GL, on `3d43d8f` (Intel Xeon 6975P-C): 11.0 / 17.9 / 21.8; 28.1 and 6.7.
- Web CPU, on `3d43d8f` (Intel Xeon 6975P-C): 69.6 / 101.8 / 135.4; 114.2 and 64.1.
- macOS (Apple M1, virtual): demo 10.49 / 16.44 / 20.94, 18.3 and 8.49; app 12.67 / 19.37 / 25.34, 23.28 and 10.93.

### The GTK rows: where the time goes

On the CI runner GTK renders with GSK's GL renderer on Mesa llvmpipe, which is the CPU. At `GDK_SCALE=2` the area is 1980 × 1240 device pixels. The smoke splits each frame into Stavro's own work (render, tile diff and texture upload) and the rest (GTK and GSK). The two tables below compare the measured run with the last run before the main merge, row by row. Values are from each run's `m11-gtk-linux.json`.

Frame time at scale 2 (median / p95 / p99):

| Run (revision, runner CPU) | Frame | Stavro's own work | GTK and GSK | Engine render median | Textures per render (median) |
| --- | --- | --- | --- | --- | --- |
| 49964550573 (`7d441f8`, Intel Xeon 6975P-C, 4 cores) | **32.04** / 49.51 / 79.57 (max 129.87, 356 frames) | 8.05 / 15.87 / 35.39 | 19.75 / 33.54 / 49.2 | 6.84 | 2 of 40 tiles |
| 49971219716 (`b0c925c`, AMD EPYC 7763, 4 cores) | **25.41** / **58.63** / 91.97 (max 169.02, 323 frames) | 8.69 / 17.99 / 37.04 | 15.16 / 41.69 / 60.37 | 7.60 (tile diff and textures 0.94) | 2 (3 of 40 tiles changed) |

Input latency at scale 2:

| Run | First max (≤ 100) | First: own median, rest p95 | Steady median (≤ 33) | Steady: own, rest |
| --- | --- | --- | --- | --- |
| 49964550573 (`7d441f8`) | 88.08 | 12.08, 77.83 | 18.15 | 6.83, 11.37 |
| 49971219716 (`b0c925c`) | **107.98** | 13.40, 97.44 | 28.66 (p95 85.07) | 8.47, 19.74 |

Scale 1, both runs passing: the frame was 9.44 / 15.49 / 54.99 (own 2.39, GSK 6.88) on `7d441f8` and 11.86 / 19.48 / 93.55 (own 3.08, GSK 8.68) on `b0c925c`.

**What the merge changed on the GTK path: nothing in the timed code.** `git diff 7d441f8 b0c925c` outside docs and scripts touches three files:
- `demo/src/doc.rs`: the M10 overdraw cut in the 100-page document. The GTK smoke times the Chart card (pen strokes, wheel and Ctrl+wheel zoom, word clicks) and never opens the Document card.
- `demo/src/perf_check.rs`: M10 departure 15 and the CPU line, in the M10 suite.
- `skia/src/gl.rs`: the Ganesh path. The GTK host draws with the CPU raster.

The GTK parity rows give the same 40 ops on both revisions.

**What rose, as far as the data shows:**
- **Own time.** Stavro's own work rose slightly, by 8% at the median (8.05 → 8.69) and 13% at p95 (15.87 → 17.99).
- **GTK and GSK time.** GTK/GSK fell at the median (19.75 → 15.16) but rose in the tail: p95 33.54 → 41.69, p99 49.2 → 60.37. The frame p95 miss and the first-input miss are mostly in the GTK/GSK share: on first input, own time went 12.08 → 13.40 at the median and the rest went 77.83 → 97.44 at p95.
- **Warm create.** It rose mostly in GTK present, layout and GSK (95.3 → 117.91) and in the GTK window and widgets (10.51 → 24.59). Area construction rose 14.84 → 18.28.

**Runner evidence.** The two runs drew different CPUs: an Intel Xeon 6975P-C before, an AMD EPYC 7763 now, both with 4 logical cores. On the 7763, code paths the merge did not change were also slower:
- the Linux core's warm create median: 20.65 ms, against 14.53 on `7d441f8` and 12.2 on `6fb69d6`;
- its cold create: 33.66 ms, against 25.16 on `7d441f8`;
- the GTK frame at scale 1: median 11.86 against 9.44, with own work 3.08 against 2.39;
- the unjudged empty-cache GTK create: 2022.1 ms against 1518.

The EPYC 7763 is the SKU behind both web GL misses in the table above. The data are consistent with a slower runner. They do not prove it: the two runs differ in both the CPU and the merged code, and no run of `b0c925c` on a Xeon 6975P-C exists. No job was rerun to get one, because a measured number is never rerun for a pass.

**This was an honest FAIL, and the cause did not change it.** The budgets and their definitions are unchanged. The next section is how it was fixed.

**The Cairo renderer is not a reliable fix.** The unjudged Cairo-renderer smoke (departure 23) measured these scale-2 frame medians: 17.9, 25.0 and 27.6 ms in runs 49961775940, 49964135659 and 49964550573, and 31.79 ms on `b0c925c` (p95 49.36, p99 86.95). Its steady latency was 32.9 and 35.2 ms in the two runs before, and **40.77 ms** on `b0c925c`, against a budget of 33. At scale 1 it measured 8.88 / 14.74 / 21.00 ms.

**`tile_seams`** compares a tiled presentation with a single texture. It finds 0 differing pixels at scales 1, 1.25, 1.5 and 2. Live resources, M0 parity, the 68-node accessibility tree and idle pass at both scales.

### GTK at scale 2: the fix (`d3b6739`, `1397b46`, `6c9052d`)

Three commits, measured with the same budgets and definitions. GSK keeps GTK's default GL renderer (`GskGLRenderer` on llvmpipe); the renderer was not changed. A profile of the CI-like build showed GSK's time going mostly to fragment shading, which on llvmpipe is CPU time per pixel drawn, and Stavro's own time mostly to one slow readback.

1. **The solid-CSD frame without window-sized shadows** (`d3b6739`, departure 30). On an X server without a compositor (the CI's Xvfb) a window with a header bar gets GTK's `window.solid-csd` style. Its 4 px frame ring is two inset box shadows, and GSK draws each as a quad over the whole window, so every frame shaded each damaged pixel under the opaque area twice more. With GTK's built-in light theme, a focused normal window now gets the same ring from the window's outline and the content box's border. Pixels and layout are unchanged on a rendered window. Other themes, the dark and high-contrast variants, backdrop, maximized, tiled and fullscreen windows keep the theme's rules.
2. **Frame time starts at before-paint** (`d3b6739`, departure 31). The area's update, layout and paint handlers ran after GDK's own. A plain redraw (no tick) therefore started its frame after GSK had already rendered and swapped, and counted almost nothing. The frame now starts at the clock's before-paint, ahead of every phase. This makes the row **stricter**: it now counts GSK work it used to miss. That is part of why `d3b6739` measured a higher median (29.38) than `b0c925c` (25.41) on the same CPU.
3. **No window fill under the area** (`1397b46`, departure 30). Under the same conditions as item 1, the window's own background is `none`. The header bar, the toolbar and the opaque area cover every pixel, and a rendered window has alpha 255 at every pixel.
4. **Premultiplied readback** (`1397b46`, departure 32). The area renders into Skia's N32 raster, which is premultiplied. Reading it back as unpremultiplied RGBA costs about 3× a premultiplied read (9.2 against 3.3 ms for 1980 × 1240 px in a local microbenchmark). Every pixel of the area's frame is opaque, so the bytes are identical. `frames_are_opaque_so_premultiplied_bytes_are_unpremultiplied` (`demo/src/area.rs`) checks this at the default frame and through a Board animation. The engine render median fell from 7.60 to 2.31 and 1.64 ms.
5. **Warm create** (`1397b46` split, `6c9052d`, departure 33). The smoke now splits warm create's rest into three parts: present after realize, the wait for the first clock frame, and clock frame to after-paint minus render. A host-side profile found per-window costs that need not be per window. They are now done once:
   - **SMuFL and photo, once per thread.** Each chart parsed the bundled Bravura SMuFL metadata, decoded the lake photo and built its mask. `demo/src/chart.rs` now does this once per thread. Custom metadata is still parsed per call.
   - **The primary menu's popover, on first open.** It was built at `set_menu_model`. It is now built through a create-popup function. The smoke checks that the menu opens and holds every command.

   What remains is mostly GSK's first frame for a new window and GL context, including llvmpipe compiling for that context. This is GTK and Mesa behaviour.

Scale 2, every run since the failure (frame and latency in ms, median / p95 / p99):

| Run (revision, runner CPU) | Frame | GTK and GSK / own (median) | Engine render median | First-input max (≤ 100) | Steady median (≤ 33) | Warm create median / p95 (≤ 150 / 250) | Result |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 49971219716 (`b0c925c`, AMD EPYC 7763) | **25.41** / **58.63** / 91.97 | 15.16 / 8.69 | 7.60 | **107.98** | 28.66 | **184.21** / 193.29 | FAIL |
| 50112336302 (`6be8a0a`, main, Intel Xeon Platinum 8573C) | **29.95** / **51.71** / 85.14 | 20.07 / 7.55 | not read | pass | pass | **158.02** / 166.75 | FAIL |
| 50153204494 (`d3b6739`, AMD EPYC 7763) | **29.38** / 43.44 / 86.2 | 20.40 / 8.87 | 7.76 | pass | pass | **168.0** / 177.9 | FAIL |
| 50160720070 (`1397b46`, Intel Xeon 6975P-C) | 15.92 / 28.59 / 53.70 (max 113.35, 490 frames) | 12.52 / 3.40 | 2.31 | 43.23 | 17.72 (p95 30.82) | 124.08 / 130.23 | pass |
| **50164047058** (**`6c9052d`**, AMD EPYC 9V45) | 16.71 / 26.36 / 47.05 (max 115.78, 489 frames) | 13.96 / 2.56 | 1.64 | 50.51 | 17.51 (p95 36.35) | 95.26 / 106.85 | **pass** |

"pass" without a figure means the row passed and its value was not copied from the log.

Scale 1 on `6c9052d`, all passing:
- frame 4.06 / 8.61 / 47.20, first-input max 27.27, steady 15.45;
- warm create 69.27 / 72.93;
- first create on a filled cache 185.3.

The unjudged empty-cache first create was 936.3 ms (2022.1 on `b0c925c`). Dispose, live counts, memory growth (0.0 MB), idle (0 renders, 0 paints, 68 access nodes), `tile_seams`, parity and every functional row pass at both scales.

**Runner caveat.** The fixed code has not run on an AMD EPYC 7763, the CPU of the `b0c925c` failure. On the two passing runs, the margins to each budget were:

| Row | Margin |
| --- | --- |
| frame median | 8.3–9.1 ms |
| frame p95 | 21–24 ms |
| first-input max | about 50 ms |
| warm create median | 26–55 ms |

In earlier runs, a change of CPU moved the same code by up to about 30%. A 7763 is therefore expected to pass, but this has not been measured. A measured run is never rerun for a pass.

**Later runs, 2026-12-26: one miss.** Run 51981085117 (`56477f9`, Intel Xeon Platinum 8573C) failed the scale-2 warm create: median **153.2 ms** against 150 (p95 157.2 against 250). That made the M0 workflow fail. The run was not rerun, and the budget, the condition and the calculation are unchanged. The commit changes only documentation.

*Measured.* The 61 M0 runs from `6c9052d` to `56477f9` that have the report (17 to 26 December), by CPU. This is the only one of them over 150 ms. All use the same runner image, Mesa (25.2.8) and GTK (4.14.5) where the log could be read (60 of 63 runs in that period).

| Runner CPU | Runs | Warm median: lowest / middle / highest | p95 range | Over 150 |
| --- | --- | --- | --- | --- |
| AMD EPYC 9V45 | 8 | 93.1 / 97.7 / 109.8 | 99.5–120.1 | 0 |
| Intel Xeon 6975P-C | 14 | 99.3 / 108.0 / 112.5 | 102.0–120.1 | 0 |
| AMD EPYC 9V74 | 12 | 110.5 / 115.3 / 142.2 | 113.5–155.3 | 0 |
| Intel Xeon 6973P-C | 5 | 112.5 / 117.5 / 122.3 | 124.0–136.3 | 0 |
| AMD EPYC 7763 | 13 | 132.8 / 135.7 / 143.5 | 138.5–157.6 | 0 |
| Intel Xeon Platinum 8573C | 9 | 137.7 / 143.4 / 153.2 | 145.1–157.2 | **1** |

The runs since `800e8c6` (all branches, newest first; "Result" is this row only):

| Run | Revision | Runner CPU | Warm median / p95 | Result |
| --- | --- | --- | --- | --- |
| 51981085117 | `56477f9` | Intel Xeon Platinum 8573C | **153.2** / 157.2 | **FAIL** |
| 51978777137 | `936ce88` | AMD EPYC 9V74 | 114.1 / 125.5 | pass |
| 51970907255 | `cdf27dc` | AMD EPYC 9V45 | 105.9 / 115.2 | pass |
| 51969393448 | `7a993c2` | Intel Xeon Platinum 8573C | 139.6 / 146.1 | pass |
| 51968636577 | `9f27c0e` | AMD EPYC 7763 | 143.5 / 157.6 | pass |
| 51967064258 | `3887445` | AMD EPYC 9V74 | 121.3 / 132.1 | pass |
| 51966751070 | `1830b55` | AMD EPYC 9V74 | 125.7 / 137.1 | pass |
| 51965403102 | `9f27c0e` | Intel Xeon Platinum 8573C | 142.4 / 146.4 | pass |
| 51965367697 | `be9f81b` | Intel Xeon Platinum 8573C | 146.8 / 151.2 | pass |
| 51964210010 | `9be134e` | AMD EPYC 9V45 | 107.5 / 120.1 | pass |
| 51962166792 | `7d41fc7` | AMD EPYC 9V74 | 142.2 / 155.3 | pass |
| 51961251790 | `5546602` | Intel Xeon 6975P-C | 99.3 / 102.0 | pass |
| 51959889203 | `9b1ff89` | Intel Xeon 6975P-C | 110.5 / 114.0 | pass |
| 51957501849 | `be9f81b` | Intel Xeon Platinum 8573C | 143.4 / 148.5 | pass |
| 51957385082 | `9514464` | Intel Xeon 6973P-C | 117.5 / 124.0 | pass |
| 51957340766 | `456f8f3` | AMD EPYC 7763 | 135.6 / 146.4 | pass |
| 51956896661 | `e06d873` | AMD EPYC 7763 | 140.3 / 151.4 | pass |
| 51955326784 | `dbf46e9` | AMD EPYC 7763 | 138.2 / 150.8 | pass |
| 51795928331 | `800e8c6` | Intel Xeon 6975P-C | 108.0 / 112.1 | pass |

- **It follows the CPU.** The CPU model accounts for 87% of the variance of the median.
- **The same code varies on the same CPU.** `9f27c0e` and `56477f9` differ only in documentation and the Windows test scripts. On the 8573C they gave 142.4 and 153.2.
- **No rise at the driver reset check** (`9514464`, merged in `9f27c0e`). Within each CPU, runs with it differ from runs without it by −0.1 ms (permutation test, p = 0.97). The GTK host does not use that code.
- **A small rise after `800e8c6`, not tied to a commit.** Within each CPU, the 18 later runs are 3.9 ms slower (p = 0.04). All are from 26 December and sit on three separate branches. One of them (`dbf46e9` to `be9f81b`) changes only licence metadata, yet its two runs on the 7763 (138.2 and 140.3) are also above the earlier middle there (134.6). A search over every split by date finds nothing significant (p = 0.14).

*Inferred.* The miss is the slowest runner CPU plus normal variation between runs, not a change in the code. On the 8573C the usual margin is about 7 ms, so the row can miss again there. The small rise on 26 December is probably the runners of that day, but that is not proven.

The 7763 has now been measured for this row: 13 runs, all passing.

## Pass criteria

| Condition | Windows | macOS | Linux | Web GL | Web CPU | iPad (extra) | Evidence |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Native menus | pass: muda menu bar and context menu; 28 of 37 menu rows run through the menu handler (the 9 others are disabled in that state), radio rows checked after; View > Zoom In by real F10, arrows and Enter; Pen > Highlighter; context menu > Zoom Out | pass: File, Edit, View, Navigate, Pen and Window menus hold all 33 catalog commands with the catalog's key equivalents; enabled and check state follow the engine after a new window and after a stroke; a menu item mid-stroke keeps the stroke | pass: the primary menu holds every catalog command and opens; every action runs like its command | n/a (a web page has no native menu bar; the toolbar carries the commands) | n/a | n/a (no menu bar on iPad) | WS, G, M, W |
| Toolbars | **n/a**: with native menus on (the default) the Windows window has a menu bar and no toolbar (see Gaps) | pass: `NSToolbar` with at least 9 controls, none taking first responder; tool segment, colour and width popups, zoom readout follow the engine; a popup and zoom button mid-stroke keep the stroke; undo and redo buttons | pass: header bar and pen toolbar controls present and named; undo and redo buttons follow the engine; pen strokes while switching tool from the toolbar | pass: role `toolbar`, radio groups, checkboxes, selects, a zoom `output`, 0 unnamed; zoom output, colour and undo state follow the engine | pass (same) | built in CI (Previous, card menu, Next, zoom %), not run: **pending** | WS, G, A, M, W |
| Focus and shortcuts reach the focused component | pass: keys only while the area has focus; a real key sent to a decoy window in another process does not reach the area; real `=` and `p` do; blur cancels the open stroke; Ctrl+N and Ctrl+W | pass: a plain shortcut runs with the chart first responder and not without it; ⌘] moves Chart → Gallery; the open print preview keeps its plain keys; typing and ⌘Z in the text card; the chart keeps first responder through toolbar use; ⌘N/⌘W open and close windows | pass: focus routing keys, text focus withdraws the accelerators the area takes, focus-out cancels a drag | pass: Tab walks 16 stops to the area; `+` on the focused area zooms, on a toolbar button it does not; arrows move in the tool group; Enter presses; keys go to the area in input order (the M8 one-tick lag is closed) | pass (same) | pending (hands-on) | I `focus_routing` (17 rows on every target), WS, G, M, W |
| Accessibility | pass: AccessKit tree of 70 nodes, 1 document, 3 headings, 45 word buttons; a word's UIA Toggle selects it; bounds follow zoom (64.5 → 71.0 px); MSAA exposes the menu bar and the F10 drop-down by name. **Gap:** no UIA `MenuBar`, and the drop-down is an unnamed UIA `Pane` | pass: 68 NSAccessibility nodes (roles Document, Group, Heading, StaticText, Button, Figure, TextInput); pressing "Morning" selects it; the staff image has its description; the text area gives its value (100 characters) and selected range; rewrap from 6 to 7 lines leaves no word outside its line; zoom increment and decrement; focus and layout notifications, none while animating | pass: AT-SPI walk of 132 nodes (68 in the area): window, header bar and pen toolbar controls, dropdowns and every button named, headings, 6 lyric lines, 45 clickable words with bounds, 2 text inputs, clicking a word changes its state | pass: ARIA snapshot with headings, paragraphs, 45 word buttons and the text card's two textboxes with values; a click in the mirror reaches the engine; axe-core finds 0 serious or critical violations (2 moderate: `landmark-one-main`, `region`; 37 passes) | pass (same) | built, not run: **pending** (VoiceOver) | I `access` (45 words, headings 1 and 2, 6 lyric lines), WS, A, M, W |
| Display scale change and resize | pass: scale 1.25 and 2 and back, and resize and back, equal a fresh area; the area gets the client size | pass: backing scale 1, 1.25, 2 and back give identical pixels to a fresh area (900, 1125, 1800 px wide); 4 resizes (9.69–28.81 ms) match the view's real size (departure 27) | pass: resize and back, and a scale change and back, give ops identical to a fresh area, at both scales | pass: DPR 2, 1.25 and 1 mid-session keep the logical layout (1100 × 703) with the backing store at 2200 × 1407, 1375 × 879 and 1100 × 704 | pass (same) | pending | I `display_change` (3 rows, ops and pixels identical), WS, G, M, W |
| Create and dispose, live counts back to baseline | pass | pass | pass on `6c9052d`: scale 2 warm create median 95.26 (p95 106.85, first create 214.6); scale 1 passes (first create judged on a filled Mesa cache, departure 22). **FAIL** on `b0c925c` at 184.21 | pass | pass | n/a (one area per window, not cycled) | tables above |
| Frame time | pass | pass | pass on `6c9052d`: scale 2 at 16.71 / 26.36 / 47.05; scale 1 passes. **FAIL** on `b0c925c` at 25.41 / 58.63 | pass on `3d43d8f` (2.9 / 7.5 / 9.7) | pass on `3d43d8f` (20.9 / 36.6 / 157.6) | pending | tables above |
| Input latency (first and steady) | pass | pass | pass on `6c9052d`: scale 2 first-input max 50.51, steady 17.51; scale 1 passes. **FAIL** on `b0c925c` at 107.98, and at scale 1 on `2b6aca3` at 133.51 (cause not known) | pass | pass | pending | tables above |
| Memory growth | pass (core +7.47 MB, close to 8) | pass (2.49 MB, M10 departure 15) | pass | pass | pass | n/a | tables above |
| 0 idle frames in 2 s | pass | pass | pass | pass | pass | n/a | tables above |
| M0 visual and draw-op parity through the area | pass: area ops identical to the M0 chart path at zoom 100 % (250 ops) and 125 % (39 ops) × scale 1, 1.25 and 2 | pass: core parity (18 rows) and 13 FFI ops-parity cases, each over the 20-op floor | pass: identical at every zoom and scale (40 ops at print width) | pass: section 14 suite parity (18 rows); M0 web parity unchanged at max difference 0 | pass (same) | n/a | I `parity` (18 rows on every target), WS, G, M |
| Commands: every command runs; command and shortcut give identical state and ops | pass: 33 catalog commands, 39 rows (alternates included), every shortcut equal to its menu command | pass: 33 commands (30 handled, undo, redo and clear correctly disabled with nothing to undo); 28 shortcut pairs equal | pass | pass | pass | n/a | I `commands`, WS `commands`, G `commands_equal_shortcuts` |
| Gestures | pass: a pinch with Control (150 %), Control mid-stroke and focus loss mid-drag | pass (CI); trackpad **pending** | pass | pass | pass | pending (touch and Pencil) | I `gestures` |
| The complete M0–M11 regression | pass: `--regression-check` (10 suites) and every M0–M10 step of the job | pass: `--regression-check` (10 suites) and every M0–M10 step, including the app's M10 perf | pass: `--regression-check` (10 suites) and every M0–M10 step | pass: sections 1–14 | pass: sections 1–14 | the iPad builds (simulator and device) | R, the same CI jobs |
| CI publishes the comparison files | pass | pass | pass | pass | pass | n/a | `m11-comparison-<platform>-<sha>-r<attempt>` |

## Hands-on rows (pending, Devon's devices)

The screen-reader and input-method steps are in [SCREEN-READERS.md](SCREEN-READERS.md).

| Item | Device | Budget used | Status |
| --- | --- | --- | --- |
| Touch and Pencil on the area, and the new toolbar (Previous, card menu, Next, zoom %) | iPad | macOS row | **pending** (the iPad app is built in CI but not run) |
| VoiceOver on the area: headings, lyric lines, word buttons, the text blocks, menus and toolbar | Devon's Mac and iPad | the macOS and iPad accessibility rows | **pending** |
| Trackpad pinch and scroll on the area | Devon's Mac | macOS row | **pending** |
| A real Retina display, and moving a window between displays of different scale | Devon's Mac | macOS display-change row | **pending** (CI changes the backing scale in-process) |
| The web page on WebGL 2 with a real GPU and display | any browser with a GPU | Web GL row | **pass** (`?device-check`: create, close and heap growth; not judged by eye or by hand). 2026-12-26, RTX A2000, Chrome for Testing 159, `800e8c6` ([DEVICE-RESULTS.md](DEVICE-RESULTS.md#browser-on-the-same-pc-2026-12-26)) |
| The Windows window on Devon's PC: a real pen, and a live DPI change (moving between monitors or changing the scale setting) | Devon's PC | Windows row | **pending** (CI changes the scale in-process) |
| Narrator and NVDA: F10 menus, the context menu, word buttons, Ctrl+N | Devon's PC | Windows accessibility row | **pending** (see the UIA gap) |
| Orca on the GTK app | a Linux desktop | Linux accessibility row | **pending** |
| A real HiDPI Linux display | a Linux desktop | Linux display-change row | **pending** |
| True first launch of the GTK app on a real GPU (first create on an empty shader cache) | a Linux desktop | Linux first-create row | **pending** |
| The Linux desktop on a real GPU (scale-2 frame time) | a Linux desktop with a GPU at scale 2 | Linux frame-time row | **pending** |

## Departures

Numbering continues from [M10-ACCEPTANCE.md](M10-ACCEPTANCE.md).

15. **The Windows host is winit with softbuffer, native menus through muda and UI Automation through AccessKit, not WinUI 3.** The roadmap row names WinUI. The demo's winit window already hosts every earlier milestone, and AccessKit gives it a UIA provider without XAML. muda's Win32 menu attachment is an `unsafe fn`, and Devon approved confined first-party `unsafe` for it:
    - It lives in one crate, `edge/win-menu`, with `#![deny(unsafe_code)]` at its top (line 15) and a single `#[allow(unsafe_code)]` (line 20).
    - It makes three muda calls, each with a SAFETY comment: `init_for_hwnd`, `show_context_menu_for_hwnd` and `remove_for_hwnd`.
    - The portable crates keep `#![forbid(unsafe_code)]`.

    The feature `native-menu` is on by default (`demo/Cargo.toml`: `default = ["window", "native-menu"]`). Built without it, the window shows the drawn tool strip instead, and CI runs clippy on that build too.
16. **Windows lifecycle cycles run one per event-loop turn.** Windows frees a destroyed window's resources only while its messages are pumped. With all 50 cycles inside one winit callback, CI run 49945610628 measured 144 MB of growth. The shell now opens each area in one turn and closes it in the next, and drains 20 turns before the final reading.
17. **Windows word buttons are UIA toggle buttons.** AccessKit gives a stateful button no Invoke pattern, so a word is a toggle button (pressed means selected), and UIA activates it with Toggle, which is a click on the area.
18. **The Windows menu tests use real keys, judged against the `HMENU`.** The window's UIA tree has no menu bar (0 `MenuBar` elements), so `scripts/windows-uia.ps1` opens menus with real F10, arrow and Enter keys and the right mouse button. It judges the result in the area and in the menu's check state. What a screen reader gets is judged through MSAA (`OBJID_MENU` and the `MENUPOPUP`). The UIA view, an unnamed `Pane` for the drop-down, is recorded as a gap, not judged. The UIA check that judged it failed and was replaced (see the 0ab4ba7 note above). Since 2026-12-26 the script also judges the focus events that a native COM client gets for the rows of the open menus, in CI run 51978777137 (commit 936ce88). The `Pane` is only the .NET client's view.
19. **The UIA decoy window runs in its own process, with a 5-minute watchdog.** The decoy proves that a key sent while another window has focus does not reach the area. Owned by the script's thread, it deadlocked `SendKeys.SendWait`.
20. **The web's judged heap-growth row is the budget as written.** It is the end of the loop minus the end of the 5-cycle warm-up. The growth after cycle 10 is printed beside it as a diagnostic, never as a replacement (2281a8e).
21. **The bundled fonts are loaded once per thread.** `bundled::book()` (`skia/src/fonts.rs`) keeps one book per thread and returns clones that share the typefaces. `bundled::load()` still gives an unshared copy. This is the fix for the web growth above; the cause is Skia's HarfBuzz face cache. The Apple FFI runs one engine thread per window, so it loads one book per window. Its growth row is judged and passes.
22. **The Linux GTK first create is judged on a Mesa shader cache filled by a prior launch** (`first_create_mesa_cache_populated_by_prior_launch`, approved by Devon). It is not called "cold".
    - **Measured.** 312.9 ms at scale 1 and 358.5 ms at scale 2 on `b0c925c`, against 500: pass. They were 221.7 and 265.0 ms on `7d441f8`, on a different runner CPU.
    - **Empty cache.** Reported beside it as "FAIL on fresh llvmpipe cache". It measured 2022.1 ms on `b0c925c`: area realized at 768 ms, first render at 797–803, after-paint at 2022. On `7d441f8` it was 1518 ms: area realized at 830, render at 854–859, after-paint at 1518. Constructing the area and its first render take under 70 ms; the rest is mostly GSK compiling shaders on llvmpipe.
    - **Cache rules.** Each run gets a fresh `MESA_SHADER_CACHE_DIR`, wiped first. A separate earlier `--first-create-only` process fills it, and the judged smokes then run in new processes.
    - **Hands-on.** A true first launch on a real GPU is a pending row.
23. **An unjudged Cairo-renderer GTK smoke runs beside the judged default** (988eea8). GTK's default GL renderer is the judged path. The Cairo run (`--unjudged`, `pass_if_judged` and no `pass`) is there to separate GSK's GL cost on llvmpipe from Stavro's own work.
24. **The FFI parity check has a non-vacuity floor of 20 flattened ops** (ec2b5c9). The macOS app's parity rows compare the engine's flattened ops with the core's. Glyph runs batch, so a page can be few ops, and the floor keeps an empty comparison from passing.
25. **Immediate viewport steps report their completion at the request** (`Viewport::take_unreported`, dd58056). An immediate step asks for no frame, so a host that only delivers requested frames missed its completion (39 of 40). Hosts now collect it at the request.
26. **Keys in the open M9 print preview belong to the preview** (e72164c). The preview takes its plain keys (+, −, 0, A, arrows, Escape) and `takes_shortcut` agrees, so hosts withdraw their accelerators. Ctrl/Cmd+P, `[`, `]` and Tab stay the host's. This changes M9 behaviour: before, plain `p` reached the pen behind the modal preview.
27. **macOS shortcuts and checks.** The AppKit app needs a few platform choices the shared criteria do not settle:
    - **Shortcuts.** Print is ⌥⌘P and Export PDF is ⇧⌘E, because ⌘P is the catalog's print preview. ⌘N and ⌘W open and close a window, each with its own engine.
    - **Resize.** The CI screen caps the window height at 632 points, so the resize check compares the engine's size with the view's real size, not with the size asked for (f597c48).
    - **Frame time** ends when the frame is set on the layer.
    - **Release check.** The multi-window check drains the autorelease pool before counting views and controllers.
28. **Text accessibility differs per host.** Each host exposes the rich-text blocks as text inputs through its own API:

    | Host | What the text input carries |
    | --- | --- |
    | macOS | `AXTextArea` with its value and selected range |
    | GTK | `GtkAccessibleText` with the caret and selection |
    | Windows | the value only (AccessKit `MultilineTextInput`, no `TextPattern` selection) |
    | Web | a textbox with the caret and selection named in its `aria-description` |
    | iPad | the value only |

    This is listed in [KNOWN-GAPS.md](KNOWN-GAPS.md).

29. **Linux GTK memory is sampled after the host's own window has drawn.** GTK 4.14's per-display GL driver is shared by every window. It frees a closed window's textures only after another renderer draws 2 more frames.
    - **Rule.** Before each of the two samples (end of the warm-up, end of the loop), the host's own open window presents 3 frames, then the check waits 100 ms. If that flush fails, the check fails.
    - **Unchanged.** The budget (≤ 8 MB) and its definition (end of the loop minus end of the warm-up, RSS).
    - **Evidence.** Under the old sampling the same loop measured +9.38 MB (run 49961775940) and −9.39 MB (run 49952273666). The per-cycle RSS trace shows one 9.37 MB step after cycle 0, then flat: one window's buffer was live at one sample and not the other. It was not a leak. Now: 0.0 MB at both scales.

30. **The GTK window's solid-CSD frame is drawn without window-sized shadows, and without a window fill under the area** (`d3b6739`, `1397b46`). Both apply to `window.solid-csd` (no compositor) with GTK's built-in light theme and a normal, focused window. The ring comes from the window's outline and the content box's border, and the window background is `none` because its children cover it. Other themes, the dark and high-contrast variants, backdrop, maximized, tiled and fullscreen windows keep the theme's rules (`gtk/src/window.rs`, `SOLID_CSD_CSS`). The look is unchanged. On a software GL, fragment shading is most of GSK's time, and these two cut it. Without that fill GTK declares no opaque region for the surface, and GSK then clears all the damage before each frame, so the host declares the drawing area's own rectangle (`declare_opaque`).
31. **GTK frame time starts at the frame clock's before-paint** (`d3b6739`). It started at the first of update, layout or paint that the area saw. Those handlers ran after GDK's own, so a plain redraw counted almost nothing. The new start is earlier, so the row is stricter, not looser.
32. **The area's frame is read back premultiplied** (`1397b46`, `RasterSurface::read_premul_rgba_into`). The frame is opaque, so the bytes equal the unpremultiplied ones; a test checks it. The GTK host uploads them as premultiplied textures, as before.
33. **Bundled chart assets are made once per thread, and the GTK primary menu's popover is built on first open** (`6c9052d`). The bundled Bravura metadata parse, the lake photo and its mask are cached per thread (`demo/src/chart.rs`). The menu button gets a create-popup function instead of a model at build. The smoke judges that the menu opens and holds every command.
34. **WebGL compiles the cards' shader programs in idle ticks** (`web/src/warm.rs`, `Loop::warm_up` in `web/src/web.rs`). Skia compiles a program inside the first frame that needs it, once per WebGL context. After the first frame the web host now draws a scratch chart's cards, one slice per idle tick, and the area's own view over each slice in the same callback, so the canvas never shows it. The slices are each card at rest in two halves, then each card cut by the bottom and the top edge of the view, off the pixel grid, because Skia uses other programs there. Each slice waits on a fence until the GPU has finished the one before. The user's chart is never touched. A slice is not a page frame and is not in the frame percentiles; its time is recorded apart. Section 14 checks that the canvas is unchanged and that the first ease past the cards links at most 5 programs. No budget changed. The CPU renderer does no warm-up.

## Gaps

These are recorded in [KNOWN-GAPS.md](KNOWN-GAPS.md):
- **Windows UIA menus.** The window's UIA tree has 0 `MenuBar` elements, and UIA sees the F10 drop-down as an unnamed `Pane` (class `#32768`).
  - **Why.** AccessKit answers `WM_GETOBJECT` for the UIA root and `OBJID_CLIENT`. `OBJID_MENU` falls through to `DefWindowProc`, so MSAA exposes the menu bar and the drop-down rows by name (judged).
  - **Effect.** NVDA, which reads MSAA menus, is likely fine. Narrator may announce an unnamed pane.
  - **Correction, 2026-12-26.** The window's tree has had a menu bar since commit 846c61e. The unnamed `Pane` is only what .NET clients see: a native COM client in its own process gets a named MenuItem for each highlighted row (CI run 51978777137, commit 936ce88). A UIA provider for the open menus was built, measured and dropped (last at commit cdf27dc). Narrator and NVDA by hand are pending ([KNOWN-GAPS.md](KNOWN-GAPS.md)).
  - **Fix.** There is no cheap safe one. The judged UIA-menu check failed (run 49957331633) and was replaced by the MSAA checks; the gap stays open.
- **The F10 control of the UIA script failed once.** M0 run 52005520572 (`34de05a`, a documentation commit), step "M11 native shell (shell smoke, UI Automation, integration and regression checks)": the check "control, plain menu: its rows raise the same events, and they are judged wrong for another menu" failed with "F10 did not enter menu mode". The script allows 3 s for that.
  - **How often.** The message is in 1 of the 80 Windows UIA reports that were read. The control itself is newer, and 13 of the 80 runs have it.
  - **In the same run** the later check that opens View > Zoom In with F10 passed. The report does not say where the first F10 went.
  - **Cause not known.** A later passing run does not explain it, and nothing was changed to avoid it.
- **Windows has no toolbar with native menus on.** The drawn strip appears only in a build without them. Every toolbar command is in the menus.
- **Fonts and the HarfBuzz face cache.** Skia keeps up to 100 HarfBuzz faces alive past `purge_all_caches`, so hosts must share the `FontBook` (now one per thread). The Apple FFI loads one book per window, which passes its growth row.
- **GTK under llvmpipe.** On `b0c925c` (AMD EPYC 7763) the GTK host at `GDK_SCALE=2` missed four figures. It passes on `6c9052d` (AMD EPYC 9V45): frame 16.71 / 26.36, first-input max 50.51, warm create 95.26. GTK and GSK are still most of the frame (13.96 ms of the median). The fix has not run on a 7763. A real GPU is pending.
- **Web GL frame p99 failed twice on shader compiles; fixed, and passing in the one CI run since.** Web runs 50153204674 (`d3b6739`) and 51321169047 (`c461296`), both on commits that changed no web code, failed the GL area's frame p99 at 129.6 and 134.4 ms (≤ 100). An earlier version of this gap put it down to the runner. The cause is in the web host: the first ease to the cards below the page compiled 10 to 20 or more shader programs, most of them inside one frame. With 111 to 119 frames the p99 is the second-slowest frame, so that one frame decides it. The table below gives every run. Departure 34 is the fix. Two costs remain:
  - The compile work has moved, not gone. It runs in idle ticks after the first frame, is not counted as page frames, and has no budget. The page records it (`metrics().warmUpMs`) and section 14 prints it: 24 slices, the longest 80 to 95 ms on the page on this SwiftShader box (load average about 17), and 73.1 ms in web run 51353420860.
  - Input that arrives in that window waits for the slice in progress. With SwiftShader the GPU process took up to about 0.5 s to finish the heaviest slice, measured on that loaded box with an earlier 12-slice version.

  | Web run | Commit | GL area median / p95 / p99 (max), frames | Runner CPU | p99 |
  | --- | --- | --- | --- | --- |
  | 49966130707 | `a17b278` | 3 / 10.2 / 74 (153.9), 119 | AMD EPYC 7763 | pass |
  | 49971219718 | `b0c925c` | 3.5 / 8.4 / 87.7 (163.9), 118 | AMD EPYC 9V74 | pass |
  | 50050182573 | `9d7504b` | 3 / 7.7 / 69.6 (128.9), 117 | AMD EPYC 9V45 | pass |
  | 50098035147 | `9d7504b` | 2.8 / 7.8 / 92.2 (148.2), 117 | Intel Xeon 6975P-C | pass |
  | 50102536117 | `1a92265` | 2.8 / 10.2 / 81.2 (142.3), 116 | Intel Xeon 6975P-C | pass |
  | 50112336454 | `6be8a0a` | 5 / 15.1 / 87.2 (205.6), 114 | AMD EPYC 7763 | pass |
  | 50151885562 | `008b7c2` | 3.8 / 9.8 / 95.2 (178.7), 114 | AMD EPYC 9V45 | pass |
  | 50153204674 | `d3b6739` | 5.1 / 15.1 / **129.6** (201.1), 111 | AMD EPYC 7763 | **FAIL** |
  | 50164047088 | `6c9052d` | 4.1 / 14.6 / 87.6 (180.6), 116 | AMD EPYC 9V74 | pass |
  | 50168330258 | `8f92b5f` | 4 / 12.8 / 99.2 (206.9), 114 | AMD EPYC 7763 | pass |
  | 50168507173 | `0c09c73` | 2.7 / 6.9 / 53.2 (145.8), 118 | AMD EPYC 9V45 | pass |
  | 51321169047 | `c461296` | 2.9 / 10.4 / **134.4** (189.2), 113 | Intel Xeon 6973P-C | **FAIL** |
  | 51353420860 | `3d43d8f` (with departure 34) | 2.9 / 7.5 / 9.7 (153.8), 122 | Intel Xeon 6975P-C | pass |

  Every run used the same runner image (ubuntu-24.04 20261129.29.1) and Chrome 159.0.8154.6. The CPU model does not separate the failures: the EPYC 7763 passed three times and failed once. In run 51353420860 the first ease past the cards linked 0 shader programs (55 had been linked before it). One passing run does not show how often the old failure would have recurred.

  Local runs on CT105 (software WebGL, not a judged runner): the old build's first ease past the cards linked 25 programs, the new build's 0 or 1. The full GL suite on the new build passed with the area at 2.4 / 4.9 / **6.9** ms (122 frames), and the M10 GL suite at 13.4 / 21.5 / 25.3. An earlier full run stopped at the M10 median, 19 ms (≤ 16), under heavy host load. Old and new builds run at the same moment had equal M10 medians in four pairs (22.4 and 22.1, 25.1 and 25.5, 26.1 and 26.2, 22.1 and 20.9), so the warm-up does not slow that suite.
- **Web GL on SwiftShader depends on the runner CPU.** The M10 GL median measured 11.6 to 16.7 ms across the combined-tree runs and failed twice on an AMD EPYC 7763.
- **Web page landmarks.** axe-core reports two moderate findings on the page around the area: `landmark-one-main` and `region`.
