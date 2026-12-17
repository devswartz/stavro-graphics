# M11 acceptance, per target

This file covers roadmap M11, "Native integration" ([ROADMAP.md](ROADMAP.md)). The budgets were committed before any measuring code existed ([M11-BUDGETS.md](M11-BUDGETS.md), commit 0b659a7) and were not changed afterwards. A milestone is complete only when **all four targets pass**.

**Result: M11 does not pass yet.** Windows, macOS and both web renderers pass every judged row they measure, but the web GL area's frame p95 and p99 are not measured by section 14 yet (below). Linux fails one row: the GTK host's frame median at `GDK_SCALE=2` on llvmpipe (32.0 ms against 25), an honest FAIL with its p95 and p99 within budget. Every other Linux row passes. The hands-on rows are pending.

**Revision under test:** `6fb69d6`, the combined M11 tree: the native application integration branch with the Windows shell (winit, native menus, AccessKit and the UIA test) and the web fix for the per-area heap growth merged in. The next commit fills in this file's results and changes no code.

**CI runs (this revision), all on hosted runners:**
- Desktop (Windows and Linux): run 49962749582, **failure**. Windows passed every step. Linux passed every M0–M10 step, the headless core's `--integration-check`, `--regression-check` and the AT-SPI walk. It failed only the judged GTK smoke, then on an empty Mesa shader cache: create at scale 1, and frame time and steady input latency at `GDK_SCALE=2`. Those GTK figures are superseded by run 49964550573 (next line).
- Web (WebGL 2 and CPU): run 49962749642, success. Parity sections 1–14 passed on both renderers. The M10 WebGL 2 frame median was 13.1 ms (budget 16).
- **Linux GTK rows: desktop run 49964550573 at `7d441f8`**, the GTK performance work, now merged into this tree. That run's only failing step is the judged GTK smoke at `GDK_SCALE=2`, on its frame median. Every Linux GTK figure in this file is from it; the GTK smoke figures of run 49962749582 are superseded.
- Apple (macOS demo and app, iPad build): run 49962749550, **success**: the macOS demo's M0–M10 steps, the core's `--integration-check` and `--regression-check`, the AppKit app's own `--integration-check` and the iPad simulator and device builds all passed. TestFlight was not dispatched.

**Web GL frame median (M10 budget 16 ms) in every combined-tree web run:**

| Run | Revision | M10 WebGL 2 frame median | Result |
| --- | --- | --- | --- |
| 49962749642 | 6fb69d6 | 13.1 ms | pass |

The same median missed on a branch run of the Windows shell before the combined tree: 16.7 ms in web run 49960194019 (f1672f2), a FAIL on that run. Across M10 and M11 runs the median has measured 13.1 to 16.7 ms on SwiftShader. That is a run-to-run spread of 3.6 ms, against a 16 ms budget. This is recorded, not waived: a run over 16 ms is a fail.

