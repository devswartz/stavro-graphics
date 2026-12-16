# M6 acceptance, per target

This file covers roadmap M6, "Nested views" ([ROADMAP.md](ROADMAP.md)). A milestone is complete only when **all four targets pass**. Each M6 item is listed below for every target, with the evidence behind each cell.

The same CI runs also repeat the M0 to M5 checks unchanged:
- M0 web parity stays at maximum difference 0 in every category. Since M6, every draw op's geometry must also match **exactly**; it was previously allowed a 0.01 difference (see [WEB.md](WEB.md)).
- All M1 ink fixtures and the M2 motion and M3 viewport replay fixtures still match.
- These checks still pass: the M2 `--motion-check`, M3 `--viewport-check`, M4 `--paths-check` and M5 `--images-check`.

See [M0-ACCEPTANCE.md](M0-ACCEPTANCE.md) to [M5-ACCEPTANCE.md](M5-ACCEPTANCE.md). The M0 chart's recorded ops are still pinned by hash per OS (`demo/tests/m0_ops.rs`) and still match.

**Revision under test:** `3d21b64`. The next commit adds this file and the roadmap note. It also adds the `D` key hint to the web page's help line and updates one code comment; neither changes behaviour.

**CI runs (all on this revision):**
- Demo (Windows, Linux): [49771780420](https://github.com/devswartz/stavro-graphics/actions/runs/49771780420)
- Stavro Graphics Apple (macOS app, iPad build): [49771780437](https://github.com/devswartz/stavro-graphics/actions/runs/49771780437)
- Web: [49771780424](https://github.com/devswartz/stavro-graphics/actions/runs/49771780424)

Cell values:
- **pass**: a check ran in CI on that target and passed.
- **fail**: a check ran and failed.
- **pending**: needs a person with real hardware.
- **n/a**: the target has no such path.

## What is under test

The library adds one module, `stavro_graphics::nest` (`src/nest.rs`). It has no new painter calls, events or reply flags. There is no view tree, widget toolkit, event bus or retained scene graph. A parent owns its children as ordinary fields and keeps two things beside them:

- **`Placement`**: the map from a child's coordinates to its parent's (`Affine`), plus the child's clip in its own coordinates.
  - Methods: `at`, `moved`, `to_child`, `vector_to_child`, `to_parent`, `hit`, `bounds` and `enter`.
  - **`render_child(painter, placement, child)`** saves, enters the placement (concat, then clip), renders and restores. A child therefore inherits the parent's transform and clip and can only narrow the clip.
- **`Router<K>`**, generic over the parent's own child key:
  - **Hit testing**: a pointer `Down`, a `Click` or a `Zoom` goes to the topmost child whose placement hits the point. A handled `Down` or click gives that child focus.
  - **Capture**: a `Down` whose reply sets `Reply::capture` binds that contact to the child. Its later samples (and `Predicted` points) go to that child, mapped into its coordinates, anywhere, until `Up` or `Cancel`.
  - **Keyboard and pans**: `Key`, `Scroll`, `Pan` and `PanEnd` go to the focused child, with deltas mapped by the placement's linear part.
  - **Frames**: `Frame` goes to every child.
  - **Redraw requests**: each child's `redraw` or `next_frame` is kept per child (`take_dirty`), so a parent re-renders only the children that asked.
  - **Cancellation**: `cancel_all(now)` sends `Cancel` to every captured contact (window blur, focus loss).
  - The router never handles input itself. Anything no child takes is returned to the parent.
  - Delivery goes through a callback the parent supplies, so the parent keeps ownership of its children.

`Surface` stays concrete in each backend. M6 reuses the M3 `Viewport` (the chart pane's own zoom) and the M5 `Offscreen` (one cache per child) unchanged.

### The desk (the demo, `demo/src/desk.rs`)

The demo owns every policy: which children exist, focus rings, keys, cache scale and versions, and what a tap or drag means. The desk is a 576 × 560 card under the M5 board. **D** eases the document viewport down to it, and **0** comes back. The card shows one **page** (the parent) through a frame. The page holds four children, each a `View` with its own coordinates and clip:

| Child | Contents and behaviour |
|---|---|
| Chart (`ChartPane`, 300 × 300) | a page of text and notes under **its own M3 `Viewport`**, zoomed independently of the document: wheel or pinch over it, `+` `-` `0` and the arrows while it has focus. A captured drag pans it. |
| Drawing (`Pad`, 216 × 300) | A drag draws a stroke. The contact is captured, so the stroke continues over the chart, under the note and outside the card, and is clipped to the pad. `Cancel` drops it. `X` clears the pad while it has focus. |
| Preview (`Preview`) | a second page at half size (a non-trivial child scale) |
| Note (`Note`, 140 × 72) | A floating note above the chart and the drawing. A drag moves it (the parent moves its placement), a tap recolours it, and a cancelled drag puts it back. It is drawn directly, not cached. |

- **F** slides the page 48 units right inside its frame over 400 ms. The children move with it and the frame clips them.
- A click or press on a child gives it focus (a ring). **Escape** clears focus.
- The chart, drawing and preview are each cached in an M5 offscreen image at device × zoom × child scale.
- A child that asks for a redraw gets a new version, and only its cache is re-rendered. Moving the page or the note re-renders nothing.
- The host calls the same `refresh_caches(&mut dyn Offscreen, device_scale)` as in M5, and it does nothing unless the desk is in view.

## Evidence names

- **T:name**: a Rust test run by `cargo test --workspace --locked` in every Rust CI job:
  - `src/nest.rs`:
    - `a_child_inherits_the_parent_transform_and_clip`
    - `topmost_child_gets_clicks_and_focus_follows`
    - `a_captured_drag_crosses_children_and_cancel_ends_it`
    - `positionless_events_go_to_focus_mapped`
  - `demo/src/nested_check.rs`: the whole suite.
  - `demo/tests/nested.rs`:
    - `nested_check_passes`: every routing row, 0 captures after cancel, 0 surfaces per cache case, idle 0.
    - `sliding_the_page_carries_every_child`.
  - `ffi/tests/engine.rs`: `nested_check_passes_through_the_ffi`.
- **NC**: `--nested-check [dir]`, the M6 acceptance run, headless (`demo/src/nested_check.rs`).
  - It drives the real chart and its desk through the chart's own `View` entry points, in view coordinates, on a controlled clock, as a host does.
  - It prints a JSON report and exits 1 on any failure. With a directory, it also writes `m6-desk.png` and `nested-check.json`, which CI uploads as `m6-comparison-<platform>-<sha>-r<attempt>`.
  - Where it runs:
    - the packaged binary on Windows (`scripts/windows.ps1`) and Linux (`scripts/linux.sh`);
    - the demo binary on macOS (`scripts/macos.sh smoke`);
    - the AppKit app through the FFI (`"Stavro Graphics M0" --nested-check` in `scripts/macos.sh package`);
    - inside the wasm build in Chromium, on both renderers (W).
  - Its sections:
    - **parent_move**: the page is recorded before and after an F slide.
      - Every child op moves by exactly (48, 0), compared bit for bit through the recorder's states (54 ops), clips included.
      - The 4 frame and card ops stay put.
      - Of the 100 recorded ops, exactly 1 changes: the page's own placement (its `Concat`). Everything else moves through it.
    - **parent_clip**: the recorder sees every child op under the frame's clip, then the page's clip, then the child's own clip, in that order (54 ops: 15 chart, 14 drawing, 14 preview, 5 note). A pixel test checks a stroke drawn to card x 600 on the slid pad, with a zoomed chart:
      - 0 inked pixels outside the frame;
      - 0 in the gutter between panes;
      - the same both cached and direct.
    - **routing**: a 19-row table of drags, taps, wheel zooms, scrolls and keys. Each row names the child that received it, where focus went, and the expected child.
      - It covers the note overlapping the chart and the pad.
      - A wheel over the note zooms the document, not the chart under the note.
      - Keys and scrolls follow focus. Escape clears focus.
      - A click outside the desk reaches no child.
      - The chart's zoom anchor drifts 0.0.
    - **capture**:
      - A stroke that starts on the pad continues over the chart and outside the card (4 of its 5 points outside the pad, in pad units), and only the pad receives it.
      - `Cancel` drops it: 0 captures, not open, and a stray move afterwards is not handled.
      - A chart drag over the pad stays with the chart.
      - A cancelled note drag puts the note back.
    - **cache**: per-child refresh counts and surfaces for five updates. With caching off (the control), all three children re-render on each of 26 frames.

      | Update | Frames | Chart, drawing, preview refreshes | Surfaces created |
      |---|---|---|---|
      | Chart zoom (key +) | 14 | 14, 0, 0 | 0 |
      | Stroke | 1 | 0, 1, 0 | 0 |
      | F slide | 26 | 0, 0, 0 | 0 |
      | Note drag | 1 | 0, 0, 0 | 0 |
      | Note tap | 1 | 0, 0, 0 | 0 |

    - **agree**: cached against direct pixels per child at device scales 1, 1.25 and 2, at rest and after the page has slid. The tolerance is a channel difference of 2, with at most 0.1% of each child's pixels over it (see departures).
    - **idle**: after a chart drag, a zoom and a slide, 0 frames are requested in 2 seconds.
    - **reference**: the desk at 100%, device scale 1, with warm caches, a stroke and a recoloured note, against the committed `assets/reference/m6-desk.png` (rendered on Linux x86_64). It uses the M4 tolerance: mean ≤ 1.0, and at most 0.4% of pixels over 48.
- **SW**: Swift package tests against the real engine: `testNestedCheckPassesThroughTheEngine` (NC through the FFI).
- **S**: the winit window smoke run (`--smoke`). It adds a `nested` segment that runs through the window's real input and draw paths (`inject`, `refresh_caches`, softbuffer present):
  - D to the desk.
  - A mouse stroke on the pad: which caches refreshed, and no new surfaces.
  - A timed F slide: frames, cached draws, and 0 refreshes, offscreen renders, layouts and surfaces while moving.
  - A captured drag from the pad's edge over the chart: the pad holds it, the chart pane does not move. Then a `Cancel`: 0 captures, the pad is not open, and the stroke count is unchanged.
  - Frame time and input latency (first and steady).

  RSS and the two idle seconds come from the whole run.
- **W**: the web CI run (`web/parity/run.mjs`, section 9), on both renderers (WebGL 2, the default, and `?renderer=cpu`), each at device pixel ratios 1 and 1.25, with real Chromium input:
  - NC passes inside the wasm build, and its report is kept (`m6-nested-check-<renderer>.json`).
  - G, J, D bring the desk into view, and each cached child is rendered.
  - A click on the chart focuses the chart. `ArrowDown` scrolls the chart pane, not the document, and the pad and preview caches are unchanged.
  - A real mouse stroke on the pad adds one stroke and focuses the pad. Only the pad cache refreshes, and no surface is created.
  - A drag from the pad's edge over the chart is captured by the pad (the chart pane does not move).
    - A **window blur** cancels it through `Router::cancel_all`: 0 captures, not open, the cancel count goes up by 1.
    - The mouse-up that follows changes nothing.
  - An F slide draws frames with:
    - no refresh, layout, offscreen render or surface;
    - at least 3 cached draws per frame;
    - **0 GPU-to-CPU readbacks**.
  - A screenshot is kept (`web-<renderer>-dpr<dpr>-desk.png`). Two idle seconds pass with 0 `requestAnimationFrame` requests and 0 frames, and there are no page errors.
  - The renderer parity section adds a `desk` state: WebGL 2 against the CPU raster at DPR 1, 1.25 and 2.
- **P**: web parity (`web/parity/diff.mjs`) adds a `desk` case, compared exactly:
  - the desk mid-interaction (stroke, moved note, zoomed chart, slid page), recorded with caching off, giving 101 ops;
  - every child's placement (matrix and clip).

## Demonstration

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| A page containing an independently zoomable chart, a drawing area, a second page preview and a floating annotation | pass | pass | pass | pass | `demo/src/desk.rs`; NC `reference`; W screenshots |
| Each has its own coordinates and clip | pass | pass | pass | pass | `Placement` per child (preview at 0.5 scale); NC `parent_clip` (child clip innermost); P `placements` |
| Input routed through the active transforms | pass | pass | pass | pass | NC `routing` (a drag pans the chart by the drag in its own units; a wheel zoom keeps the point under the cursor fixed, drift 0.0); NC `capture` (points in pad units) |
| Focus | pass | pass | pass | pass | NC `routing` (focus column); W (click focuses the chart, ArrowDown reaches it, the stroke moves focus to the pad) |
| Pointer capture | pass | pass | pass | pass | NC `capture`; S `nested.capture`; W |
| Independent redraw requests | pass | pass | pass | pass | `Router::take_dirty` per child; NC `cache`; S `stroke_refreshed`; W refresh counters |
| Small: no widget toolkit, event bus or retained scene graph; the demo owns policy | pass | pass | pass | pass | design (`src/nest.rs` is a `Placement`, `render_child` and a `Router`) |

## Pass criteria

| Condition | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Moving a parent carries its children | pass (54 drawing ops moved exactly by the slide, 4 fixed, only the page's `Concat` changed) | pass | pass (as Windows) | pass (NC in wasm; F slide carries every cached child) | NC `parent_move`; T `sliding_the_page_carries_every_child` |
| Child drawing respects the parent clip | pass (54 ops under frame, page and own clip; 0 pixels outside the frame or in the gutter, cached and direct) | pass | pass (as Windows) | pass (NC in wasm) | NC `parent_clip`; T `a_child_inherits_the_parent_transform_and_clip` |
| The intended child receives each interaction | pass (19 of 19 rows) | pass | pass (19 of 19) | pass (19 of 19 in wasm; real clicks, keys and strokes in Chromium) | NC `routing`; W |
| A captured drag continues across view boundaries and ends cleanly on cancellation | pass (NC; S: held by the pad over the chart, 0 captures after `Cancel`) | pass | pass (as Windows) | pass (NC; a window blur cancels a real captured mouse drag; the later mouse-up changes nothing) | NC `capture`; S `nested.capture`; W |
| Updating one child lets unrelated cached content be reused | pass (NC table above; S: stroke refreshed 0 / 8 / 0, slide 0 renders) | pass | pass (as Windows; S 0 / 8 / 0) | pass (stroke refreshes only the pad; slide 0 renders and 0 surfaces; GL and CPU, DPR 1 and 1.25) | NC `cache`; S `nested`; W `DeskCounters`, `OffscreenStats` |
| Cached and directly drawn children agree | pass (DPR 1 and 2 exact; 1.25: chart 105 pixels, 0.042%, max 85; preview 14 pixels, max 45; see departures) | pass (DPR 1 and 2 exact; 1.25: chart 130 pixels, 0.052%, max 63; preview 14, max 45; demo binary and the app through the FFI) | pass (exact at 1, 1.25 and 2) | pass (max 1, 0 outliers; GL and CPU builds) | NC `agree` |
| No avoidable GPU-to-CPU copies on accelerated backends | n/a (CPU raster window) | n/a (CPU raster offscreen) | n/a (CPU raster window) | pass (WebGL 2: 0 readbacks while sliding) | W `readbacks` |
| Desk matches the reference across targets | pass (mean 0.223, 0.0064% strong, max 131) | pass (mean 0.100, 0.0002% strong, max 50) | pass (mean 0, the reference machine) | pass (mean 0, max 0 in wasm; GL against CPU: flat max 1, edge off 0% / 0.005% / 0.002% at DPR 1 / 1.25 / 2) | NC `reference`; W renderer parity (edge ≤ 1%) |
| Native and wasm layout and ops agree | n/a | n/a | n/a | pass (desk category 0.00e+0; every category 0; PARITY OK) | P |

## Every target

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| M0 re-run (parity Δ = 0, draw ops now exact) | pass | pass | pass | pass (every category 0.00e+0; PARITY OK) | Same CI jobs; T `m0_chart_ops_are_unchanged` |
| M1 ink replays | pass | pass | pass | pass | `--replay-check`, S; P ink replay 0.00e+0 |
| M2 motion checks | pass | pass | pass | pass | `--motion-check`, S animation, W motion |
| M3 viewport checks (rest exactly at last + 200 ms) | pass (S 1.6105100000000008, rest 200.000 ms, visible 210.0 ms) | pass (S 1.6105100000000008, rest 200.000 ms, visible 299.4 ms) | pass (S 1.6105100000000008, rest 200.000 ms, visible 210.9 ms) | pass (VC in wasm) | `--viewport-check`, S navigation, W |
| M4 path checks | pass | pass | pass | pass | `--paths-check`, PDF page 2, W section 7 |
| M5 image checks | pass (S: 12 slide frames, 0 / 0 / 0 / 0 while moving) | pass (S: 4 slide frames, 0 / 0 / 0 / 0) | pass (S: 15 slide frames, 0 / 0 / 0 / 0) | pass | `--images-check`, PDF page 3, S `images`, W section 8 |
| Desk render time (CPU raster, 576 × 560 at 4/3, warm caches) | 17.8 ms | 10.3 ms | 8.9 ms | wasm: 26.1 ms (GL page), 26.7 ms (CPU page) | NC `reference.render_ms` |
| Frame time | desk slide median 8.04 ms (p95 8.79, max 10.31; 17 frames); whole run median 7.71 ms | desk slide median 4.30 ms (max 6.17; 5 frames, see notes); whole run median 3.27 ms | desk slide median 6.81 ms (p95 6.88; 18 frames); whole run median 2.93 ms | desk slide, GL: median 0.6 / 0.6 ms (max 5.3 / 6.1; 25 frames each). CPU: median 31.6 / 51.3 ms (13 / 8 frames). DPR 1 / 1.25 | S `nested.frame_ms`, `draw_ms`; W `slide_frame_ms` |
| Input latency (first / steady median) | desk segment 21.90 / 8.05 ms (12 samples); whole run 5.34 / 7.85 ms (35 inputs) | desk segment 9.48 / 3.88 ms (12 samples); whole run 1.91 / 3.54 ms (35 inputs) | desk segment 10.96 / 6.78 ms; whole run 4.09 / 3.58 ms (35 inputs) | Desk keys, pointer moves and blur (17 inputs). GL: 1.6 / 4.0 ms and 1.7 / 9.8 ms (outliers 54 and 330 ms). CPU: 16.6 / 30.3 ms and 22.9 / 33.5 ms. DPR 1 and 1.25 | S `nested.input_latency_ms`, `input_latency_ms`; W `input_latency` |
| Memory | RSS 47.6 MB | RSS 127.7 MB (winit demo, with the system frameworks; M5: 125.5 MB) | RSS 38.2 MB | wasm heap 61.4 MB; JS heap 9.5 MB (51 MB during CPU DPR 1) | S `rss_mb`; W metrics |
| 0 frames requested in 2 idle seconds | pass | pass | pass | pass (0 rAF, 0 frames on the desk; GL and CPU, DPR 1 and 1.25) | S `idle_frames_requested` 0; NC `idle`; W |
| CI publishes desktop apps, web ZIP and comparison files | pass | pass | pass | pass | Run links above; artifacts `m6-comparison-<platform>-<sha>-r<attempt>` (desk capture, `nested-check.json`), `stavro-graphics-web-parity-…` (desk screenshots, `m6-nested-check-*.json`), `stavro-graphics-web-<sha>-r<attempt>.zip` |

## Hands-on rows (PENDING, for Devon)

| Check | Windows | macOS | Linux | Web | iPad |
|---|---|---|---|---|---|
| D eases to the desk: the chart, drawing, half-size preview and the yellow note all look right; 0 comes back | pending | pending | pending | pending | pending (scroll down past the board) |
| Wheel or pinch over the chart zooms only the chart, and the document stays put; the arrows scroll the chart after a click on it | pending | pending | pending | pending | pending (pinch on the chart) |
| A stroke started on the drawing continues while the pointer is over the chart, under the note and outside the card, and stays clipped to the drawing | pending | pending | pending | pending | pending (finger and Pencil) |
| Switching apps or windows mid-stroke drops the stroke cleanly (no stuck ink, no stuck capture) | pending | pending | pending | pending | pending (swipe home mid-stroke) |
| F slides the page and every child moves with it, cut cleanly by the frame | pending | pending | pending | pending | pending |
| Dragging the note moves it over the chart and the drawing; a tap recolours it; Escape removes the focus ring | pending | pending | pending | pending | pending |

## Departures and notes

- **Cached against direct at device scale 1.25 allows 0.1% per child (M5 allowed 0.02%).**
  - The card is drawn at 4/3 of its units on the iPad-width page, so at device scale 1.25 every coordinate is scaled by 5/3. No float represents 5/3 exactly. The direct pass adds the child's origin before that scale; the cache adds it after.
  - The zoomed chart's coordinates land on Skia's antialiasing sample boundaries. Which side they fall on depends on float rounding inside Skia, and that differs by platform.
  - On Windows, 105 of the chart's 250,500 pixels (0.042%, max 85) and 14 of the preview's 43,200 (max 45) were covered differently. On macOS it was 130 chart pixels (0.052%, max 63) and the same 14 preview pixels. Linux is exact, and the wasm build is within 1.
  - On Linux, shifting the direct pass by 1e-4 device pixels moves 0.6% of the chart's pixels at 1.25, and none at scales 1 and 2.
  - Device scales 1 and 2 are exact on every target. Each platform's numbers are kept in its `nested-check.json`.
- **The agree check uses a stroke inside the frame.** A path that the frame's clip cuts is rasterized with different antialiased edges when it is drawn through the cache than when drawn directly. That is a clipped image draw against a clipped path. NC's `parent_clip` still checks a stroke that crosses the frame, for "no pixel outside" (cached and direct). `agree` compares a stroke that stays inside it.
- **web/parity/diff.mjs is now exact for draw ops.** Every `ops[…]` value (fills, lines, clips, paths, images, layers, glyph runs) and every desk placement must match bit for bit. Layout values (baselines, bounds) keep the 0.01 tolerance. Negative controls:
  - a fill op off by 1e-12 fails;
  - a desk polyline off by 1e-12 fails;
  - a placement off by 1e-9 fails;
  - a baseline off by 0.005 still passes.
- **The pad refreshes once per presented move in the window.** A stroke of 6 moves refreshed the pad's cache 8 times in the window smoke (each presented pointer move redraws the pad, plus the down and up). The chart and preview refreshed 0 times. A finer cache (stroke tiles or a live layer over the cache) is an M10 damage-region question.
- **The cached desk on the CPU raster.** As in M5, drawing three cached child images costs about as much as drawing the children directly on the CPU raster. The win is that a slide or a note drag does no layout and no child painting. On WebGL 2, a slide frame takes 0.6 ms median.
- **No PDF page for the desk.** The desk is interactive; print keeps its three M0, M4 and M5 pages.
- **Capture on the hosts.** The library only reports `Reply::capture`; each host maps it to its native capture, as in M1. The web page cancels every captured contact on window blur (`cancel_all`), and the window smoke and NC send `Cancel` explicitly.
- **Window smoke.** The `nested` segment uses the window's real `inject` path and draws. On the hosted macOS runner, `thread::sleep` oversleeps as in M2 to M5, so real-clock runs see fewer frames there. NC's controlled clock checks the behaviour.
