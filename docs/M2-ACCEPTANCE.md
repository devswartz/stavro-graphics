# M2 acceptance, per target

This file covers roadmap M2, "Animation" ([ROADMAP.md](ROADMAP.md)). A milestone is complete only when **all four targets pass**. Each M2 item is listed below for every target, with the evidence behind each cell.

The same CI runs also repeat the M0 and M1 checks unchanged. M0 web parity stays at maximum difference 0, and all M1 ink fixtures still match ([M0-ACCEPTANCE.md](M0-ACCEPTANCE.md), [M1-ACCEPTANCE.md](M1-ACCEPTANCE.md)).

**Revision under test:** `7a83c22` (the code, rebased onto the WebGL 2 web backend). This file is updated in the next commit.

**CI runs (all on this revision):**
- [Stavro Graphics M0 (Linux, Windows) 49729676393](https://github.com/devswartz/stavro-graphics/actions/runs/49729676393)
- [Stavro Graphics Apple (macOS, iPad) 49729676288](https://github.com/devswartz/stavro-graphics/actions/runs/49729676288)
- [web 49729676268](https://github.com/devswartz/stavro-graphics/actions/runs/49729676268)

Cell values:
- **pass**: a check ran in CI on that target and passed.
- **fail**: a check ran and failed.
- **pending**: needs a person with real hardware.
- **n/a**: the target has no such path.

## What is under test

The library adds one portable module, `stavro_graphics::anim` (`src/anim.rs`):
- **`Easing`**: linear, the CSS standard curves (`ease`, `ease-in`, `ease-out`, `ease-in-out`), `cubic-bezier(x1, y1, x2, y2)` and an exponential `Decay`.
- **`Track<T>`**: a settled value plus additive, time-based contributions. It supports these operations:
  - add a relative change (`add`) or animate to a target (`animate_to`)
  - `reverse` and `reverse_all`
  - `cancel` and `cancel_all`
  - redirect with `set` or `animate_to`
  - `advance(now)`, which returns a `Completion` once per contribution: `Finished`, `Returned` or `Cancelled`
- **`Fling`**: velocity-driven release with a decay curve.

Time comes only from the `now` the host passes to the view. Finished contributions are folded into the settled value in finish-time order, and their storage is released once the track is idle. Values are `f64`, `Point` and `[f64; 4]` (colour).

The demo owns the policy (`demo/src/motion.rs`). It draws a **motion tile** on the M0 sheet with these controls:

| Input | Effect |
|---|---|
| **M** / **N** | Move it +100 / −100 over 200 ms ease-in-out. Presses overlap. |
| **R** | Reverse every running contribution. |
| **X** | Cancel. |
| **T** | Redirect home over 400 ms. |
| **B** | Scale 1 ↔ 1.5 over 250 ms (`ease`). |
| **O** | Opacity 1 ↔ 0.35 over 250 ms (`ease-out`). |
| **C** | Next colour over 300 ms, linear. |
| **L** | Switch the release mode between an eased throw and a velocity fling. |
| Drag | Grab the tile with mouse, touch or a finger. Releasing throws it from the `VelocityTracker` velocity. Grabbing it in flight freezes it where it is. |

The view asks for frames only through `Reply::next_frame` while a contribution is running. Hosts schedule frames only while it asks: winit `request_redraw`, the web `requestAnimationFrame` loop that pauses, and the Apple `CADisplayLink` through `FramePacer`.

## Evidence names

- **T:name**: a Rust test run by `cargo test --workspace --locked` in every Rust CI job. The `anim` unit tests live in `src/anim.rs`, and the `motion_check` test in `demo/src/motion_check.rs`.
- **MC**: `stavro-graphics-demo --motion-check`, the M2 acceptance run with a controlled clock. It prints a JSON report and exits 1 on any failure. CI runs it from the packaged binary on Windows (`scripts/windows.ps1 package`), Linux (`scripts/linux.sh package`) and macOS (`scripts/macos.sh smoke`). The macOS AppKit app runs the same checks through the UniFFI engine (`"Stavro Graphics M0" --motion-check` in `scripts/macos.sh package`). The report contains:
  - **overlap**: five +100 moves at 0, 50, 100, 150 and 200 ms, each 200 ms long. They are delivered at 30, 60, 120 and 144 Hz, and on a late-frame schedule with stalls of 50 and 90 ms. Each schedule also runs with reversed input (−100). The checks are:
    - `assert_eq!` on exactly ±500 at 400 ms.
    - Every intermediate frame is within 1e-9 of an independent sum of the ease-in-out curve.
    - Identical values at shared instants across all schedules.
    - Finish time 400 ms. Settled on the first frame at or after 400 ms.
    - 5 completions. Storage capacity 0 afterwards.
    - 0 frames requested in the next 2 s.
  - **reverse-mid-burst**: R at 250 ms. Two moves have finished, three return, and the tile ends at exactly +200.
  - **burst-5s**: alternating M and N every 20 ms for 5 s (250 presses). It ends at exactly 0 with 250 completions. Peak 10 live contributions, capacity at most 16, then 0.
  - **properties**: scale, opacity and colour reach their targets with configurable duration and easing. Cancel freezes the value. T redirects without a jump.
  - **drag**: run in both eased and velocity release modes. The checks are:
    - A paused drag requests no frames and does not move.
    - A still release does not move.
    - A throw at about 1000 units/s.
    - A catch 100 ms into the flight takes the tile where it is shown (no jump).
    - Completions fire once.
- **R**: `--replay-check`. A fourth recorded fixture, `assets/replay/motion.txt`, replays every M2 interaction as recorded input lines with `frame <ms>` lines: overlap with a stall, reverse, properties, cancel, drag, pause, throw, catch, and a velocity fling at 30 Hz. The result is compared with `motion.ink.json`.
- **S**: the winit window smoke run (`--smoke`). It replays the four fixtures through the window host's own input path on the script's clock. It then presses M five times on the **real clock**, 50 ms apart, with frames only while the view asks, and checks the exact +500 sum, 5 completions, capacity 0, and settling on the first frame after the last finish. It prints `animation.frame_ms` and `frame_interval_ms`, then the two idle seconds.
- **SW**: the Swift package tests against the real engine. `testMotionCheckPassesThroughTheEngine` runs MC through the FFI. `testOverlappingMovesSettleAndStopFrames` drives `ChartController`'s key and tick at 60 Hz through `FramePacer`: exactly 500, settled within one frame after 400 ms, `onFramesNeeded(false)` fired, one display-link start.
- **W**: the web CI run.
  - Parity compares the motion fixture's summary between the wasm and native builds ("ink replay (page units)", max Δ 0).
  - The browser run uses real Chromium keyboard and CDP mouse input on both web renderers (WebGL 2, the default, and `?renderer=cpu`), each at device pixel ratios 1 and 1.25:
    - Five M presses about 50 ms apart give exactly 500, active 0, capacity 0, 5 completions, and frames stop.
    - Five N presses return to exactly 0.
    - A paused drag makes 0 rAF requests and 0 frames.
    - A still release does not move the tile.
    - A throw is caught mid-flight with no jump.
    - Two idle seconds after the motion make 0 rAF requests.

## Demonstration and API

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Movement, scaling, opacity and colour change with configurable duration and easing | pass | pass | pass | pass | MC `properties`; R (B, O, C in `motion.txt`); T:every_curve_hits_its_end_points_exactly, T:standard_curves_match_known_values |
| Animations run concurrently | pass | pass | pass | pass | MC overlap (5 concurrent contributions), R (move, scale, opacity, colour together) |
| Cancellation | pass | pass | pass | pass | MC `properties` (X freezes the value, `Cancelled` fires once); T:cancel_freezes_and_redirect_does_not_jump |
| Reversal | pass | pass | pass | pass | MC `reverse-mid-burst`; T:reverse_runs_back_along_the_same_curve |
| Redirection | pass | pass | pass | pass | MC (T mid-flight: no jump, then home); T:cancel_freezes_and_redirect_does_not_jump |
| Completion notification | pass | pass | pass | pass | `Track::advance` returns each `Completion` once; MC counts finished, returned and cancelled per case; W `finished` count |
| Drag, pause, release into eased or velocity motion, grab again without a jump | pass | pass | pass | pass | MC `drag-eased`, `drag-velocity`; R (drag, pause, throw, catch, fling); W (real mouse through CDP); T:fling_starts_at_the_release_velocity, T:grab_and_set_keep_the_presented_value |

## The overlap test and pass conditions

| Condition | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Five relative 100-unit moves at 0, 50, 100, 150, 200 ms, 200 ms each; sum at 400 ms exactly 500 | pass | pass | pass | pass | MC (`assert_eq!`, displacement 500.0 on every schedule); T:five_overlapping_moves_settle_at_exactly_500, T:same_values_at_any_frame_rate, T:late_frame_lands_where_it_should; S `"sum": 500` on the real clock; SW; W `sum` 500 |
| Settled state shows on the next repaint | pass | pass | pass | pass | MC `settled_ms`: 400 at 30/60/120 Hz, 402.78 at 144 Hz (the first frame after 400), 416 on the late schedule; S checks `settled_at >= finish` and the frame before `< finish`; SW within one 60 Hz frame |
| Controlled clock confirms intermediate positions and finish time across frame rates and late frames | pass | pass | pass | pass (W parity of the motion fixture, which includes a stall and 30, 60 and 144 Hz sections) | MC: max error against the independent curve sum is 5.7e-14 or less; values at 100, 200 and 300 ms are 62.916, 250, 437.084 on every rate that samples them; finish 400 ms everywhere |
| Repeated with reversed input | pass | pass | pass | pass | MC `*-reversed` (−500 exactly); W five N presses give 0 |
| Repeated with a burst lasting several seconds | pass | pass | pass | pass (W parity runs the same engine; MC is not run in wasm) | MC `burst-5s`: 250 presses, final displacement 0.0, 250 completions, peak 10 live, peak capacity 16, final capacity 0 |
| Finished contributions folded into settled state and storage released | pass | pass | pass | pass | MC `capacity` 0 after every case; T:long_burst_keeps_storage_bounded; R `capacity` in `motion.ink.json`; W `capacity` 0 |
| A paused drag stays still | pass | pass | pass | pass | MC drag (no frames, no movement while held); W "a paused drag stays still (0 rAF requests, 0 frames)" |
| Completion fires once, then frame requests stop | pass | pass | pass | pass | MC (5 completions, then 0 frames in 2 s); SW `onFramesNeeded(false)`; S then 2 idle seconds with 0 frames requested; W idle after motion 0 rAF |

## Every target

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| M0 re-run | pass | pass | pass | pass (parity max Δ 0 in every category) | Same CI jobs |
| M1 re-run (ink replays match) | pass | pass | pass | pass | R and S: pen, mouse and touch match; macOS app `replay pen/mouse/touch: ok`; W "ink replay (page units)" 0 |
| Input replayed | pass (R, S) | pass (R, S, app `replay motion: ok`) | pass (R, S) | pass (W parity of `motion.txt`) | `assets/replay/motion.txt` |
| Animation frame time | median 3.97 ms (p95 4.49, max 4.70; 19 frames); settled 403.9 ms after the first press | median 2.42 ms (max 10.21; 7 frames, see below); settled 423.0 ms | median 3.17 ms (p95 3.26, max 3.29; 21 frames); settled 416.7 ms | GL: median 0.4 ms at DPR 1 (25 frames) and 1.25 (25 frames), settled 434 / 429 ms from the first key. CPU: median 14.2 ms at DPR 1 (29 frames), 22.7 ms at 1.25 (22 frames), settled 502 / 606 ms | S `animation.frame_ms` (frame event, full CPU repaint and present); web `frame_ms` (queue drained to frame presented, headless Chromium with SwiftShader GL) |
| Input latency | M0 input median 3.86 ms; ink median 3.98 ms | M0 input median 3.30 ms; ink median 1.72 ms | M0 input median 3.13 ms; ink median 3.15 ms | GL: M0 input median 1.0 / 0.9 ms, ink median 0.8 / 0.9 ms. CPU: M0 input median 15 / 22.2 ms, ink median 14.5 / 25.3 ms (DPR 1 / 1.25) | S `input_latency_ms`, `ink_frame_latency_ms`; web PointerEvent and key handler to the drawn frame |
| Memory | RSS 33.6 MB | RSS 108.9 MB (winit demo, with the system frameworks) | RSS 34.7 MB | wasm heap 24.06 MB; JS heap 9.5 MB after motion (10.1 MB CPU at 1.25); GL resources 5.4 / 6.1 MB at DPR 1 / 1.25 | S `rss_mb`; web metrics |
| 0 frames in 2 idle seconds | pass | pass | pass | pass (0 rAF after motion, GL and CPU, DPR 1 and 1.25) | S `idle_frames_requested` 0; W `idle_raf_requests` 0 |
| CI publishes desktop apps, web ZIP and comparison files | pass | pass | pass | pass | Run links above |

## Hands-on rows (PENDING, for Devon)

| Check | Windows | macOS | Linux | Web | iPad |
|---|---|---|---|---|---|
| M pressed quickly five times: the tile glides +500 smoothly and stops cleanly | pending | pending | pending | pending | pending (hardware keyboard) |
| B, O, C, R, X, T look right (scale, fade, colour, reverse, cancel, redirect) | pending | pending | pending | pending | pending (hardware keyboard) |
| Drag the tile, hold still (it stays), release into a throw; grab it in flight with no jump | pending (mouse/touch) | pending (mouse/trackpad) | pending (mouse) | pending | pending (finger) |
| L switches eased and velocity release, and both feel natural | pending | pending | pending | pending | pending |
| Motion looks smooth at the display's own refresh rate (60/120 Hz ProMotion) | pending | pending | pending | pending | pending |

The iPad has no on-screen button for the motion keys in M2. It uses a hardware keyboard and finger drags. The iPad build runs in CI and the engine checks are the same as on macOS (SW).

## Departures and notes

- **macOS window smoke frame interval.** On the hosted macOS runner, `thread::sleep(16 ms)` between smoke frames slept much longer than asked (this run: interval median 40 ms, max 130 ms; an earlier run 97 to 147 ms), so the real-clock segment there saw only 7 frames. It still passed every check: exactly 500, settling on the first frame after the finish, 5 completions, capacity 0. The rate-independence evidence is MC's controlled clock at 30, 60, 120 and 144 Hz. The Apple app itself is driven by `CADisplayLink`, not by this loop.
- **Fling duration is rounded to whole milliseconds.** This keeps `ln`/`exp` differences between platform math libraries from changing the replayed result, so the motion fixture matches bit-for-bit across targets.
- **Replay frames come from the script.** The window host's fixture replay no longer delivers extra wall-clock frames. Frames come from the script's `frame` lines, on its clock, as they do in every other replayer.
- **Library surface.** The library adds only `anim` (`Easing`, `Animatable`, `Track`, `AnimationId`, `Outcome`, `Completion`, `Fling`). There is no scheduler, timeline or animation manager. Frame scheduling stays `Reply::next_frame`, and policy (durations, curves, keys, drag and release) stays in the demo.