Earlier runs on the M11 code, and what changed after them:
- **Windows growth, f075c97.** Desktop run 49945610628 measured **144 MB** of RSS growth over the 50 Windows shell cycles (Linux 0). Every cycle ran inside one winit callback, so Windows never pumped the destroyed windows' messages, and their teardown (about one client-sized frame each) never ran. bf6a1c4 opens each area in one event-loop turn and closes it in the next (departure 16). Windows has measured between −2.82 and +4.27 MB since.
- **Windows UIA hang, bf6a1c4.** Desktop run 49947785324 hung for 30 minutes after the word check. `SendKeys.SendWait` waits for the foreground window to take the key, and the decoy form lived on the script's own thread, which did not pump messages. d7c7a0a moves the decoy into its own process, with a 5-minute watchdog and a timeout per step (departure 19).
- **Windows UIA menu check, 0ab4ba7.** Desktop run 49957331633 added a judged check: "screen reader: the F10 drop-down is a UIA Menu with named MenuItems". It **failed**: UIA sees the drop-down as an unnamed `Pane` (class `#32768`), and the window's UIA tree has no `MenuBar`. The check was replaced, not dropped silently. 2f330c9 judges what a screen reader gets through MSAA, the menu bar (`OBJID_MENU`) with every menu by name, and f1672f2 adds the F10 drop-down (`MENUPOPUP`) with its rows by name. The UIA gaps stay open, are recorded in the report's `screen_reader` block (`gap_uia_menu_bar`, `gap_uia_dropdown_items`), and are in [KNOWN-GAPS.md](KNOWN-GAPS.md). The UIA script has run 13 checks (590ee94, run 49956498796), then 14 (0ab4ba7 with the failing check; 18fc499, run 49958021068, with the MSAA menu bar instead), then **15** (f1672f2 and this revision). A sixteenth, "script ran to the end", is written only when the script throws.
- **Web heap growth.** The web host built a new `FontBook` for each area. Skia's HarfBuzz face cache (100 faces, not cleared by `purge_all_caches`) kept every closed area's fonts, so the wasm heap grew **17.56 MB** over the loop (87.56 → 105.12 MB), a FAIL. 6f74f29 loads the bundled fonts once per thread (departure 21). Section 14 now measures 0 MB on both renderers. 2281a8e keeps the judged row at the budget as written. The growth after cycle 10 is reported beside it as a diagnostic only (departure 20).
- **The GTK host under llvmpipe.** 3db662e, 988eea8 and 5c8273d measure frame time as M10 defines it and split each number into Stavro's own work and GTK/GSK. They upload frames premultiplied and run an unjudged Cairo-renderer smoke beside the judged default. On `6fb69d6` (run 49962749582) the GTK smoke failed cold create at scale 1 (980.8 ms, an empty Mesa shader cache), and frame median 27.14 and steady latency 36.45 ms at scale 2. The GTK performance work then:
  - presents the area in 256 px tiles and uploads only the changed tiles, or one texture when every tile changed (adaptive);
  - judges the first create on a Mesa shader cache filled by a prior launch (departure 22);
  - samples memory after the host's own window has drawn (departure 29).

  Before tiling (run 49952273666) the scale-2 frame was 37.1 / 50.4 / 127.8 ms. Tiling alone pushed the scale-2 warm create to 152.8–156.2 ms (FAIL); the adaptive one-texture policy brought it back. In run 49961775940 the scale-2 frame median was 26.3 ms; in the final run, 49964550573, it is 32.0 ms.

