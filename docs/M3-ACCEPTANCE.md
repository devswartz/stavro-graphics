# M3 acceptance, per target

This file covers roadmap M3, "Viewport" ([ROADMAP.md](ROADMAP.md)). A milestone is complete only when **all four targets pass**. Each M3 item is listed below for every target, with the evidence behind each cell.

The same CI runs also repeat the M0, M1 and M2 checks unchanged. M0 web parity stays at maximum difference 0 in every category, all M1 ink fixtures and the M2 motion fixture still match, and the M2 motion check passes ([M0-ACCEPTANCE.md](M0-ACCEPTANCE.md), [M1-ACCEPTANCE.md](M1-ACCEPTANCE.md), [M2-ACCEPTANCE.md](M2-ACCEPTANCE.md)).

**Revision under test:** `9d34372`. This file and the roadmap note are added in the next commit, which changes documentation only.

**CI runs (all on this revision):**
- [Stavro Graphics M0 (Linux, Windows) 49737982276](https://github.com/devswartz/stavro-graphics/actions/runs/49737982276)
- [Stavro Graphics Apple (macOS, iPad) 49737982312](https://github.com/devswartz/stavro-graphics/actions/runs/49737982312)
- [web 49737982221](https://github.com/devswartz/stavro-graphics/actions/runs/49737982221)

Cell values:
- **pass**: a check ran in CI on that target and passed.
- **fail**: a check ran and failed.
- **pending**: needs a person with real hardware.
- **n/a**: the target has no such path.

## What is under test

The library adds one optional module, `stavro_graphics::viewport` (`src/viewport.rs`), built on the M2 `anim::Track` (no second animation core), and two events:

- **`Viewport`**: a page-to-view `Transform` (uniform scale plus offset) that the view owns. Each request is one *step*: the map `v -> anchor + g^e (v - anchor) + e * pan`, where `g` is the step's zoom factor and `e` its eased progress from the step's own `Track` contribution. The displayed transform is the settled transform with every running step applied in input order.
  - Immediate: `zoom_by`, `pan_by`, `scroll_by`, `set`.
  - Eased (duration and `Easing`): `zoom_easy`, `pan_easy`, `scroll_easy`, and the absolute destinations `animate_to`, `zoom_to_easy`, `scroll_to_easy`.
  - `fling` (inertial pan from a release velocity, the M2 `Fling`), `stop` (catch where it is shown), `advance(now)` returning `Completion`s, `transform`, `target`, `is_settled`, `to_page` / `to_view`, `visible(view)` (the page region shown).
- **`Event::Scroll`** (a discrete step: wheel notch, arrow key) and **`Event::PanEnd`** (a released pan with its velocity), beside the existing `Pan` and `Zoom`.
- `Track::share_of` and `Track::heading_of` expose one contribution's eased share, which the viewport needs to apply steps in order.

The composition rules are properties of `Viewport`:
- **Relative scroll and pan add displacement** (`e * pan`, in view units, also while zoomed).
- **Relative zoom multiplies, each about its own anchor, in input order.** While a step runs its anchor stays fixed, so a burst at one cursor keeps the document point under the cursor at every frame, not only at the end.
- **Absolute destinations retarget from the displayed state**: running steps freeze where they are shown and one step runs from there.
- **Fractional input and timestamps are preserved**: each zoom sample keeps its own factor, anchor and time; hosts never merge them.

### How exact is 1.1^5

A finished step applies its factor itself (never `g^1.0` through `powf`), and finished steps fold into the settled transform in input order. Five ×1.1 zoom-ins from 100% therefore land on the floating-point product `((((1 × 1.1) × 1.1) × 1.1) × 1.1) × 1.1 = 1.6105100000000008` **bit for bit** on every target and frame schedule. That differs from 1.61051 by 6.7e-16 (3 ulps). The cursor's document point is fixed to within 1e-9 view units on every frame (measured: 0 in the controlled-clock check, below 3e-13 in the window and browser runs). The display rounds it to 161.051%.

Real ctrl-wheel input in a browser carries `deltaY` as a float32-rounded number, so five browser wheel samples give `exp(-deltaY/100)` factors that are each within 1e-8 of 1.1; the browser check asserts the result equals the product of the factors the page received to 1e-12 (161.0510% either way). The exact-product check on the web uses the same input queue with exact factors.

### Navigation policy (the demo, `demo/src/interact.rs`)

| Input | Effect |
|---|---|
| `Zoom` (Ctrl + wheel, trackpad magnify, touch pinch) | Relative zoom about the sample's anchor, eased over 200 ms ease-out |
| `Scroll` (wheel notch), arrow keys (40 view units) | Relative scroll, eased over 200 ms |
| `Pan` (drag, trackpad two-finger scroll) | Immediate: the content follows the fingers |
| `PanEnd` | Inertial pan from the release velocity (decay rate 4/s, rest 20 units/s) |
| `+` / `=`, `-` | Zoom ×1.1 / ÷1.1 about the view centre, eased |
| `0` | Absolute: back to 100% at the page origin, eased |
| `Z` | Absolute and immediate: toggle 100% / 125% (the M0 shortcut) |
| `I` | Switch zoom and scroll between eased and immediate |
| A contact going down while a fling runs | Catches it where it is shown; that tap does not select |

Scale stays within 25% and 800%. The shared pointer router (`demo/src/pointers.rs`) turns an unclaimed one-finger drag into `Pan` and its release into `PanEnd` (from the M1 `VelocityTracker`), and two unclaimed contacts into a pinch (`Pan` by the midpoint motion, then `Zoom` about the midpoint). The chart draws only the text runs that meet `Viewport::visible(view)`.

### Host input

| Host | Zoom | Scroll | Pan and inertia | Keys |
|---|---|---|---|---|
| winit (Windows, Linux, macOS demo) | Ctrl + wheel (line: 1.1 per notch; pixel: per point), trackpad `PinchGesture` (`1 + delta`, cursor anchor), touch pinch through the router | `LineDelta` → `Scroll` (40 per line, Shift swaps axes) | `PixelDelta` → `Pan`; touch drag → `Pan` + `PanEnd` through the router | arrows (repeat), `+ - 0 I Z` |
| web | ctrl-wheel (also how browsers report a trackpad pinch) → `exp(-deltaY/100)` at the pointer; two-finger touch through the router | `deltaMode` 1 or 2 → `Scroll` (40/3 per line, 400 per page) | pixel wheel → `Pan`; touch drag → `Pan` + `PanEnd` | arrows (repeat), `+ - 0 I Z` |
| macOS app (AppKit) | `magnify(with:)` → `1 + m` at the cursor | non-precise `scrollWheel` → `scroll` (40 per line) | precise `scrollWheel` → `pan`, including macOS's own momentum phase | arrows (repeat), `+ - 0 I Z` |
| iPad (UIKit) | `UIPinchGestureRecognizer` ratios at its focal point | n/a (trackpad scroll arrives as a pan) | `UIPanGestureRecognizer` → `pan`, `.ended` → `panEnd(velocity(in:))`; a touch-down catches the glide | hardware arrows, `+ - 0 I Z` |

## Evidence names

- **T:name**: a Rust test run by `cargo test --workspace --locked` in every Rust CI job. The viewport unit tests are in `src/viewport.rs`, and the whole suite runs as `viewport_check_passes` in `demo/src/viewport_check.rs` and through the FFI in `ffi/tests/engine.rs`.
- **VC**: `--viewport-check`, the M3 acceptance run on a controlled clock with frames delivered only while the view asks (`demo/src/viewport_check.rs`). It prints a JSON report and exits 1 on any failure. CI runs it from the packaged binary on Windows (`scripts/windows.ps1`), Linux (`scripts/linux.sh`) and macOS (`scripts/macos.sh smoke`), from the AppKit app through the FFI (`"Stavro Graphics M0" --viewport-check` in `scripts/macos.sh package`), and inside the wasm build in Chromium (W). Its sections:
  - **five_zooms**: five ×1.1 zooms over "lamp", 50 ms apart, 200 ms each, at 30, 60, 120 and 144 Hz and on a late-frame schedule (jitter, a 283 ms stall, dropped frames). Scale `==` the sequential product, anchor drift 0, settled on the first frame at or after 400 ms (400 / 400 / 400 / 402.778 / 416 ms), then 0 frames requested.
  - **continuous**: a pinch-like stream (fractional factors, a moving anchor, a sample every 7 ms for 0.5 s, several per frame). On every rate the last step finishes exactly 200 ms after the last sample and the view settles on the first frame after that (202.7 ms at 30/60/120 Hz, 204.1 ms at 144 Hz), at exactly the state of applying the same requests immediately.
  - **anchors_and_reversal**: in at A, out at B, in at C, out at A while earlier ones still ease. Every frame equals an independent in-order application of each step's eased share (worst 2.1e-13), and the end equals the immediate application (difference 0).
  - **scroll_while_zoomed**: at 200%, three 40-unit scrolls move 120 view units = 60 page units, also when mixed with an easing zoom.
  - **agreement**: on each of 60 frames of a zoom plus scroll animation, the selection highlight (ink), the word's glyphs (text) and the hit test agree (error 0); 49 clicks at drawn word positions select the drawn word, including 7 where the destination transform would have selected a different word; a pen stroke made mid-animation is drawn exactly under the pen (error 0).
  - **fling**: a one-finger throw glides, a finger down catches it where it is shown (the tap selects nothing), then 0 frames.
  - **absolute**: `0` mid-zoom retargets from the displayed state (jump 0) and lands on exactly (24, 24, 1).
  - **immediate**: `I` mode applies the same five zooms with 0 frames, at the same exact scale.
  - **culling**: at 300%, 3 of 14 text runs are drawn and every visible word is among them.
- **R**: `--replay-check`. A fifth fixture, `assets/replay/viewport.txt`, replays zooms at changing anchors, reversal, scrolls while zoomed, `0`, `I`, `Z`, a pinch and a fling with its catch, as recorded input lines with `frame` lines, compared with `viewport.ink.json`.
- **S**: the winit window smoke run (`--smoke`). It replays all five fixtures through the window host's own input path. On the **real clock** it then sends five ×1.1 zooms 50 ms apart at a word's position, with frames only while the view asks, and checks scale `==` 1.1^5, anchor drift < 1e-9, and settling on the first frame at or after the last sample + 200 ms; then three arrow-key scrolls of exactly 120. It prints a `navigation` line, then the two idle seconds.
- **SW**: Swift package tests against the real engine: `testViewportCheckPassesThroughTheEngine` (VC through the FFI); `testFiveMagnifySamplesSettleExactly` drives `ChartController` with `Magnify` samples and 120 Hz display-link ticks (1.1^5, focal point held, the link stops on the first tick after 200 ms past the last sample), a wheel notch and an arrow (80 units), and a pan release that glides until a touch-down catches it; `testPinchStepsReachTheEngineInOrder` (eased); `testScrollInputPansPreciseAndScrollsNotches`.
- **W**: the web CI run (`web/parity/run.mjs`, section 6), on both renderers (WebGL 2, the default, and `?renderer=cpu`), each at device pixel ratios 1 and 1.25, with real Chromium input through CDP and Playwright:
  - VC passes inside the wasm build; every five_zooms scale is exactly 1.1^5.
  - Five ctrl-wheel events 50 ms apart at one cursor: 161.0510%, cursor drift below 3e-13 CSS px on every sampled state while easing, eased over 24 to 33 frames.
  - `0` returns to exactly 100%; five exact `zoom … 1.1` lines through the page's input queue give `1.6105100000000008` with the cursor's point kept.
  - Three ArrowDown presses while zoomed scroll exactly 120 CSS px; a pixel wheel pans 60 at once.
  - A two-finger touch spread from 100 to 200 CSS px zooms to exactly 200% about the midpoint (drift below 4e-13).
  - A one-finger flick glides; a touch-down catches it and it stays; the selection is unchanged.
  - Two idle seconds: 0 `requestAnimationFrame` requests and 0 frames.
- **P**: web parity (`web/parity/diff.mjs`): the viewport fixture's summary from the wasm and native builds ("ink replay (page units)") differs by 0.

## Demonstration and API

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Optional viewport with immediate and eased scroll, pan and zoom | pass | pass | pass | pass | `stavro_graphics::viewport`; VC `immediate`, `five_zooms`, `scroll_while_zoomed`; T (viewport unit tests) |
| `scroll_easy`, `pan_easy`, `zoom_easy` (and absolute `animate_to`, `zoom_to_easy`, `scroll_to_easy`) with a duration and an easing | pass | pass | pass | pass | T; VC `absolute`; R |
| Keyboard | pass | pass (winit demo and AppKit app) | pass | pass | S arrows; W ArrowDown and `0`; SW arrow; R |
| Wheel | pass | pass | pass | pass | winit `LineDelta`/`PixelDelta`; W ctrl-wheel and pixel wheel; SW `ScrollInput` |
| Trackpad (precise scroll, pinch) | pending (hands-on) | pass (SW magnify samples) | pending (hands-on) | pass (W ctrl-wheel is the browser's pinch encoding) | hosts map native events; hands-on rows below |
| Touch, including focal-point pinch zoom | pass (router, VC, R) | n/a on macOS; iPad: pass (SW), hands-on pending | pass (router, VC, R) | pass (W two-finger spread) | `demo/src/pointers.rs`; R `viewport.txt` pinch |
| Inertial panning (reusing `VelocityTracker` and `Fling`) | pass | pass | pass | pass | VC `fling`; R; SW; W flick and catch |

## Composition rules and pass criteria

| Condition | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Relative scroll and pan add displacement | pass | pass | pass | pass | VC `scroll_while_zoomed` (120 view units = 60 page units at 200%); S `scrolled` 120; W arrows 120 |
| Relative zoom multiplies, each about its own anchor, in input order | pass | pass | pass | pass | VC `anchors_and_reversal` (worst frame 2.1e-13); T |
| Absolute destinations retarget from the displayed state | pass | pass | pass | pass | VC `absolute` (jump 0, exact landing); W `0` |
| Fractional input and timestamps preserved when hosts coalesce repaints | pass | pass | pass | pass | VC `continuous` (7 ms samples, several per frame, equal to immediate application); W five wheel samples at their own times; SW `zoom([ZoomStep])` ordered |
| Five 10% zoom-ins at one cursor finish at 161.051% with the same document point under the cursor | pass (S 1.6105100000000008, drift 2.3e-13) | pass (S 1.6105100000000008, drift 1.6e-13; SW) | pass (S 1.6105100000000008, drift 2.5e-13) | pass (W 1.6105100000000008 exact lines; 161.0510% from real wheel, drift < 3e-13) | VC `five_zooms` on 5 schedules, `scale == 1.1*1.1*1.1*1.1*1.1` |
| With 200 ms easing, continuous input settles 200 ms after the last sample | pass (S settle 202.1 ms after the last zoom, real clock) | pass (S 204.2 ms; SW 120 Hz ticks) | pass (S 217.9 ms, real clock on a shared runner) | pass (VC in wasm: 202.7 / 202.7 / 202.7 / 204.1 ms) | VC `continuous` at 30/60/120/144 Hz, `five_zooms` on the late-frame schedule (416 ms = the first frame after the 283 ms stall). The step finishes exactly 200 ms after the last sample; the settled frame is the first frame at or after that |
| Tests: changing anchors | pass | pass | pass | pass | VC `anchors_and_reversal`; R |
| Tests: reversing direction | pass | pass | pass | pass | VC `anchors_and_reversal` (in, out, in, out); R |
| Tests: scrolling while zoomed | pass | pass | pass | pass | VC `scroll_while_zoomed`; W arrows at 161% |
| Tests: selecting text through the displayed transform | pass | pass | pass | pass | VC `agreement` (49 clicks, 7 where the destination would differ) |
| Ink, text and hit regions agree throughout | pass | pass | pass | pass | VC `agreement` (highlight error 0, pen error 0 on 60 frames) |

## Every target

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| M0 re-run (parity Δ = 0) | pass | pass | pass | pass (every category 0.00e+0, PARITY OK) | Same CI jobs |
| M1 ink replays | pass | pass | pass | pass | R and S pen, mouse, touch; macOS app `replay …: ok`; P |
| M2 motion checks | pass | pass | pass | pass | `--motion-check`, R `motion.txt`, S animation, W motion section |
| Recorded input replayed | pass (R, S) | pass (R, S, app `replay viewport: ok`) | pass (R, S) | pass (P of `viewport.txt`) | `assets/replay/viewport.txt` |
| Navigation frame time | median 6.19 ms (p95 7.47, max 7.98; 26 frames) | median 5.76 ms (max 6.63; 7 frames, see notes) | median 5.73 ms (p95 6.05, max 6.21; 27 frames) | GL: median 1.5 / 1.7 ms (32 frames each). CPU: median 15.1 / 23.2 ms (33 / 24 frames). DPR 1 / 1.25 | S `navigation.frame_ms` (full CPU repaint and present); W `zoom_frame_ms` (headless Chromium, SwiftShader GL) |
| Input latency | median 5.07 ms (max 8.12) | median 2.86 ms (max 5.89) | median 5.02 ms (max 5.82) | GL: median 4.4 / 3.9 ms. CPU: median 24.2 / 33.4 ms (DPR 1 / 1.25) | S `input_latency_ms`; W input event to drawn frame (see notes on the maximum) |
| Memory | RSS 40.7 MB | RSS 116.1 MB (winit demo, with the system frameworks) | RSS 35.1 MB | wasm heap 25.25 MB; JS heap 9.5 MB (10.7 MB CPU at 1.25) | S `rss_mb`; W metrics |
| 0 frames requested in 2 idle seconds | pass | pass | pass | pass (0 rAF, 0 frames; GL and CPU, DPR 1 and 1.25) | S `idle_frames_requested` 0; VC `idle_frames` 0 per case; W |
| CI publishes desktop apps, web ZIP and comparison files | pass | pass | pass | pass | Run links above |

## Hands-on rows (PENDING, for Devon)

| Check | Windows | macOS | Linux | Web | iPad |
|---|---|---|---|---|---|
| Ctrl + wheel five notches over a word: it grows smoothly to ~161% and stays under the cursor | pending | pending | pending | pending | n/a |
| Trackpad pinch zooms about the fingers, smoothly, with no drift | pending (precision touchpad) | pending (magnify) | pending (touchpad, Wayland/X11) | pending (ctrl-wheel pinch) | pending (two-finger pinch) |
| Wheel notches and arrow keys scroll in eased 40-unit steps; holding an arrow keeps scrolling | pending | pending | pending | pending | pending (hardware keyboard) |
| Trackpad two-finger scroll follows the fingers; macOS momentum feels native | pending | pending | pending | pending | pending |
| Touch drag pans; a flick glides and a finger down stops it without selecting | pending (touch screen) | n/a | pending (touch screen) | pending (phone or tablet) | pending |
| `+`, `-`, `0`, `I`, `Z` behave as listed; selecting words while zoomed and mid-animation picks the word under the pointer | pending | pending | pending | pending | pending (hardware keyboard) |
| Motion looks smooth at the display's own refresh rate (60/120 Hz) | pending | pending | pending | pending | pending (ProMotion) |

## Departures and notes

- **Pan is immediate; zoom and scroll ease.** The roadmap allows either per input. Direct manipulation (a drag, a trackpad scroll) follows the fingers with no lag, and its release continues as an inertial fling. Zoom samples, including each pinch sample, ease over 200 ms about their own anchors, which is what the 1.1^5 and 200 ms settle criteria test. `I` switches zoom and scroll to immediate.
- **Native momentum is kept.** macOS delivers its own momentum scroll events after a trackpad lift; they keep arriving as precise pans (the native inertia, stopped by touching the trackpad), so the demo's fling is not added on top. Browsers expose no momentum phase, so the same applies to a trackpad on the web. The demo's own `PanEnd` fling serves touch drags on every target and the iPad pan recognizer.
- **Browser wheel deltas are rounded.** Chromium passes `deltaY` through float32 and divides CDP wheel deltas by the device pixel ratio. The browser check therefore dispatches `-100 ln 1.1 × dpr` and compares against the product of the factors the page actually received; the exact-product check on the web goes through the same input queue with exact factors. Chromium also reports integer client coordinates, so the anchor checks use the position the page observed.
- **Browser summaries are unrounded.** The `viewport-summary` test hook reports the displayed transform at full precision (the replay fixture summary rounds to 1e-3 / 1e-6 so every target prints the same digits).
- **macOS window smoke frame interval.** As in M2, `thread::sleep` between smoke frames sleeps much longer than asked on the hosted macOS runner (interval median 114.5 ms), so the real-clock segment saw 7 frames. It still settled 204.2 ms after the last zoom at exactly 1.1^5. Rate independence is VC's controlled clock; the app itself is driven by the display link (SW at 120 Hz).
- **Web input latency maximum.** The medians are a few milliseconds on GL. Each run also has one outlier of about 200 to 216 ms on both renderers. Its cause is **not established**; it is close to the 200 ms ease, which suggests one sample is measured to the end of an animation rather than its first frame. The medians are the figures to compare across targets; M10 owns latency budgets.
- **Linux settle 217.9 ms.** On the real clock the settle frame is the first frame at or after last + 200 ms; with ~22 ms frame intervals on the shared runner it landed 17.9 ms later. The criterion itself (finish exactly 200 ms after the last sample, settle on the next frame) is checked on the controlled clock.
- **Library surface.** The library adds `viewport` (`Viewport`), `Event::Scroll`, `Event::PanEnd`, and `Track::share_of` / `Track::heading_of`. There is no input manager, gesture recognizer or navigation policy in the library: keys, step sizes, durations, curves, limits, the eased/immediate switch, flings and catching live in the demo.
- **Visible-region rendering.** The roadmap title mentions it; the chart skips text runs outside `Viewport::visible(view)` (VC `culling`). Damage-region repaint stays in M10.
