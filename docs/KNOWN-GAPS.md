# Known gaps

Logged, not fixed in M0.

## Decide before real notation (M4, M8) or a release

- **Verovio is LGPL-3.0.** It is the candidate for real notation (M4 vector paths, M8 typography)
  (`verovio` / `verovio-sys` 0.3.6, vendored C++). A static link into the
  iPad app (TestFlight / App Store) brings LGPL section 4 relinking
  obligations: ship object files or the app source so users can relink. The
  repository is public, so this is doable, but it needs a deliberate
  decision. The alternative is to keep Verovio outside the app and ship
  pre-rendered SVG assets. iOS is not a listed target of the bindings, so it
  would also be our own cross-compile. Until decided, the M0 noteheads stay
  hand-placed from Bravura anchors.

## Other gaps

- **Input methods, per host.** Every host composes text in the card through
  its native text system ([SCREEN-READERS.md](SCREEN-READERS.md) lists the
  checks by hand; none has been run). What is still missing:
  - **Windows and Linux winit window:** winit gives no access to the text
    around the caret, so an input method cannot reconvert text that is
    already committed.
  - **iPad:** no loupe, edit menu or spelling marks. The edited line is panned
    out from under the keyboard only as far as the page scrolls.
- **The chart and FFI crates are not fully documented.** The library crates
  (`stavro-graphics`, `-host`, `-skia`) and the demo, web and Windows menu
  crates document every public item and warn on a missing one. Two
  unpublished crates still lack rustdoc:
  `stavro-graphics-chart` (487 public items, and 5 rustdoc link warnings) and
  `stavro-graphics-ffi` (167 items, and 2 link warnings). Doc comments on the
  FFI also appear in the generated Swift bindings. So
  `cargo doc --workspace --no-deps` passes with those warnings, and fails if
  `RUSTDOCFLAGS="-D warnings"` covers the whole workspace.