Cell values: **pass** (ran in CI on that target and met the budget), **FAIL** (ran and missed), **pending** (needs Devon's hardware), **n/a** (no such path), **not measured** (the check exists but does not compute that figure).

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
| Linux | GTK 4 application (`gtk/`) | `GtkHeaderBar` with the primary menu (`GMenu` from the catalog), a pen toolbar row | AT-SPI through GTK's accessible widgets | Skia CPU raster uploaded as GDK textures (256 px tiles, only the changed ones, or one texture when all changed), presented by GSK (GL renderer by default) |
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

All times in ms. Budgets in brackets.

### Create → first frame and dispose (50 measured cycles after 5 warm-up)

| Target | Cold | Warm median / p95 (max) | Dispose median / p95 (max) | Result |
| --- | --- | --- | --- | --- |
| Windows shell (WS) | 110.5 (≤ 500) | 47.5 / 50.2 (≤ 150 / 250; max 52.9) | 0.99 / 2.12 (≤ 20 / 50; max 2.45) | pass |
| Windows core (I) | 57.6 | 30.6 / 34.6 | 0.83 / 1.21 | pass |
| Linux GTK, scale 1 (G) | first create, Mesa cache filled by a prior launch: 221.7 (≤ 500; departure 22). Empty cache: **1518** (FAIL on a fresh llvmpipe cache, reported, not judged) | 113.4 / 122.7 (≤ 150 / 250; max 128.8) | 5.89 / 6.56 (≤ 20 / 50; max 6.57) | pass |
| Linux GTK, scale 2 (G) | first create, cache filled: 265.0 (≤ 500) | 140.1 / 154.0 (≤ 150 / 250; max 162.6) | 6.90 / 7.38 (≤ 20 / 50; max 7.50) | pass |
| Linux core (I) | 21.7 | 12.2 / 12.8 (max 13.0) | 0.35 / 0.37 | pass |
| macOS app (M) | 244.5 (≤ 600) | 70.4 / 87.0 (≤ 200 / 300) | 9.9 / 18.3 (≤ 20 / 50) | pass |
| macOS FFI engine (M) | 52.6 | 34.8 / 42.9 | 0.44 / 0.70 | pass |
| macOS core (I) | 43.0 | 13.2 / 17.7 (max 19.2) | 0.15 / 0.25 (max 0.34) | pass |
| Web GL page (W) | not measured | 64 / max 88 (≤ 300 / 500) | 43 / max 61 (≤ 50 / 100) | pass |
| Web GL core in wasm (I) | 53 (≤ 1000) | 32.4 / 33.7 | 0.1 / 0.2 | pass |
| Web CPU page (W) | not measured | 44 / max 110 (≤ 400 / 600) | 43 / max 78 (≤ 50 / 100) | pass |
| Web CPU core in wasm (I) | 40.8 (≤ 1000) | 32.1 / 32.9 | 0.1 / 0.2 | pass |

Section 14 times the page's own cycle with the browser clock: creating an area until its first frame is counted, and closing it until the live count is back. It reports the median and max, not p95. A max within the p95 budget bounds the p95. The page's first area is created at load, so the page has no separate cold figure. The judged cold create is the core's in the wasm build.

### Live resources, growth and idle

| Target | Live after every dispose | Growth over 50 cycles (≤ 8 MB) | Idle: frames in 2 s at rest (0) | Result |
| --- | --- | --- | --- | --- |
| Windows | back to baseline after every dispose, 0 leaks (WS); core areas, surfaces, offscreens, cache entries and bytes 0 → 0 (I) | RSS −2.82 MB (63.84 → 61.03, one cycle per event-loop turn); core +0.66 MB | 0 frames, 0 OS repaints | pass |
| Linux | GTK: 55 cycles, 0 mismatches at both scales (G); core 0 → 0 (I) | GTK RSS 0.0 MB at both scales (445.26 → 445.26 and 505.08 → 505.08; sampling in departure 29); core −3.32 MB | 0 renders, 0 ticks, 0 window paints, with 68 access nodes attached | pass |
| macOS | app: FFI engines, workers, surfaces, areas and cache, plus views, controllers and windows, 0 → 0, 0 count misses over 55 cycles; three windows have three independent engines and all are released on close; core 0 → 0 (I) | physical footprint −41.3 MB (87.2 → 45.9; the process's total memory rose 24.0 MB, not the judged metric); Core Animation +0 MB (guard ≤ 0.25); core −1.6 MB | 0 frames, 0 ticks | pass |
| Web GL | live areas and canvases back to 1 and 1; WebGL contexts 1 → 1, 55 lost on dispose; 0 "too many contexts" warnings | wasm heap +0 MB (88 MB flat; after cycle 10, −0.44 MB, diagnostic) | 0 `requestAnimationFrame` requests, 0 frames | pass |
| Web CPU | live areas and canvases back to 1 and 1 | wasm heap +0 MB (88 MB flat) | 0 requests, 0 frames | pass |

### Frame time and input latency of an embedded area (M10 budgets unchanged)

| Target | Frame median / p95 / p99 (max) | Input latency first / steady median | Result |
| --- | --- | --- | --- |
| Windows shell (WS) | 3.36 / 7.57 / 8.27 (≤ 25 / 50 / 100; max 10.05, 300 frames) | 4.09 / 3.12 (≤ 100 / 33; 47 samples) | pass |
| Linux GTK, scale 1 (G) | 9.44 / 15.49 / 54.99 (≤ 25 / 50 / 100; max 164.2, 534 frames at 990 × 620 px) | first max 24.98 / steady 15.93 (≤ 100 / 33; p95 27.68) | pass |
| Linux GTK, scale 2 (G) | **32.04** / 49.51 / 79.57 (≤ 25 / 50 / 100; max 129.9, 356 frames at 1980 × 1240 px) | first max 88.08 / steady 18.15 (≤ 100 / 33; p95 61.93) | **FAIL** (frame median); p95, p99 and latency pass |
| macOS app (M) | 8.26 / 16.81 / 30.12 (≤ 33 / 66 / 120; 66 frames at backing scale 1) | 16.73 / 9.14 (≤ 120 / 50; 40 samples) | pass |
| Web GL (W) | 3.7 / not measured / not measured (≤ 16 / 50 / 100; max 143.7, 116 frames) | 17.3 / 2.8 (≤ 150 / 33; 35 samples, max 23.6) | median and latency pass; p95 and p99 **not measured** |
| Web CPU (W) | 21.1 / not measured / not measured (≤ 120 / 200 / 300; max 116.3, 89 frames) | 34.7 / 28.9 (≤ 300 / 150; 34 samples, max 62.6) | pass (the max is within the p95 budget) |

Section 14 reports frame times as min, median and max only. On web CPU the max is within the p95 budget, so every percentile passes. On web GL the max (143.7 ms, one slow frame among 116) is over the p99 budget of 100, so the area's p95 and p99 cannot be bounded from the report. They are **not measured**, not passed. The M10 suite on the same page and build measured 13.1 / 20.3 / 24.5 ms on WebGL 2 and 71.6 / 101.9 / 136.5 ms on the CPU, all within budget, but that is the 100-page document, not the embedded area.

The M10 suite on this revision, for reference (frame median / p95 / p99; first-input p95 and steady median), all passing:
- Windows 13.51 / 18.85 / 21.86; 22.27 and 10.15.
- Linux 7.04 / 9.60 / 11.62; 11.74 and 5.61.
- Web GL 13.1 / 20.3 / 24.5; 30.6 and 8.8.
- Web CPU 71.6 / 101.9 / 136.5; 122 and 65.8.
- macOS demo 10.79 / 15.94 / 21.57; 26.16 and 9.23. macOS app 12.39 / 18.97 / 25.19; 22.54 and 11.81.

### The GTK rows: where the time goes

On the CI runner GTK renders with GSK's GL renderer on Mesa llvmpipe, which is the CPU. At `GDK_SCALE=2` the area is 1980 × 1240 device pixels. The smoke splits each frame at the median (run 49964550573):

| Scale | Frame median | Stavro's own work | GTK and GSK | Textures per render (median) |
| --- | --- | --- | --- | --- |
| 1 | 9.44 | 2.39 (render 2.07, tile diff and textures 0.21) | 6.88 | 1 |
| 2 | 32.04 | 8.05 (render 6.84, tile diff and textures 1.16) | 19.75 | 2 of 40 tiles |

GSK redraws for about 20 ms per frame at scale 2 even when no texture is uploaded, so cutting uploads cannot bring the median under 25 ms on this runner. Earlier figures for the scale-2 median:
- run 49961775940: 26.3 ms (Stavro 5.0, GSK 21.1);
- run 49952273666, before tiling: 37.1 / 50.4 / 127.8 ms.

**This is an honest FAIL.** The budget and its definition are unchanged. A real GPU is a pending hands-on row.

**The Cairo renderer is not a reliable fix.** The unjudged Cairo-renderer smoke (departure 23) measured a scale-2 frame median of 17.9, 25.0 and 27.6 ms in runs 49961775940, 49964135659 and 49964550573. Its steady latency was 32.9 and 35.2 ms in the last two, against a budget of 33.

**`tile_seams`** compares a tiled presentation with a single texture. It finds 0 differing pixels at scales 1, 1.25, 1.5 and 2. Live resources, M0 parity, the 68-node accessibility tree and idle pass at both scales.

## Pass criteria

| Condition | Windows | macOS | Linux | Web GL | Web CPU | iPad (extra) | Evidence |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Native menus | pass: muda menu bar and context menu; 28 of 37 menu rows run through the menu handler (the 9 others are disabled in that state), radio rows checked after; View > Zoom In by real F10, arrows and Enter; Pen > Highlighter; context menu > Zoom Out | pass: File, Edit, View, Navigate, Pen and Window menus hold all 33 catalog commands with the catalog's key equivalents; enabled and check state follow the engine after a new window and after a stroke; a menu item mid-stroke keeps the stroke | pass: the primary menu holds every catalog command and opens; every action runs like its command | n/a (a web page has no native menu bar; the toolbar carries the commands) | n/a | n/a (no menu bar on iPad) | WS, G, M, W |
| Toolbars | **n/a**: with native menus on (the default) the Windows window has a menu bar and no toolbar (see Gaps) | pass: `NSToolbar` with at least 9 controls, none taking first responder; tool segment, colour and width popups, zoom readout follow the engine; a popup and zoom button mid-stroke keep the stroke; undo and redo buttons | pass: header bar and pen toolbar controls present and named; undo and redo buttons follow the engine; pen strokes while switching tool from the toolbar | pass: role `toolbar`, radio groups, checkboxes, selects, a zoom `output`, 0 unnamed; zoom output, colour and undo state follow the engine | pass (same) | built in CI (Previous, card menu, Next, zoom %), not run: **pending** | WS, G, A, M, W |
| Focus and shortcuts reach the focused component | pass: keys only while the area has focus; a real key sent to a decoy window in another process does not reach the area; real `=` and `p` do; blur cancels the open stroke; Ctrl+N and Ctrl+W | pass: a plain shortcut runs with the chart first responder and not without it; ⌘] moves Chart → Gallery; the open print preview keeps its plain keys; typing and ⌘Z in the text card; the chart keeps first responder through toolbar use; ⌘N/⌘W open and close windows | pass: focus routing keys, text focus withdraws the accelerators the area takes, focus-out cancels a drag | pass: Tab walks 16 stops to the area; `+` on the focused area zooms, on a toolbar button it does not; arrows move in the tool group; Enter presses; keys go to the area in input order (the M8 one-tick lag is closed) | pass (same) | pending (hands-on) | I `focus_routing` (17 rows on every target), WS, G, M, W |
| Accessibility | pass: AccessKit tree of 70 nodes, 1 document, 3 headings, 45 word buttons; a word's UIA Toggle selects it; bounds follow zoom (64.5 → 71.0 px); MSAA exposes the menu bar and the F10 drop-down by name. **Gap:** no UIA `MenuBar`, and the drop-down is an unnamed UIA `Pane` | pass: 68 NSAccessibility nodes (roles Document, Group, Heading, StaticText, Button, Figure, TextInput); pressing "Morning" selects it; the staff image has its description; the text area gives its value (100 characters) and selected range; rewrap from 6 to 7 lines leaves no word outside its line; zoom increment and decrement; focus and layout notifications, none while animating | pass: AT-SPI walk of 132 nodes (68 in the area): window, header bar and pen toolbar controls, dropdowns and every button named, headings, 6 lyric lines, 45 clickable words with bounds, 2 text inputs, clicking a word changes its state | pass: ARIA snapshot with headings, paragraphs, 45 word buttons and the text card's two textboxes with values; a click in the mirror reaches the engine; axe-core finds 0 serious or critical violations (2 moderate: `landmark-one-main`, `region`; 37 passes) | pass (same) | built, not run: **pending** (VoiceOver) | I `access` (45 words, headings 1 and 2, 6 lyric lines), WS, A, M, W |
| Display scale change and resize | pass: scale 1.25 and 2 and back, and resize and back, equal a fresh area; the area gets the client size | pass: backing scale 1, 1.25, 2 and back give identical pixels to a fresh area (900, 1125, 1800 px wide); 4 resizes (8.9–33.4 ms) match the view's real size (departure 27) | pass: resize and back, and a scale change and back, give ops identical to a fresh area, at both scales | pass: DPR 2, 1.25 and 1 mid-session keep the logical layout (1100 × 703) with the backing store at 2200 × 1407, 1375 × 879 and 1100 × 704 | pass (same) | pending | I `display_change` (3 rows, ops and pixels identical), WS, G, M, W |
| Create and dispose, live counts back to baseline | pass | pass | pass (first create judged on a filled Mesa cache, departure 22) | pass | pass | n/a (one area per window, not cycled) | tables above |
| Frame time | pass | pass | **FAIL** at scale 2: median 32.04 > 25 (p95 and p99 pass); scale 1 passes | median pass; p95 and p99 **not measured** | pass | pending | tables above |
| Input latency (first and steady) | pass | pass | pass (scale 2: 88.08 / 18.15) | pass | pass | pending | tables above |
| Memory growth | pass | pass | pass | pass | pass | n/a | tables above |
| 0 idle frames in 2 s | pass | pass | pass | pass | pass | n/a | tables above |
| M0 visual and draw-op parity through the area | pass: area ops identical to the M0 chart path at zoom 100 % (250 ops) and 125 % (39 ops) × scale 1, 1.25 and 2 | pass: core parity (18 rows) and 13 FFI ops-parity cases, each over the 20-op floor | pass: identical at every zoom and scale (40 ops at print width) | pass: section 14 suite parity (18 rows); M0 web parity unchanged at max difference 0 | pass (same) | n/a | I `parity` (18 rows on every target), WS, G, M |
| Commands: every command runs; command and shortcut give identical state and ops | pass: 33 catalog commands, 39 rows (alternates included), every shortcut equal to its menu command | pass: 33 commands (30 handled, undo, redo and clear correctly disabled with nothing to undo); 28 shortcut pairs equal | pass | pass | pass | n/a | I `commands`, WS `commands`, G `commands_equal_shortcuts` |
| Gestures | pass: a pinch with Control (150 %), Control mid-stroke and focus loss mid-drag | pass (CI); trackpad **pending** | pass | pass | pass | pending (touch and Pencil) | I `gestures` |
| The complete M0–M11 regression | pass: `--regression-check` (10 suites) and every M0–M10 step of the job | pass: `--regression-check` (10 suites) and every M0–M10 step, including the app's M10 perf | pass: `--regression-check` (10 suites) and every M0–M10 step | pass: sections 1–14 | pass: sections 1–14 | the iPad builds (simulator and device) | R, the same CI jobs |
| CI publishes the comparison files | pass | pass | pass | pass | pass | n/a | `m11-comparison-<platform>-<sha>-r<attempt>` |

## Hands-on rows (pending, Devon's devices)

| Item | Device | Budget used | Status |
| --- | --- | --- | --- |
| Touch and Pencil on the area, and the new toolbar (Previous, card menu, Next, zoom %) | iPad | macOS row | **pending** (the iPad app is built in CI but not run) |
| VoiceOver on the area: headings, lyric lines, word buttons, the text blocks, menus and toolbar | Devon's Mac and iPad | the macOS and iPad accessibility rows | **pending** |
| Trackpad pinch and scroll on the area | Devon's Mac | macOS row | **pending** |
| A real Retina display, and moving a window between displays of different scale | Devon's Mac | macOS display-change row | **pending** (CI changes the backing scale in-process) |
| The web page on WebGL 2 with a real GPU and display | any browser with a GPU | Web GL row | **pending** |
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
18. **The Windows menu tests use real keys, judged against the `HMENU`.** The window's UIA tree has no menu bar (0 `MenuBar` elements), so `scripts/windows-uia.ps1` opens menus with real F10, arrow and Enter keys and the right mouse button. It judges the result in the area and in the menu's check state. What a screen reader gets is judged through MSAA (`OBJID_MENU` and the `MENUPOPUP`). The UIA view, an unnamed `Pane` for the drop-down, is recorded as a gap, not judged. The UIA check that judged it failed and was replaced (see the 0ab4ba7 note above).
19. **The UIA decoy window runs in its own process, with a 5-minute watchdog.** The decoy proves that a key sent while another window has focus does not reach the area. Owned by the script's thread, it deadlocked `SendKeys.SendWait`.
20. **The web's judged heap-growth row is the budget as written.** It is the end of the loop minus the end of the 5-cycle warm-up. The growth after cycle 10 is printed beside it as a diagnostic, never as a replacement (2281a8e).
21. **The bundled fonts are loaded once per thread.** `bundled::book()` (`skia/src/fonts.rs`) keeps one book per thread and returns clones that share the typefaces. `bundled::load()` still gives an unshared copy. This is the fix for the web growth above; the cause is Skia's HarfBuzz face cache. The Apple FFI runs one engine thread per window, so it loads one book per window. Its growth row is judged and passes.
22. **The Linux GTK first create is judged on a Mesa shader cache filled by a prior launch** (`first_create_mesa_cache_populated_by_prior_launch`, approved by Devon). It is not called "cold".
    - **Measured.** 221.7 ms at scale 1 and 265.0 ms at scale 2, against 500: pass.
    - **Empty cache.** Reported beside it as "FAIL on fresh llvmpipe cache": 1518 ms. Its timeline: window realized at 753 ms, first clock frame at 836, render at 854–859, after-paint at 1518. Constructing the area takes about 28 ms of that; the rest is GSK compiling shaders on llvmpipe.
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

## Gaps

These are recorded in [KNOWN-GAPS.md](KNOWN-GAPS.md):
- **Windows UIA menus.** The window's UIA tree has 0 `MenuBar` elements, and UIA sees the F10 drop-down as an unnamed `Pane` (class `#32768`).
  - **Why.** AccessKit answers `WM_GETOBJECT` for the UIA root and `OBJID_CLIENT`. `OBJID_MENU` falls through to `DefWindowProc`, so MSAA exposes the menu bar and the drop-down rows by name (judged).
  - **Effect.** NVDA, which reads MSAA menus, is likely fine. Narrator may announce an unnamed pane.
  - **Fix.** There is no cheap safe one. The judged UIA-menu check failed (run 49957331633) and was replaced by the MSAA checks; the gap stays open.
- **Windows has no toolbar with native menus on.** The drawn strip appears only in a build without them. Every toolbar command is in the menus.
- **Fonts and the HarfBuzz face cache.** Skia keeps up to 100 HarfBuzz faces alive past `purge_all_caches`, so hosts must share the `FontBook` (now one per thread). The Apple FFI loads one book per window, which passes its growth row.
- **GTK under llvmpipe.** At `GDK_SCALE=2` GSK takes about 20 ms of a 32 ms median frame even with no texture uploaded, so the scale-2 frame median fails (32.0 against 25). A real GPU is pending.
- **Section 14 frame percentiles.** Section 14 reports the area's frame time as median and max only. The web GL area's p95 and p99 are not measured.
- **Web page landmarks.** axe-core reports two moderate findings on the page around the area: `landmark-one-main` and `region`.
