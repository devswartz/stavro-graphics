# M1 acceptance, per target

Roadmap M1, "Stylus and ink" ([ROADMAP.md](ROADMAP.md)). A milestone is complete only when **all four targets pass**. This file lists every M1 item against every target and says what evidence backs each cell. M0 checks are re-run unchanged in the same CI runs ([M0-ACCEPTANCE.md](M0-ACCEPTANCE.md)); M0 web parity stays at maximum difference 0.

**Revision under test:** `279f4c989c9c4a7669f37961e8369272a29c0d06 (code); this file is added in the next commit`
**CI runs (all on this revision):** [Stavro Graphics M0 (Linux, Windows) 49722385306](https://github.com/devswartz/stavro-graphics/actions/runs/49722385306) · [Stavro Graphics Apple (macOS, iPad) 49722385403](https://github.com/devswartz/stavro-graphics/actions/runs/49722385403) · [web 49722385368](https://github.com/devswartz/stavro-graphics/actions/runs/49722385368)

Cell values: **pass** (a check ran in CI on that target and passed), **fail**, **pending** (needs a person with real hardware), **n/a** (the target has no such device path), **missing** (no check exists).

## Evidence names

- **T:name** is a Rust test run by `cargo test --workspace --locked` in every Rust CI job (Linux and Windows in `m0-desktop.yml`, macOS in `apple.yml`). The ink tests are in `demo/tests/ink.rs`, `demo/src/pointers.rs`, `src/pointer.rs`, `ffi/tests/engine.rs` and `web/src/host.rs`.
- **R** is `stavro-graphics-demo --replay-check`: the three recorded input sequences in `assets/replay/` (`pen.txt`, `mouse.txt`, `touch.txt`) replayed headless and compared with their expected ink (`*.ink.json`, page units, tolerance 0.001). It prints sample counts, stroke counts and the raw vs smoothed lag. Runs in the Windows, Linux and macOS jobs on the packaged binary.
- **S** is the winit window smoke run (`--smoke`): after the M0 script it replays the same three fixtures through the window host's own input path (pointer, control and key lines; one paint per 16 ms batch), compares the resulting ink with the expected files, and prints input-to-present latency for ink frames, plus the M0 frame time, memory and idle-frame figures.
- **A** is the macOS AppKit app's own `--replay-check`: the same fixtures through the UniFFI engine (`engine.replay` + `inkSummary` + `compareInk`), in `scripts/macos.sh package`. **SW** is the Swift package tests (`ControllerTests`) against the real engine in the XCFramework.
- **W** is the web CI run. Parity compares the ink summary of every fixture between the wasm build and the native build ("ink replay (page units)", max difference 0). The browser run drives real Chromium input through CDP (`Input.dispatchMouseEvent` and `Input.dispatchTouchEvent`, pen events with `pointerType: "pen"`, force and tilt) at device pixel ratios 1 and 1.25, then reads the page ink back.

## Input and drawing

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Write on the M0 sheet with pen, mouse or touch | pass (replay: mouse, touch, pen) | pass (replay through the app's engine; SW pen, mouse, finger) | pass (replay: mouse, touch, pen) | pass (W: real mouse, touch and pen events) | R, S, A, SW: testPencilPathCapturesAndDrawsWithPressure, testMouseAndFingerTakeTheOrdinaryPath; W "mouse stroke, dot and pen stroke committed", "touch inks" |
| Native controls: colour, thickness, highlighter, eraser (and undo, redo, clear, smoothing) | pass (host-drawn toolbar, scripted) | pass (NSToolbar build; controls via engine in SW) | pass (host-drawn toolbar, scripted) | pass (HTML toolbar buttons) | `mouse.txt` drives pen, colour, width, highlighter, eraser and undo through `control` lines; T:highlighter_eraser_and_undo; SW testSharedInkShortcuts. macOS: NSToolbar segmented controls; iPad: SwiftUI toolbar (both build in CI). winit has no native widget set, so the Windows and Linux demo draws its own toolbar strip above the sheet (see "Departures"). |
| Pointer id, device type, timestamps, pressure when available, coalesced order preserved | pass | pass | pass | pass | `PointerSample` carries all of them (`src/pointer.rs`); T:lines_round_trip; replay lines record every field; W "pen samples carry pressure (0.1 … 0.9)" read back from the page. Web sends `getCoalescedEvents()` in order; UIKit sends `coalescedTouches(for:)` in order, each with its own timestamp. |
| Capture beyond the drawing area | pass | pass | pass | pass | T:capture_follows_a_stroke_outside_the_view_and_back; `pen.txt` and `mouse.txt` include strokes that leave and re-enter; W "a captured sample outside the canvas is part of the stroke" (real `setPointerCapture`). Capture is `Reply::capture`, acted on by the host: `setPointerCapture` on the web, the OS's implicit grab on winit, AppKit and UIKit. |
| Velocity from timestamped samples | pass | pass | pass | pass | T:velocity_comes_from_timestamps (5000 units/s from 10 units per 2 ms), T:velocity_of_steady_motion_is_exact_and_ignores_old_samples |

## Pass conditions

| Condition | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Fast curves stay continuous | pass | pass | pass | pass (W parity, fixture) | T:a_fast_curve_stays_continuous_on_the_raster (the `pen.txt` circle: radius 120 in 120 ms, over 5000 units/s, rasterised and walked in 1-unit steps along every segment; every step is inked) |
| A tap leaves a dot | pass | pass | pass | pass | T:a_tap_leaves_a_dot (mouse, touch, pen); W click dot |
| Pressure varies width on supported devices | pass (replay); pending (hands-on) | pass (replay, SW); pending (hands-on Pencil and tablet) | pass (replay); n/a on device (X11/Wayland report no pen pressure through winit) | pass (W: CDP pen force 0.1 → 0.9); pending (hands-on) | T:pressure_varies_width_and_no_pressure_takes_the_ordinary_path (width ratio > 2.5 across the pressure ramp, mouse width constant); W "pressure rises along the pen stroke" |
| A lifted or cancelled pointer stops drawing | pass | pass | pass | pass | T:a_lifted_or_cancelled_pointer_stops_drawing; SW testPredictionsAreDisplayOnlyAndCancelDropsTheStroke |

## Tests asked for

| Test | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Focus loss | pass | pass | pass | pass | T:focus_loss_cancels_the_open_stroke, T:focus_loss_cancels_claimed_contacts_at_their_last_point; winit `Focused(false)`, AppKit `didResignKey`, UIKit `willResignActive`, web `blur` / `visibilitychange` all send the same cancel; W "focus loss cancelled the open stroke" |
| A second contact | pass | pass | pass | pass | T:a_second_touch_cancels_and_a_landing_pen_rejects_the_palm; W "touch inks; a second contact cancels (1 stroke)". On iPad two fingers start the pinch/pan recognizers, which cancel the touch. |
| Palm rejection | pass | pass | pass | pass | Same test: once a pen has been seen, touches do not ink; W "touch after a pen does not ink (palm rejection)" |
| Moving outside and back | pass | pass | pass | pass | See capture above |
| Raw vs smoothed lag | pass | pass | pass | pass | T:smoothing_lag_is_measured_against_the_raw_path; R prints it per fixture (exponential smoothing, weight 0.5, so the drawn tip trails by about one sample spacing): pen fixture mean 12.2 page units, **2.9 ms**; touch 16.1 units, 6.5 ms; mouse 53.2 units, 16.2 ms (sparse samples). Smoothing is off by default and toggled with S; smoothing off draws the raw samples exactly. |
| Ink attached to the same page points at 100% and 125% | pass | pass | pass | pass (W, also at DPR 1.25) | T:ink_attaches_to_the_same_page_points_at_100_and_125_percent; `pen.txt` part 6 is drawn at 125%; W "ink keeps its page points at 125%", "ink drawn at 125% lands on its page point (150,150)" |
| Predicted points are display-only | pass | pass | pass | pass | T:predictions_are_display_only (committed stroke identical with and without predictions); SW testPredictionsAreDisplayOnlyAndCancelDropsTheStroke; ffi T:pen_and_no_pen_paths_predictions_cancel_and_shortcuts. Web sends `getPredictedEvents()`, UIKit `predictedTouches(for:)`. |
| Pen path and no-pen path, replayable | pass | pass | pass | pass | `pen.txt` (pressure, tilt), `mouse.txt` and `touch.txt` (no pressure) |

## Every target

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| All M0 tests re-run | pass | pass | pass | pass (parity max diff 0) | Same CI jobs |
| Replayable input recorded and replayed | pass (R, S) | pass (R, A, S) | pass (R, S) | pass (W parity of every fixture) | `--record <path>` on the winit demo writes replay lines; the web page's test hook `replay(text)` replays them |
| Frame time | draw median 4.34 ms (max 12.9) | draw median 1.94 ms (max 15.0) | draw median 2.17 ms (max 4.19) | ink frame median 19.5 ms at DPR 1, 29.9 ms at 1.25 | S `draw_ms` (one full repaint, CPU raster); web `frame_ms` (headless Chromium on a shared hosted runner; the previous run on b650dba measured 9.5 ms at DPR 1, so expect about 2× runner variance) |
| Input latency (CI-measured part) | ink median 4.64 ms (p95 5.56, max 5.98, 63 frames); M0 input median 7.91 ms | ink median 1.66 ms (p95 1.82, max 2.06, 63 frames); M0 input median 2.90 ms | ink median 3.58 ms (p95 3.73, max 4.63, 63 frames); M0 input median 3.16 ms | ink median 21.2 ms (n 41) at DPR 1, 32.3 ms (n 42) at 1.25; M0 input median 19.4 / 32.4 ms | S `ink_frame_latency_ms`: the input lines of one 16 ms batch to `present()` returned; web: PointerEvent handler to the drawn frame. Excludes OS event delivery, compositor and scan-out. |
| Memory | RSS 33.4 MB | RSS 109.2 MB (winit demo; includes the system CoreText and AppKit frameworks) | RSS 34.1 MB | wasm heap 23.9 MB; JS heap 16.3 MB (DPR 1) | S `rss_mb`; web wasm heap and JS heap |
| 0 frames in 2 s idle | pass | pass | pass | pass | S `idle_frames_requested` 0 after the ink replay; web `idle_raf_requests` 0 and `idle_frames_drawn` 0 |
| CI builds and publishes artifacts | pass | pass | pass | pass | Run links above |

## Hands-on rows (PENDING, for Devon)

These need a person with the hardware. They are kept apart from the measured CI latency above, which does not include the OS, compositor or display.

| Check | Windows | macOS | Linux | Web | iPad |
|---|---|---|---|---|---|
| Pen feels connected (no visible lag at normal writing speed) | pending | pending (tablet) | pending | pending | pending (Pencil) |
| Pressure response feels natural | pending (Windows Ink pen) | pending (Wacom) | n/a (no pressure through winit) | pending (pen browser) | pending (Pencil) |
| Palm resting while writing leaves no marks | pending | n/a | pending (touchscreen) | pending | pending |
| Fast scribble stays continuous on screen | pending | pending | pending | pending | pending |
| Toolbar controls usable (colour, width, highlighter, eraser, undo) | pending | pending | pending | pending | pending |
| Writing at 125% and after Z lands under the pen | pending | pending | pending | pending | pending |

## Opt-in richer capabilities, and what happens without them

- **Pressure**: `Option`. Web pen events, UIKit Pencil force, AppKit tablet pressure and Windows touch force (winit) supply it. Mouse and touch take the ordinary path at constant width.
- **Tilt** (`Tilt { altitude, azimuth }`): web pen (`altitudeAngle`/`azimuthAngle`) and Apple Pencil. winit does not report tilt; AppKit reports tilt as an x/y vector, which M1 does not convert. Ink does not use tilt yet; it is recorded and replayed.
- **Coalesced samples**: web `getCoalescedEvents()`, UIKit `coalescedTouches`; AppKit mouse coalescing is turned off in the macOS app so every drag arrives. winit delivers every event it gets from the OS.
- **Predicted samples**: web `getPredictedEvents()` and UIKit `predictedTouches`. Display-only; without them the tip simply ends at the last real sample.
- **Pen eraser end**: AppKit tablet proximity and web `buttons & 32`; Apple Pencil and winit have none.
- **Windows pen detection** in winit is a heuristic: a touch with force at down is treated as a pen. X11 and Wayland deliver a tablet pen as the mouse, so Linux ink there takes the no-pressure path.

## Departures

- winit has no native widgets, so the Windows and Linux demo draws a small toolbar strip (40 px) above the sheet and accepts the same keyboard shortcuts as the other hosts (V P H E, 1–4, `[` `]`, S, Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y). The macOS and iPad apps use NSToolbar and SwiftUI toolbars; the web page uses HTML buttons.
- The shortcut mapping lives in the demo (`ink::shortcut`) and is exposed to Swift through the FFI, so it is defined once.

## Run summary (279f4c9)

- **Desktop 49722385306** (Windows, Linux): every workspace test passes. `--replay-check` gives pen 97 samples / 5 strokes, mouse 30 / 3 and touch 24 / 2, all matching. The window smoke replays all three fixtures and they match. Idle frames requested: 0. PDF validation passes.
- **Apple 49722385403** (macOS app, iPad build): every workspace test passes, and the Swift package runs 17 tests with 0 failures (5 of them are the M1 tests). The app's `--replay-check` reports `replay pen: ok`, `mouse: ok`, `touch: ok`. The winit `--replay-check` and smoke match the other targets. Idle frames requested: 0. The iPad simulator and device builds both succeed. TestFlight was skipped (it is dispatch-only).
- **Web 49722385368**: parity passes with max |Δ| 0 in every category, including "ink replay (page units)". All 14 ink checks pass at DPR 1 and at DPR 1.25. Idle: 0 rAF requests and 0 frames.