- **No hyphenation (M8).** The roadmap row mentions hyphenation; M8 breaks
  lines at ICU line-break opportunities (UAX #14) only, through SkParagraph.
  Hyphenation needs dictionaries per language and a soft-hyphen policy in
  the `TextMeasure` facade.
- **Korean `keep-all` can break a line early.** The lyrics and the text card
  keep Korean words whole (`WordBreak::KeepAll`). A line that also holds a
  word with a hyphen can break slightly before it is full.
- **No synthesised key repeat on iPad (M8).** UIKit's `pressesBegan` gives
  one press per key; repeat for a held hardware arrow or Backspace key is not
  synthesised. The Mac and the other hosts repeat named editing keys.
- **Ctrl+letter is not typed on macOS (M8).** The shared Swift `TextKey`
  rules drop Control combinations (they are Emacs bindings in Cocoa text
  views, which the card does not implement); Cmd is the shortcut modifier.
- **Text caret and selection reach only some screen readers (M11).** The
  rich-text blocks are text inputs on every host, with their value. The caret
  and selection are native text ranges on macOS (`AXTextArea` value and
  selected range), in GTK (`GtkAccessibleText`) and on Windows (AccessKit text
  runs, UI Automation's Text pattern). The Windows ranges are tested through
  AccessKit's own reader on Linux, and `scripts/windows-uia.ps1` reads the
  text, caret and selection of one left-to-right block, and CI run 51452670888
  (cb543e5) judged that Text pattern on Windows; no screen reader has read
  them yet. On the web the textbox's `aria-description` names the caret
  and selection in words, not as a DOM selection. On iPad the element has the
  value, but VoiceOver cannot move by character in it.
- **Selection by long press and handles (M8).** Touch places the caret by
  tap and drags it by starting on the caret; there is no long-press word
  selection, loupe or pair of selection handles yet. Pencil follows the
  pointer path (like the mouse).
- **Selection switches abruptly.** Clicking a different word starts that
  word's highlight from zero and drops the previous one at once; only
  toggling the same word fades out.
- **Wrapped lines reserve a chord row** even when they carry no chord.
- **Apple hosts render on the CPU and present the whole view.** A repaint
  rasterises only what changed, but copies the full frame at the backing
  scale and swaps the layer contents, and a scroll or zoom changes all of it.
  `ChartController.workSummary` reports the draw time and the work counters.
  Graphics card drawing on the Mac and iPad is not measured or included.
- **The PDF rasterizes filtered layers.** On the M5 page (page 3), a layer
  with a soft mask or a shadow is written by SkPDF as an image with an
  `/SMask`, at 288 dpi (`stavro_graphics_skia::pdf::RASTER_DPI`); text and
  shapes outside such layers stay vector. The board keeps its page text
  vector by casting the page's shadow from the paper rectangle alone. The
  offscreen caches are never printed: print draws every view directly.
- **Desktop GPU is proven only on a software GL in CI.** The Windows and
  Linux windows render with Skia Ganesh over OpenGL (falling back to the
  CPU). CI runs that path on Mesa llvmpipe. One real Windows driver has been
  measured (NVIDIA RTX A2000, 2026-12-26: M11 GPU cold create missed 500 ms in 2
  of 4 runs on the later build and passed in 14 later runs, and in 6 of the next build, whose reports time each step; it missed once more later, 560.3 ms in 13 runs of that build, and in 2 of 3 runs of `b5601b1` on 2026-12-28, 552.41 and 720.27 ms; most of the time is starting the GL display, and why some launches are much slower is not known.
  Loading the driver on a second thread was tried there and taken out: the cold create was about 15 ms shorter, but the
  first frame came 27 to 54 ms later. Neither build missed 500 ms in 48 GPU launches each, so the rare misses (5 of 55
  launches recorded before) remain unexplained; the reports now time the start-up in finer steps, to show which one is slow at the
  next miss. What holds the main thread up while the driver loads is an open question, to be answered before the window is prepared
  meanwhile or the context made on a thread ([COLD-CREATE.md](COLD-CREATE.md#open-question-what-holds-the-main-thread-up)); M10 peaked at 196.36 MB on the earlier one,
  over the judged 192 MB, [DESKTOP-GPU.md](DESKTOP-GPU.md#real-gpu-run-2026-12-26));
  **a first launch, with a cold driver shader cache, fails the judged 192 MB in 8 of 9
  launches** (up to 198.09 MB; later launches peak near 130 MB,
  [DEVICE-RESULTS.md](DEVICE-RESULTS.md#first-launch-driver-shader-cache-cold-against-warm);
  drawing early and replacing the GL context were measured there on 2026-12-27 and do not help;
  without a copy of the bundled fonts and with each asset in the program once, 9 of 9
  cold launches pass at up to 187.04 MB, and built for size as well at up to 176.77;
  Windows' own peak is then up to 182.84, under the 189 MB aimed at. Why the build for
  size helps is not known, and it is measured on this one card only:
  [FIRST-LAUNCH-MEMORY.md](FIRST-LAUNCH-MEMORY.md#results-of-the-third-comparison-2026-12-27);
  **on 2026-12-31 cold launches on the same card were over the limit again**, at up to
  192.76 MiB against 192. The limit stays, this is a known gap, and the cause is not proven:
  [Cold launches again](FIRST-LAUNCH-MEMORY.md#cold-launches-again-2026-12-31));
  other drivers, vsync feel and
  multi-monitor scale changes are hands-on rows ([DESKTOP-GPU.md](DESKTOP-GPU.md)).
  The winit demo on macOS stays on the CPU (Metal is the Apple hosts' task).
  On llvmpipe the M11 shell on `--renderer=gpu` misses the shell budgets:
  - Windows: frame p95 and p99, warm and cold create, and memory growth.
  - Linux: memory growth.

  The cause was a fresh GL context per window. The windows now share one, and
  the shell passes on Linux llvmpipe locally and in CI. On Windows llvmpipe only
  the cold create still misses, in most runs (653.87 ms on `99b97b1`, of which
  the first present took 442.65; on `e1bc20f`, M0 run 52298517302, 611.21 and
  614.14 in its two reports, of which the first present took 431.33 and 432.86).
  It is informational: the judged Windows M11 run is the CPU
  fallback, which passes. Results on other real devices are pending
  ([DEVICE-RESULTS.md](DEVICE-RESULTS.md)).
- **No test resets a real GL driver on the desktop.** A real reset is detected
  where the driver supports robustness: every present asks it
  (`glGetGraphicsResetStatus`), and a reset is handled as a lost context. The
  tests ask Mesa llvmpipe, which answers that nothing happened, and inject the
  reset statuses; or they abandon Skia's `DirectContext`. Where the driver
  has no robustness, the check is unavailable (`reset_check` in the smoke
  reports says why) and a reset shows only when making the context current,
  presenting or Skia fails. A window that draws nothing notices a reset at
  its next frame.
- **A host's own GL context is not noticed.** If a host makes one current, which
  can be a safe call, while a `GlWindow`'s surface or image is used or dropped,
  the renderer calls GL in the wrong context: undefined behaviour
  ([DESKTOP-GPU.md](DESKTOP-GPU.md)).
- **Repeated GPU resets are not counted.** A window whose new GL context is
  lost in its first frame goes on with the CPU (`auto`). If each new context
  first presents a frame and is reset later, every reset makes another new
  context, without a limit. Only a driver that keeps reporting real resets can
  cause this.
- **Desktop context loss is judged only on a software GL in CI.** CI judges it on
  Mesa llvmpipe on Linux and Windows: the M0 window's `--smoke` losses and CPU
  fallbacks, three shell windows sharing a lost context, and the loss rows of
  `--renderer=gpu --perf-check`
  ([DESKTOP-GPU.md](DESKTOP-GPU.md#what-ci-runs)). The memory budgets of the
  GPU suite are not judged (below). No real GPU has run any of it in CI. By hand, the M0
  window's `--smoke` losses and the shell's loss rows pass on one real GPU
  (NVIDIA RTX A2000); no driver was reset there either.
- **The web test does not judge create and dispose times.** It records them.
  On `afa65e6` the WebGL dispose median was 57 ms against a 50 ms budget,
  measured with the test driver's round trips. The page's `?device-check`
  judges them inside the page.
- **Offscreen caches on Apple are CPU raster.** The Apple hosts render
  through the CPU raster surface, so their board caches are raster images
  too (no GPU, nothing to read back). WebGL 2 keeps its caches as textures
  on the same context.
- **Ink is not printed.** The PDF sheet is built from a fresh chart, so
  Pencil ink and the current zoom/pan are not part of the export; it always
  prints the fixed comparison sheet.
- **The iPad app target is built only in CI.** Without an iOS platform
  runtime, Xcode 26.3 offers no iOS destination and `actool` refuses the asset
  catalog. Locally the Swift package and the app sources are checked against
  the iPhoneOS SDK instead (`docs/APPLE.md`).
- **No native print on Windows or Linux (M9).** The winit host has no print
  dialog; on those targets the page is printed from the exported PDF
  (`--print-check <dir>`) in the system's PDF viewer at Actual size. The
  macOS and iPad apps print the same PDF bytes natively (`PDFDocument`,
  `UIPrintInteractionController`) from an explicit Print button. A Win32
  (`PrintDlgEx` and XPS) or GTK print path would be a host-only addition.
- **The M9 page is one page, not a paginator (M9).** The annotated page is a
  fixed 522 × 720 pt content box centred on Letter or A4. There is no flow of
  long content across pages, user-set margins or a scale-to-fit control in
  the app; the preview's zoom only moves the view, and the native dialogs'
  own scaling options apply when printing. The M0 PDF sheet remains the
  multi-page export.
- **The M9 page's ink is the committed set (M9).** The page prints the
  annotations in `assets/print/annotations.txt`, so every target draws the
  same strokes; ink drawn live in the app is not added to it (as with the
  M0 sheet above).
- **Damage-region repaint covers the CPU hosts on Linux, Windows and the
  web only.** Replies say what to repaint, and the winit windows, the GTK
  area and the web canvas repaint only that on their CPU renderers
  ([ROADMAP.md](ROADMAP.md), "Repaint less"). The GPU renderers
  (unless asked for partial frames, see `GlSurface::paint`), the macOS
  and iPad apps and the FFI still draw every frame whole. So do zooms,
  scrolls and the moving cards everywhere, because their replies ask for
  the whole view. The M10 suite draws whole frames on purpose, so its
  numbers still judge a full frame.
- **A real memory peak can still be missed, except in the demo on Windows.**
  The M10 suite reads the process's memory every 10 frames and at the end of
  each run, so `peak_rss` does not see a peak between two readings. How much it
  missed on an RTX A2000 on 2026-12-27: in the 36 cold launches of the first
  comparison Windows had counted 6.01 to 6.03 MB more, and 5.57 to 6.07 MB in
  the 60 of the two comparisons after it. Warm it was 6.00 to 6.97 MB. The
  likely cause is the suite's own screenshot before the context loss, right after
  the last reading of run 1: 3 MB of pixels and probably a copy in the driver.
  - **Closed on Windows:** `--perf-check` also judges the peak Windows itself
    counted, at the same 192 MB, as `peak_rss_os`
    ([M10-BUDGETS.md](M10-BUDGETS.md#the-systems-own-peak-added-2026-12-27)).
    It covers the process's whole life, the suite's screenshot included, so it
    can fail for memory that an ordinary launch never uses.
  - **Open on Linux:** the kernel's `VmHWM` is reported and not judged. It is an
    approximate count and can be below the largest sample, so the Windows rule
    does not carry over as it is.
  - **Open on macOS and iPad:** no such figure is read. It needs `unsafe` calls.
  - **Open for the `first_launch` example:** its suite does not have the new
    check. `scripts/first-launch.py` records Windows' figure from outside.
  - The new check has run on one real card, an RTX A2000, on 2026-12-28: six GPU
    runs at 125.71 to 179.48 MB and four CPU runs at 132.03 to 132.63 MB, all
    passing ([DEVICE-RESULTS.md](DEVICE-RESULTS.md#windows-desktop-pc-2026-12-28-b5601b1)).
    Other cards have not run it, and neither has a launch with no console.
- **Desktop M10 and the judged M11 Windows run measure the CPU path.** The
  GPU renderer is merged (Windows and Linux winit windows and the M11
  Windows shell, [DESKTOP-GPU.md](DESKTOP-GPU.md)), but the judged
  `--perf-check` is the CPU renderer into softbuffer. The M10 desktop budgets
  and results are for that path. `--renderer=gpu --perf-check` runs the suite
  on the GPU: on llvmpipe its speed passes, and its peak memory (about 420 MB
  against 192) and growth (about 55 MB against 8) do not, because a software driver
  keeps textures in the process's memory. On an NVIDIA RTX A2000 the peak is
  196.36 MB on one build (over the judged 192 MB, so that run fails)
  and 129.50 to 141.84 MiB on a later one, with growth under 1 MB; first launches
  usually go over 192 (above). The judged M11
  Windows shell runs on `auto`, which on the runner's GDI GL is the CPU
  fallback; the shell on Mesa llvmpipe is an informational CI step. Only the context
  loss rows of those GPU runs are judged.
- **Apple resource loss is CPU-only (M10).** The Apple hosts render on the
  CPU through the FFI (see above), so there is no GPU context to lose. The
  app's `--perf-check` exercises the same purge-and-recreate path as the
  desktop. A real Metal or GL context loss is untested until an Apple GPU
  renderer exists. On iPad a memory warning purges the engine's caches
  (`ChartEngine::purge`: cached page images, the open document's layouts and
  Skia's global caches), and an iOS Simulator test posts the notification.
  A warning under real memory pressure on an iPad is untested. A closed
  document keeps its cached layouts, and the window's frame surface is
  kept. On macOS, `ChartNSView` purges the same way on a memory-pressure
  warning or critical event. Its test calls the handler; no test raises real
  pressure, so delivery of the event is untested.
- **Web GL performance is measured on SwiftShader (M10).** CI has no GPU,
  so the WebGL 2 numbers measure the GPU code path running on the CPU.
  Frame time includes a wait for the GPU per frame (Skia's sync plus a
  one-pixel read, because WebGL's `finish` does not block), so GPU work is
  counted rather than deferred. Pages for the page cache are rastered on the
  CPU and uploaded as textures under WebGL; on a real GPU, rendering them
  through Ganesh may be faster, which is unmeasured. One real GPU and display has been
  measured (RTX A2000, Windows, Chrome for Testing 159, 2026-12-26): frame
  1.5 / 21.8 / 33.4 ms, inside the budgets
  ([DEVICE-RESULTS.md](DEVICE-RESULTS.md#browser-on-the-same-pc-2026-12-26)).
  Other GPUs and browsers are unmeasured.
- **The web GL median depends on the runner's CPU (M10).** SwiftShader
  runs the GPU work on whichever CPU the hosted runner draws. Before the
  overdraw cuts, the median was 9.9 to 14.2 ms on most SKUs but missed the
  16 ms budget on an AMD EPYC 7763 (16.6 ms) and an Intel Xeon Platinum
  8573C (16.8 ms). Two overdraw cuts lowered it on each SKU measured again,
  for example the 8573C from 16.8 to 14.5 ms, the 7763 from 16.6 to 15.1 ms
  and the Xeon 6975P-C from 12.6–12.9 to 10.9 ms. The 8573C later
  missed again (16.3 ms) and an Intel Xeon Platinum 8370C did too
  (16.7 ms). A third cut, in the page turns, lowered the median from about
  10.5 to 7.8 ms on the development machine: a turning sheet no longer has
  the pages under it drawn, and the back of an upright fold is plain rects
  instead of masked paths. `chart/tests/fill.rs` bounds the pixels a frame
  fills, without a clock. The hosted SKUs are not measured again yet, and
  a slower one can still miss. Such a miss stays a FAIL: the message names
  the CPU and core count, and the summary prints it. The budget and the
  judged metric are unchanged. See "Two flaky misses on 56b5e46" in
  [M10-ACCEPTANCE.md](M10-ACCEPTANCE.md).
- **A build in CI fails when GitHub cannot be reached.** `skia-bindings` fetches
  its prebuilt library while it builds. In Packages run 52298517356 (`e1bc20f`)
  the job "API compatibility" could not connect to github.com for it (curl
  error 28 after 136 s), nor to codeload.github.com for the source it tries
  next (135 s). `stavro-graphics-host` was therefore not compared with its
  baseline on that commit, and the job failed. Nothing was compared wrongly
  and nothing passed by it. The build does not try such a download again.
- **Closed: the web GL growth check sometimes failed on unchanged code
  (M10).** Web run 52294358089 (`2413f0b`) measured 24.82 MB of wasm heap
  growth against 8: 124.06 MB after run 2, 148.88 after run 3. The page
  built from main (`b5601b1`) failed the same way now and then.

  It was fragmentation on top of a high peak, not a leak: live bytes
  followed the same curve in the passing and failing runs compared. The
  allocation is one page image. When run 3 resizes the page to 1280 × 900,
  `DocView` asked for an 8.07 MB surface while images of the old size still
  filled the cache. About 33 MB of the heap was free, but in holes of one
  old page (5.09 MB) at most, so the image went on top. The top is normally
  about 4 MB under the 124.06 MB line. When some 0.7 MB of small blocks had
  settled in a freed page's hole, one more page had already gone on top, the
  image crossed the line by less than 1 MB, and Emscripten grew the heap by
  its factor of 1.2.

  The document now frees the page images it is about to lose before it makes
  a new one, and frees images at an old scale first once a zoom or resize is
  at rest. The check, its metric, its budget and the heap settings are
  unchanged. Two tests in `chart/src/doc.rs` count live image bytes, and each
  fails without its half of the change. In the first row below the fault was
  forced: a script held a 0.7 MB block in a freed hole, so those runs are not
  natural ones and say nothing about how often it happens. Three-run suites on SwiftShader, the
  pages CI built from `b5601b1` and `b168e45`, interleaved:

  | Measure | Before | After |
  | --- | --- | --- |
  | Growth check, forced: 0.7 MB pinned in a freed hole during run 3 | failed 10 of 10 | failed 0 of 10 |
  | Growth check, page as it is | failed 1 of 40 | failed 0 of 40 |
  | Top of the heap in use, page as it is, MB | 119.95–119.98, 124.82 in the failure | 110.43–110.45 |
  | GPU bytes after run 3, MB (10^6) | 60.7 | 25.0 |
  | Page images cached after a run | 17 (51.9 MB) | 1 (5.09 MB) |

  The 40 plain pairs alone would prove nothing at that failure rate; the
  pinned block and the heap top do. Not known: why small blocks settle
  differently from run to run. The heap itself is still 124.06 MB, with
  about 13.6 MB of room under the line. A suite makes about 3 more page
  renders than before (431 against 428, one run each).

  The cost: when a scale comes back exactly (leaving the spread view, undoing
  a resize), pages that were still held at it are rendered again as they are
  scrolled to. In a counted scroll back over pages seen before, that was 6
  page renders against 1 after the spread view and 6 against 0 after a resize
  and back. After a zoom it was 4 in both, and without a change of scale 0 in
  both. A wide pinch out can also find fewer old images to draw scaled, and
  then renders a page in flight (2 against 1 in one probe).

  Native memory, measured on 2026-12-28 on the Windows demo (i9-14900, RTX
  A2000): `--perf-check`, `demo` profile, `e1bc20f` against `9397e5b` (in
  production code only `chart/src/doc.rs` differs), 10 interleaved pairs per
  renderer after one uncounted warm-up run each, none excluded. Other programs
  were running on the PC for about the first half of the series, so no timings
  are given; the figures here are the demo's own memory. Medians in the suite's
  MB (1,048,576 bytes), before → after:

  - CPU renderer: peak (`peak_rss` and `peak_rss_os` read the same) 132.63 →
    127.74, lower in every pair. Process memory at the end of run 3, before the
    simulated loss, fell from 114.10 to 69.52, as the page images cached there
    went from 17 (49.48) to 1 (4.86).
  - GPU renderer: no clear effect on process memory (`peak_rss` 119.49 →
    119.38; end of run 3 119.49 → 119.38). `peak_rss_os` went 125.90 → 126.57:
    higher in 8 of 10 pairs, by 0.51 in the median pair, with overlapping
    ranges. Peak graphics resources went from 97.78 to 96.00 in every run,
    though at the end of run 3 they are about 1 higher (93.54 → 94.57).

  All 40 runs passed, under the 192 MB limit (highest `peak_rss` 132.99 before,
  127.93 after) and the report-only 128 MB for graphics resources. One uncounted
  GPU warm-up run of `9397e5b` read higher than any counted run (131.14,
  `peak_rss_os` 138.03); its cause was not looked for. A suite renders 3 more
  pages (428 → 431 on the CPU, 429 → 432 on the GPU). First launches with a cold
  driver shader cache, other cards, Linux and macOS were not measured.
- **The document's page cache is small for some large views (M10).** It holds
  64 MiB. When a page image is over 12.8 MiB (2.63 to 2.94 pixels per page
  unit), four fit. Counted with a test `Offscreen`, not timed:
  - Three pages in use leave room for one neighbour. It is the page below, or
    at the document's end the one above; a page that scrolls in from above may
    be rendered when it appears. This is so while a page turns in the spread
    on a full 3840 × 2160 view, and in a scroll with three pages visible in
    more than about 2,210 pixels.
  - Four visible pages (over about 4,350 pixels of height) fit, and no
    neighbour is prefetched beside them.
  - Five visible pages (over about 6,500 pixels) do not fit at all: each
    refresh renders all five, and one is drawn directly.
- **The web frame budgets fail on an overloaded machine (M10, M11).** They
  measure real time, so they cannot be made load-proof. With the browser on
  two cores shared with four busy loops, the M10 suite on WebGL missed its
  budgets in both runs (median 48.6 and 43.9 ms against 16, p95 149.3 and
  147 against 50, steady latency 50.5 and 47.5 against 33). The M11 embedded
  area's p99 missed in 8 of 8 runs on WebGL (419 to 646 ms against 100) and
  in 2 of 5 on the CPU (364 and 437 ms against 300). The budgets are
  unchanged. The other
  checks of `web/parity/run.mjs` passed under that load: those that count
  the frames of an ease or catch a glide pace the engine's clock by
  animation frames, so they do not judge how fast frames come.
- **The desktop frame budgets fail on an overloaded machine (M10, M11).**
  Like the web budgets they measure real time, so they cannot be made
  load-proof. On Linux, with each process on two cores shared with four busy
  loops, these missed (llvmpipe; each cell is the runs that missed and the
  range over all eight, in ms; "GL" is GSK's default renderer):

  | Run | First create (500) | Frame median / p95 / p99 (25 / 50 / 100) | Latency first / steady (100 / 33) | Warm create median / p95 (150 / 250) |
  | --- | --- | --- | --- | --- |
  | GTK, scale 1, GL | 5 of 8: 420–1166 | 6 of 8: 16–27 / 32–107 / 61–576 | 1 of 8: 41–132 / 13–27 | 8 of 8: 308–526 / 348–831 |
  | GTK, scale 2, GL | 7 of 8: 439–2179 | 8 of 8: 48–79 / 181–389 / 275–953 | 8 of 8: 175–262 / 35–74 | 8 of 8: 376–728 / 602–1028 |
  | GTK, scale 1, Cairo | 0 of 8: 160–381 | 3 of 8: 10–18 / 39–64 / 61–129 | 0 of 8: 27–87 / 14–21 | 6 of 8: 136–181 / 176–456 |
  | GTK, scale 2, Cairo | 1 of 8: 234–512 | 8 of 8: 29–60 / 107–192 / 196–346 | 8 of 8: 110–237 / 27–62 | 8 of 8: 275–406 / 386–558 |

  The M10 `--perf-check` missed its frame time in 4 of 4 runs (median 38.6 to
  54.6 ms against 25). The winit shell's smoke on the GPU path missed in 2 of
  4: frame time in both (p99 173 ms against 100; median 30.2 against 25), and
  in the first of them the first create (1070 ms) and first latency (173 ms) as well.

  The budgets are unchanged. `linux.sh m11` judges the GL runs and only
  reports the Cairo ones. After a miss on a busy machine, run it again on a
  quiet one. The scale 2 frame p99 is the closest: on the shared development
  machine it can miss with no load of our own (4 of 9 runs). Every other
  check of the GTK and winit smokes, the headless checks and the 352 Rust
  tests passed under that load.

  Two checks did assume a fast machine and no longer do. The accessibility
  check walked the tree one second after the application appeared; it now
  waits until one walk passes every check. The GTK smoke's Compose key was
  not in Xvfb's keymap, so `xdotool` mapped it for a moment only and a busy
  GTK read it too late; the smoke now puts it in the keymap first, and waits
  for each injected key, click and drag to arrive. Both have negative
  controls (`control_*`). They failed only under a heavier load, one core
  shared with ten busy loops. There the accessibility check can still fail
  if the application needs more than its 20 s to start (it took 20.5 to 22 s
  on an empty shader cache), and disposal misses its budget too.
- **Closed: a slanted page fold drew page-sized masks (M10).** The lifted
  back of a slanted fold (a dragged page; key turns are upright) was a path
  of 13 contours, filled twice and stroked once a frame. Skia's GPU backend
  can draw such a path through a mask as large as the page, rasterized on
  the CPU and uploaded every frame. It is now one contour of at most 8 verbs,
  and the shadow's rim is a filled convex shape instead of a stroke, which
  Skia can draw as geometry. Measured on the development machine, turn-drag
  only, old and new interleaved. The machine was busy with other work (load
  30 to 40), so the CPU seconds of the whole process, startup included, are
  the steadier figure:

  | Renderer | Measure | Runs of each | Before (median) | After (median) |
  | --- | --- | --- | --- | --- |
  | GL (llvmpipe, 1 thread) | CPU seconds per run | 5 | 10.11 (9.46–10.44) | 8.88 (7.84–10.15) |
  | CPU | CPU seconds per run | 5 | 8.64 (7.83–8.88) | 7.83 (7.77–8.01) |
  | GL (llvmpipe) | median frame, ms | 6 | 24.7 (19.3–29.3) | 20.5 (18.7–23.5) |
  | CPU | median frame, ms | 6 | 39.8 (24.5–62.5) | 43.0 (31.4–71.1) |

  The CPU renderer's frame times show no gain: the ranges are wide and
  overlap. A real GPU is not measured. In the shadow and at the back's edges,
  pixels differ from the old drawing by at most 18 of 255 on the suite's drag
  (`a_slanted_fold_looks_as_its_strips_did`), and `chart/tests/fill.rs`
  checks that no turning frame strokes an outline.

  The cheaper fold then failed the web GL growth check on main (78, then 79
  GPU resources in runs 2 and 3; web run 51735777828). Skia's cache stood
  at its 96 MiB limit, and the old fold's masks had been pushing older
  leftovers out of it. Without them, a scratch buffer whose size followed
  one run's pen strokes stayed to the end of that run. The web page now
  releases Skia's spare scratch when it renders new page images
  (`GlSurface::release_scratch`), and a path too long for Skia to find again
  is no longer cached. The check is unchanged. Three-run suites on
  SwiftShader, old and new interleaved, 5 of each:

  | Measure | Before | After |
  | --- | --- | --- |
  | Growth check | failed 5 of 5 | passed 5 of 5 |
  | GPU resources after runs 2 and 3 | 78, 79 | 37, 37 |
  | GPU bytes after run 3, MB (10^6) | 96.5 | 60.7 |
  | Median frame, ms (median of 5) | 10.8 (10.3–27.3) | 10.8 (10.3–12.9) |
- **The M10 suite runs on a controlled clock (M10).** `--perf-check` feeds
  the view 60 Hz ticks and measures wall time around each frame and each
  input. It does not wait for vsync or the compositor, so presentation
  latency after the host hands the frame over is not included. During the
  resize gesture, the window host resizes its surface buffers without
  waiting for the window manager to apply the new outer size. On the web,
  the canvas backing store is resized while its CSS box stays put.
- **The 100-page document is the only paginated view (M10).** `DocView`
  shows generated pages for measuring. It is not a document format or an
  editor, and its ink is not saved between sessions.
- **macOS judges M10 growth on the physical footprint, not RSS.** On
  macOS, libmalloc's medium zone keeps freed pages resident but clean, so
  RSS between identical runs moves by anything up to about +15 MB while
  the physical footprint stays within about 1 MB. The demo and the app are
  judged on `phys_footprint` (read with `vmmap`) with a judged Core
  Animation leak guard, against the unchanged 8 MB budget; RSS is still
  reported. The footprint also counts the medium zone's dirty free pages,
  which swung one run by +9.9 MB after the loss purge. So the judged
  figure is the footprint less `MALLOC_MEDIUM` dirty, plus any rise in live
  malloc bytes. A real leak still raises the allocated bytes, and the unit
  tests check that it fails. See departures 13 and 15 in
  [M10-ACCEPTANCE.md](M10-ACCEPTANCE.md).
- **softbuffer leaks a layer per macOS surface.** softbuffer 0.4 adds a
  Core Animation sublayer for each surface it creates on macOS and never
  removes it, so the demo's simulated loss keeps the window surface there
  instead of recreating it (departure 14).
- **The page-turn shadow is simplified (M10).** To keep a 100-page turn
  inside the frame budget, the curl's shadow over the page below is a few
  translucent filled paths instead of the M7 gradient strip, and the
  already-turned page's back is the page image mirrored, not a separate
  render. The M7 book (`book.rs`) and its `--curl-check` keep the full
  shadow; only the 100-page document uses the cheaper one.
- **Open native menus on Windows: limits that remain (M11).** The menu bar is
  a Win32 `HMENU` (muda), which UI Automation leaves out of a window whose
  tree the application provides. The window's AccessKit tree therefore has
  the menu bar itself. Each menu opens and closes through ExpandCollapse, and
  its rows are a MenuItem (Invoke), a CheckBox (Toggle) or a RadioButton
  (SelectionItem), with their names and state. They do not carry the shortcut:
  AccessKit 0.35 has no such property on Windows. `scripts/windows-uia.ps1`
  judges this: 20 of 20 in CI run 51724619659 (commit 846c61e).

  The drop-down that F10 or a click opens, and the context menu, are system
  windows (class `#32768`). Windows itself describes them to UIA. A native
  COM client in its own process gets one focus event for each highlighted
  row, with the name and shortcut ("Zoom In", a tab, "+"), the type MenuItem,
  the bounds, the enabled state, and a parent Menu with its name. Since
  2026-12-26 the script judges that too, for the F10 drop-down, the Pen menu
  and the context menu: 34 of 34 in CI run 51978777137 (commit 936ce88).
  The context menu's Undo and Redo were the disabled rows. Only the first row
  of a menu may repeat its event.

  **Correction.** This entry used to say that the COM client, which Narrator
  uses, sees an unnamed `Pane`. That was wrong. The COM test ran inside the
  .NET client's process, and the .NET client registers its own proxies for
  the whole process, so both gave the .NET answer.

  What remains:
  - The check mark of a row in an open menu reaches a client only as the MSAA
    state bit. The row is a MenuItem with no Toggle or SelectionItem pattern.
  - .NET clients (`System.Windows.Automation`) see an unnamed `Pane` with no
    children and get no event for the rows.
  - `GetFocusedElement` stays on the menu bar while any native menu is open,
    a plain Windows Forms menu included. The script prints its answers and
    never counts them as a pass.
  - The menu nodes of the window's tree have no bounds, and its menus do not
    follow the native menu's highlight.
  - Narrator and NVDA by hand: **pending**
    ([SCREEN-READERS.md](SCREEN-READERS.md)).

  **A UIA provider for the open menus was built, measured and dropped**
  (2026-12-26, last at commit cdf27dc). Its first checks asked
  `GetFocusedElement`; those three rows failed in CI run 51964210010 and were
  replaced by the focus events. With the provider on and off in one CI run
  (51969393448), it gave .NET clients the rows, and native clients the types
  CheckBox and RadioButton with their patterns. But native clients lost the
  shortcut in the row's name and the mnemonic, and got a third event for the
  first row of a drop-down. That was not worth 13 `unsafe` blocks.
- **Windows has no toolbar while native menus are on (M11).** With the
  default `native-menu` feature, the Windows window has a menu bar and a
  context menu but no toolbar; the drawn tool strip is shown only in a build
  without native menus. Every toolbar command is in the menus with its
  shortcut.
- **Hosts must share one FontBook per thread (M11).** Skia's HarfBuzz face
  cache (`gHBFaceCache`, 100 entries) keeps typefaces alive, and
  `purge_all_caches` does not clear it, so loading the bundled fonts per area
  grew the web heap 17.56 MB over the create/dispose loop (87.56 →
  105.12 MB). `bundled::book()` now loads them once per thread, which fixes
  this. The Apple FFI runs one engine thread per window, so it still loads
  one book per window. Its memory row passes, but a host that makes many
  threads, each loading its own fonts, would grow.
- **GTK presentation is most of the frame under llvmpipe (M11).** On the CI
  runner (no GPU, Mesa llvmpipe) the GTK host at `GDK_SCALE=2` failed three
  rows on `b0c925c` (run 49971219716, AMD EPYC 7763):
  - frame median 25.41 ms (≤ 25) and p95 58.63 ms (≤ 50);
  - first-input latency max 107.98 ms (≤ 100);
  - warm create median 184.21 ms (≤ 150).

  `6c9052d` passes them (run 50164047058, AMD EPYC 9V45):
  - frame 16.71 / 26.36 / 47.05;
  - first-input max 50.51;
  - warm create 95.26.

  This came from cutting GSK's shading of the window frame, a slow readback
  and per-window asset work. The budgets and GSK's renderer are unchanged
  (M11-ACCEPTANCE departures 30–33). Two things remain:
  - **GSK is still most of the frame.** GTK/GSK take 13.96 ms of the median
    frame, and the rest of warm create is mostly GSK's first frame per new
    GL context.
  - **The scale-2 warm create can miss its budget on the slowest runner.**
    Run 51981085117 (`56477f9`, Intel Xeon Platinum 8573C) measured a median
    of 153.2 ms (≤ 150) and failed. It is the one miss in 61 runs since
    `6c9052d`. The figure follows the CPU: middle values from 98 ms (EPYC
    9V45) to 143 ms (8573C, 9 runs, 137.7–153.2). No commit was found that
    raised it. The budget is unchanged, so it can fail there again. A real
    GPU is a pending hands-on row. Details in
    [M11-ACCEPTANCE.md](M11-ACCEPTANCE.md).
- **One slow first input in the GTK host at scale 1 (M11).** M0 run 52016162881
  (`2b6aca3`) failed `input_latency`: first max 133.51 ms (≤ 100). It is the
  only scale-1 miss in 80 readable M0 runs; the next highest is 36.28. Of the
  slowest sample, 104.84 ms was Stavro's own work, and the neighbouring
  figures were ordinary. The report did not record which of the 11 gestures it
  was, or which part of the own work. That build also did a little report
  arithmetic once before the gestures. It now runs after them, which is not a
  fix for the miss. The cause is not known, and a later passing run does not
  explain it. The report now names each gesture's first sample and its parts.
  Details in [M11-ACCEPTANCE.md](M11-ACCEPTANCE.md).
- **F10 once did not open the menu bar in the Windows UIA script (M11).** M0
  run 52005520572 (`34de05a`, a documentation commit) failed the check
  "control, plain menu: its rows raise the same events, and they are judged
  wrong for another menu" with "F10 did not enter menu mode" (limit 3 s). The
  message is in 1 of 80 readable UIA reports; 13 of those runs have this
  control. A later F10 in the same run worked. The cause is not known, and a
  later passing run does not explain it.
- **The macOS app's cold create sometimes misses its budget in CI (M11).** 3 of
  the 71 Apple runs from 17 to 26 December are over 600 ms: 697.87
  (50112336558, `6be8a0a`), 624.33 (51337218308, `0cd0661`) and 688.28
  (51996077362, `34de05a`, a documentation commit). The median is 323.59. No
  commit was found that raised it, and the runner's machine is the same in
  passing runs. The cause is not known, and nothing was changed to avoid it, so
  it can fail again. The reports now split the create into steps, so a new miss
  will show which step was slow. Details in
  [M11-ACCEPTANCE.md](M11-ACCEPTANCE.md).
- **The GTK first create on an empty Mesa shader cache is slow (M11).** On a
  fresh llvmpipe cache the first area takes 936–2022 ms to its first
  painted frame (budget 500; 2022 ms on `b0c925c`, 936 ms on `6c9052d`), almost all of it GSK
  compiling shaders. The judged row uses a cache filled by a prior launch
  (313 ms at scale 1, 359 ms at scale 2 on `b0c925c`; departure 22). A true first launch on a real GPU is pending.
- **The area renders on the CPU in every native host (M11).** GTK uploads
  each frame as a texture, Windows presents through softbuffer, and the
  Apple hosts set a CPU image on the layer. Only WebGL draws on the GPU.
- **The web page has two moderate axe findings (M11).** axe-core reports
  `landmark-one-main` (the page has no `main` landmark) and `region` (content
  outside a landmark), one node each, on both renderers. Section 14 fails only
  on serious or critical findings; these two are page structure around the
  drawing area, not the area's mirror.
- **The exported PDF has no structure tags.** Its text extracts as the
  source text, but there are no headings, reading order or alternative text
  for a screen reader.
