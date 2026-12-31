# Web target

The M0 demo chart runs in a browser. The page draws the same `FixtureChart`, from the same Rust source, as the desktop and Apple hosts. It also uses the same `FontBook`, SkParagraph `TextMeasure` and `SkiaPainter`, the same bundled fonts, and the same fixture (`assets/fixture/chart.cho`). It is all compiled to WebAssembly for `wasm32-unknown-emscripten`. The crate is `stavro-graphics-web` (`web/`). Its only unsafe code is three calls of `GlSurface::new_current` in `web/src/web.rs`.

## Route and tradeoffs

**Chosen: skia-safe 0.159 on `wasm32-unknown-emscripten`, with Skia built from source.** Every crate above the browser glue is unchanged:

- `stavro-graphics`, `stavro-graphics-skia`, `stavro-application` and `stavro-graphics-chart` (the demo's chart, which `web/` links without the demo binary) compile for wasm as they are.
- The chart and companion crates need no wasm-specific `cfg`.

As a result, line breaking, shaping (HarfBuzz through SkParagraph), chord anchoring and notehead and stem geometry are the same code, not a port.

Alternatives considered:

| Route | Why not |
|---|---|
| rust-skia's prebuilt `wasm32-unknown-emscripten` archive | Its libpng and FreeType objects use Emscripten's JavaScript setjmp/longjmp (`emscripten_longjmp`, `invoke_*`). Current stable Rust (1.100) always builds its emscripten std with wasm exceptions (`-fwasm-exceptions`), and the two models cannot be linked together. `-sSUPPORT_LONGJMP=emscripten` is rejected next to wasm exceptions. Stubbing `emscripten_longjmp` trips an emcc assertion. The nightly switch `-Zemscripten-wasm-eh=false` no longer exists. |
| `wasm32-unknown-unknown` (wasm-bindgen) | skia-bindings has no prebuilt archives for it. It builds only from source with the WASI SDK and the `wgpu` feature, not `gl`, which is a heavier toolchain for no parity gain. |
| CanvasKit (Skia's JS build) driven from JS | The layout would be CanvasKit's JS paragraph API rather than our Rust `TextMeasure` and `FixtureChart`, so the view and layout would not be the same Rust code. |
| A different renderer on the web (canvas 2D text, etc.) | The browser's own shaper and line breaker would make parity a matter of chance. |

Costs of the chosen route:

- **Build time.** The first build compiles Skia for wasm, about 25 CPU-minutes (4 minutes wall on 8 cores). CI caches `target/web`, so later runs relink in seconds. `scripts/web.sh` sets:
  - `FORCE_SKIA_BUILD=1`
  - `EMCC_CFLAGS="-sSUPPORT_LONGJMP=wasm -fwasm-exceptions"`, so Skia's C code uses wasm EH and setjmp/longjmp like Rust's std.
  - `BINDGEN_EXTRA_CLANG_ARGS_wasm32_unknown_emscripten`, which defines the `__INT8_C`-style macros. Emscripten 6's sysroot headers expect them, and libclang older than 20 (Debian 13 and Ubuntu 24.04 ship 18 and 19) lacks them. libclang 18 cannot parse Emscripten 6's libc++ at all (no `__builtin_clzg`), so CI installs `libclang-20-dev` (falling back to 19) and sets `LIBCLANG_PATH`.
- **Size.** `stavro_graphics_web.wasm` is 13.7 MB (4.7 MB gzipped). Skia with its WebGL backend, ICU data and the three bundled fonts are inside it.
- **Toolchain pin.** The build is pinned to Emscripten SDK **6.0.9**, the version rust-skia 0.159 uses, set in `scripts/web.sh` and `web.yml`. The link prints one harmless warning: `WASM_BIGINT is deprecated`, from a flag rustc passes.

### Rendering: WebGL 2, with the CPU raster as the fallback

The page draws with **WebGL 2** when the browser has it, and falls back to the M0 software path otherwise. Both renderers draw the same view through the same `SkiaPainter`; only the `Surface` differs.

| | WebGL 2 (preferred) | CPU (fallback) |
|---|---|---|
| Surface | `GlSurface` (`stavro-graphics-skia`, feature `gl`): a Skia Ganesh `DirectContext` over the current WebGL 2 context, wrapping its default framebuffer (framebuffer 0, `GL_RGBA8`, 8 stencil bits, bottom-left origin) | the area's `RetainedFrame`: CPU Skia raster in wasm memory |
| Size | the canvas backing store, `ceil(css × devicePixelRatio)`, set before the frame is drawn | the same |
| Presenting | `flush_and_submit`, then the browser composites the drawing buffer when the frame callback returns. **No pixels are read back.** | the area keeps its last frame and repaints only the replies' damage; those pixels are copied to a 2D canvas with `putImageData` |
| Chosen when | WebGL 2 is available, and the URL has no `?renderer=cpu` | `?renderer=cpu`, no WebGL 2, or Skia could not use the context |

How it fits together:

- **The page creates the context, not Rust.** `app.js` calls Emscripten's own `GL.createContext(canvas, { majorVersion: 2, stencil: true, antialias: false, preserveDrawingBuffer: false, … })` and `GL.makeContextCurrent`. Skia's WebGL interface then calls the same Emscripten GL functions. So the Rust side needs no FFI of its own: `GlSurface` is built from `skia-safe` alone (`Interface::new_native`, `direct_contexts::make_gl`, `backend_render_targets::make_gl`, `gpu::surfaces::wrap_backend_render_target`). The link adds `-sMAX_WEBGL_VERSION=2` (`web/build.rs`); `-sFULL_ES3` is not needed. The link also sets `-sSTACK_SIZE=4MB`. Emscripten's default of 64 KB overflowed silently and crashed the tab once the M9 page was built per chart (M9 departures).
- **`GlSurface` is concrete, beside `RasterSurface` and `PdfPage`.** It lends a `SkiaPainter` for one pass like the other Skia Surfaces; `SkiaPainter::new` stays crate-private. `resize` re-wraps the framebuffer and keeps the context with its glyph atlas and compiled programs.
- **Desktop and Apple builds are unchanged.** The `gl` feature changes the skia-binaries key, so only the web enables it, through an emscripten-only dependency in `web/Cargo.toml`. A native `cargo build --workspace` never unifies it (`cargo tree -e features -i skia-bindings` shows no `gl` natively and `gl` for `--target wasm32-unknown-emscripten`). The web already builds Skia from source, with `skia_use_webgl` now on.
- **Which renderer is active** shows in the page's status line (`Renderer: WebGL 2 (Skia Ganesh, wasm)` or `Renderer: CPU Skia raster (wasm) (reason)`), in `document.body.dataset.renderer` (`gl` or `cpu`) with `data-renderer-why`, and in `stavro.metrics().renderer`. The smoke test checks it on every page it opens.
- **Fallbacks.** No `WebGL2RenderingContext`, or a `getContext("webgl2")` that fails, gives the CPU path at once (the canvas has no context yet). If WebGL 2 exists but Skia refuses it, the canvas already holds a WebGL context and cannot give a 2D one, so the page reloads itself with `?renderer=cpu&glerror=<reason>` and shows the reason. When the browser takes the WebGL context away, the page says so, asks for it back, and draws every area again on the new context with its document, selection and zoom as they were; input that arrives meanwhile is kept. The parity test loses the context and compares the pixels.
- **Readback is test-only.** The `capture` input line (`stavro.requestCapture()`) redraws and reads the frame back (`GlSurface::pixels`, or the raster pixels); only the smoke and parity runs send it. After `partial-on` a WebGL frame repaints only the damage (whole frames are the default, see `GlSurface::paint`), and after `damage-off` a capture shows the frame that partial repaints built up; the smoke test compares it with a whole one. `sdk-check` and `sdk-check-lost` run the SDK's caret, recording and tiles fixtures on the page's context, before and after it is lost.

Costs: the wasm grows from 11.8 MB to 13.7 MB (4.7 MB gzipped), for Ganesh and its shaders. The first WebGL frame compiles Skia's programs (about 65–85 ms in SwiftShader); later frames reuse them.

## The host

- **`web/src/host.rs`** is portable and tested natively. It holds:
  - the page-width policy: the page follows the canvas width minus 48 CSS px, with a minimum of 240 and a lyric size of 16, as in the native apps;
  - the input-line parser;
  - `Host`, which owns the `FontBook` and `FixtureChart`, routes input through `stavro_application::dispatch`, and re-wraps on resize. Re-wrapping keeps zoom, pan and the selection.
- **`web/src/web.rs`** is wasm only. It runs a `requestAnimationFrame` main loop through the safe `emscripten-functions` wrappers. Each frame it:
  - drains the page's input queue in order;
  - runs the fade while the chart is animating;
  - draws only when a `Reply` asked for it;
  - pauses the loop when nothing is pending. The page resumes it on the next input, so a settled page uses no CPU.
- **`web/static/app.js`** translates browser input into short text lines. Positions are in CSS pixels, which are the view's logical units, and each line carries its own event `timeStamp` on the `performance.now()` clock:

| Browser input | Line | View event |
|---|---|---|
| Click or tap (≤ 4 px movement) | `click x y t` | `Click` |
| Ctrl-wheel, or trackpad pinch (which browsers report as ctrl-wheel with fractional deltas) | `zoom ax ay f t`, with `f = exp(-deltaY/100)` | `Zoom`, with the exact fractional factor and pointer anchor of each sample |
| Touch, pen and mouse pointers | `pointer …` lines | `Pointer`; the shared router (`application/src/pointers.rs`) turns an unclaimed drag into `Pan` and its release into `PanEnd`, and two unclaimed contacts into a pinch (`Pan` by the midpoint motion, then `Zoom` about the midpoint) |
| Line or page wheel (a mouse notch, `deltaMode` 1 or 2) | `scroll dx dy t` (40/3 CSS px per line, so a 3-line notch is one 40 px arrow step; Shift turns vertical horizontal) | `Scroll`, eased by the demo |
| Pixel wheel (trackpad two-finger scroll, smooth-scrolling mice) | `pan dx dy t` | `Pan`, immediate. Browsers expose no momentum phase, so a trackpad's own momentum arrives as more pixel pans |
| Arrow keys (repeats allowed) | `key ArrowDown t` | `Key`, a 40 px eased scroll |
| An unmodified printable key, no repeat or IME composition (Z toggles 100%/125%, + / - zoom, 0 home, I eased / immediate, G to the M4 gallery, J to the M5 image board, Y / W / U slide, edit and cache on it) | `key k t` | `Key` |
| Typing, composition, autocorrect and dictation in the text field (below) | `preedit t a,b "text"`, `commit t from,to "text"`, `finish t`, `select t anchor,caret`; offsets are UTF-8 bytes, `-` for none | `Text` |
| `ResizeObserver`, or a change in `devicePixelRatio` | `resize w h dpr` | the host re-wraps (width) or reallocates the surface (dpr) |

Zoom samples are never merged; only consecutive `resize` lines collapse. `devicePixelRatio` changes the raster size only. The logical layout depends on the CSS width alone, and both the parity test (density cases) and a unit test check this.

The web has no stylus samples yet. A `pointerType == "pen"` mapping to `Event::Stylus` is a natural addition, but nothing requires it in M0.

### Text input

While the engine reports a text target (the `ime` key of the area's state), a transparent `<textarea>` inside the drawing area has focus. It sits on the caret, so candidate windows open beside the composed text and a phone or tablet shows its on-screen keyboard. It holds a copy of the edited text and selection: `input` events become `commit` lines, composition events become `preedit` lines, and a moved selection becomes `select`. Navigation, Escape and the shortcuts still go through the shared key path. When the engine ends a composition itself (a click, undo, leaving the text), the page makes the browser drop its own. With no text target the area has focus and the field is hidden from assistive technology.

### The M11 host: drawing areas, toolbar and ARIA mirror

Since M11 the page hosts the demo's shared `ChartArea` (`chart/src/area.rs`), the same unit the Windows, GTK and Apple hosts embed. `web/src/host.rs` turns input lines into calls on it (pointer samples, keys, catalog commands, focus and accessibility actions), and the area routes each key to the text card, a catalog shortcut or the chart.

- **Several areas.** The page starts with one area and can add more ("New drawing area", "Close drawing area"). Each area has its own canvas, context, input queue and engine in the wasm build. `app.js` sends `@new` and `@close` lines, and once Rust has dropped the area's engine and surface, `disposed()` releases the WebGL context (`WEBGL_lose_context`), the canvas and every listener. All areas share one `FontBook` per thread (`bundled::book()`), because Skia's HarfBuzz face cache would otherwise keep every closed area's fonts alive ([KNOWN-GAPS.md](KNOWN-GAPS.md)).
- **Toolbar.** The HTML toolbar (`#toolbar`) is built from the engine's command catalog (33 commands), not written by hand. Navigation buttons and a card select, zoom buttons with a zoom `output`, tool and colour radio groups, a width select, toggles, undo and redo. The engine's control state is reflected back after every change (checked, enabled, zoom percent). The toolbar acts on the area that last had focus.
- **Focus and keys.** Each area is a focusable `role="application"` element; the canvas itself is `aria-hidden`. Keys go to the area only while it has focus, in input order. A toolbar control that has focus keeps its own keys (Enter, Space, arrows in a radio group).
- **ARIA mirror.** The area's `AccessTree` is mirrored as DOM nodes under the area (headings with levels, paragraphs, the lyric words as buttons that select, the staff as an image with its description, the text card's blocks as multi-line textboxes with their values). A click on a mirror node becomes an `AccessAction` on the engine. The caret and selection are named in the textbox's `aria-description`, because ARIA has no caret for a non-editable DOM node. A polite live region announces changes.
- **Device pixel ratio.** A `devicePixelRatio` change resizes only the backing store; the logical layout is unchanged.

## Parity test

`web/src/parity.rs` writes one JSON dump. The native build (`stavro-graphics-web --parity`) produces the **desktop** reference. The wasm build produces the **web** dump, running in headless Chromium through `parity.html` and Playwright (`web/parity/run.mjs`).

**Cases**, at each fixture width × zoom: print 440 pt (lyric size 12), iPad portrait 768 pt and Mac window 1000 pt (lyric size 16), each at 100% and 125%. The 125% zoom is reached with the view's own Z shortcut. Each case then clicks "lamp" with a real click and lets the 200 ms fade finish.

**Density cases:** the web `Host` at 816 CSS px and devicePixelRatio 1, 1.25 and 2.

Each case records:

- the line breaks (lyric line text and the baseline of every visual line);
- chord names, anchors and source byte offsets;
- word boxes and text-element bounds;
- the staff, with notehead origins and stem rectangles;
- every recorded painter call from one render pass through the recorder `Surface`: glyph IDs and baseline positions, fills (including the highlight alpha), lines, clips, and transforms.

`web/parity/diff.mjs` then compares the two dumps.

**Tolerances**

- **Exact:** text and line breaks, glyph and font IDs, colours (including the fade's alpha), op order and counts, chord line and byte offsets, codepoints, and the selected word.
- **Exact (since M6):** all draw-op geometry, meaning every number in a recorded painter call: fill, line and clip rectangles, transforms, glyph positions, path points, image and layer rectangles, the M6 desk's child placements, and (since M7) the book mid-turn: every mesh position, texture coordinate and colour and the ops inside each page picture it textures. Since M8 a `paragraph` case adds the text card in three states (at rest, the caret inside `ffi`, a right-to-left selection): every line break, glyph, grapheme box, caret rectangle and selection rectangle, and the card's draw ops, compared exactly. Any non-zero difference fails. Every category had been 0 since M0; M5 reached 0 by snapping the annotation's `sin`/`cos` points. M7 keeps the curl exact the same way: the demo snaps every mesh vertex and every shading and shadow point to 1/1024. The 0.01 tolerance was hiding one-ulp drift, so it is now gone for ops.
- **Within 0.01 logical units** (1/100 pt, far below a device pixel at any density): layout geometry outside the ops, namely baselines, chord anchors, word boxes, text bounds and the staff summary. These are 0 too.
- The renderer pixel tolerances (WebGL 2 against the CPU raster, below) are unchanged.

A negative control confirms the diff is live. It flags a 0.02 glyph shift, a changed glyph ID, a changed font ID and a changed line. It also flags a 1e-12 shift in a fill op, a 1e-12 shift in a desk stroke point and a 1e-9 shift in a desk placement. Since M7 it also flags a 1e-12 shift in a book mesh position, a shifted texture coordinate and a 1e-9 shift in an op of a book page picture. It accepts a 0.005 baseline shift.

**Result (local and CI):** 13,829 values compared, including 1,638 positioned glyphs.

- **Max |Δ| = 0** in every category: baselines, chord anchors, glyph positions, notehead origins, stems, staff lines, clips, fills and transforms, word boxes, and text bounds. The web layout is bit-identical to the desktop layout.
- Line breaks are identical in all six cases.
- The three density cases are identical to each other.

The same script also smoke-tests `index.html` on **both renderers** (`?renderer=gl` and `?renderer=cpu`), each at devicePixelRatio 1 and 1.25:

- the chart renders;
- the canvas is `ceil(css × dpr)` pixels;
- a click runs the fade over several frames and the loop settles;
- the word's box turns amber;
- ctrl-wheel redraws;
- a resize to 488 CSS px re-wraps and redraws;
- after the last repaint, two idle seconds make **no `requestAnimationFrame` request and draw no frame** (the page wraps `requestAnimationFrame` with a counter);
- the page logs no errors.

It also measures and prints, per ratio (and writes `web-metrics.json` into the parity report artifact and the run summary):

- **frame time**: `app.js` records the time from draining the input queue to the finished frame on the canvas. On the CPU path that is input handling, layout, CPU raster in wasm and the copy. On WebGL it ends when Skia has flushed and submitted the frame to WebGL: the GPU's own work runs asynchronously in the browser's GPU process and is not included;
- **memory**: the size of the wasm heap, in Chromium `performance.memory.usedJSHeapSize`, and on WebGL Skia's GPU resource bytes (`DirectContext::resource_cache_usage`: glyph atlas, buffers, textures);
- **input latency**: `performance.now()` at the DOM event handler to the moment the resulting frame is on the canvas (submitted on WebGL, copied with `putImageData` on the CPU) (six real Playwright inputs: one click and five ctrl-wheel zooms). It excludes the browser's own compositing and the display scan-out, which headless Chromium cannot show. Hands-on latency on a real display is **pending**.
  - Only user input that produces a frame is counted: test hooks (`capture`, the check suites, summaries) and inputs that draw nothing are excluded. The metrics report `input_latency.first_ms` (the page's first such input, which may pay one-off warm-up costs) apart from `input_latency.steady_ms` (min, median and max of the rest), with every sample in order in `input_latency.samples_ms`; `input_latency_ms` keeps the combined statistics.

The M1 ink checks (section 3 of `run.mjs`) and the idle check also run on both renderers. So does the M7 page curl (section 10): `--curl-check` inside the wasm build, then a real mouse drag that turns a page over the spine while the grabbed point stays within 1 CSS px of the pointer, a pause that draws nothing, release, `A` back, 0 page renders and 0 GPU-to-CPU readbacks during the turn, and two idle seconds; renderer parity adds `book` and `curl` states. A page with `WebGL2RenderingContext` removed must fall back to the CPU and draw without errors.

**Rich text (M8, section 11)** runs on both renderers at devicePixelRatio 1, 1.25 and 2:

- `--text-check` inside the wasm build passes; at ratio 1 its report and the full paragraph geometry are kept (`m8-text-check-<renderer>.json`, `m8-geometry-web-<renderer>.json`), and CI compares that geometry byte for byte with the desktop and Apple files (see [M8-ACCEPTANCE.md](M8-ACCEPTANCE.md)).
- **8** shows the text card. A real mouse click at a caret probe (the screen position of a known caret, from the `text-summary` hook) gives exactly that caret.
- Three `ArrowRight`, then `Shift+ArrowDown` selects across a wrapped line (two or more rectangles). `ArrowUp` then `End` lands upstream at the soft wrap, and `Home` downstream at the line start.
- A real mouse drag across the right-to-left block selects over three or more rows and both directions; a screenshot is kept (`web-<renderer>-dpr<dpr>-text.png`).
- Typing `p` (an ink shortcut elsewhere) inserts a letter and leaves the ink tool alone; `Ctrl+Z` (`Meta+Z` on macOS) undoes it; `Escape` leaves the text.
- Frame time, input latency (first and steady) and memory are written as `text-<renderer>-dpr<dpr>` in `web-metrics.json`; two idle seconds make no `requestAnimationFrame` request and draw no frame; the page logs no errors.

Keys reach the text card only while the engine reports `text_focused` in its ink state, so ink shortcuts (`p`, `h`, `e`, digits) stand aside while it has focus. Renderer parity adds `text` (after **8**) and `textsel` (after a mouse drag) states.

**Printing (M9, section 12)** runs on both renderers:

- `--print-check` inside the wasm build passes (lopdf reopens each PDF in the browser). The wasm build hands its files to the page (`stavro.printFile`), which saves them with `print-check.json` under `m9/`; for the first renderer, and `scripts/web.sh` then runs `scripts/validate-print.py` on them (poppler, as on every other target; see [M9-ACCEPTANCE.md](M9-ACCEPTANCE.md)). The recorded page ops are identical across renderers.
- **9** shows the page card. Ctrl+P (Meta+P on macOS) opens the **in-app print preview** on Letter at actual size; the page's `keydown` handler takes the shortcut with `preventDefault`, and a stub on `window.print` proves the browser's own print is **never** called. A screenshot is kept (`web-<renderer>-print-preview.png`).
- `+`, `−` and `0` zoom and reset; `p` leaves the ink tool alone (every key goes to the preview while it is open); `A` switches to A4.
- The page's **Page PDF** and **Page PNG** buttons download the preview's paper (`Stavro-Graphics-M9-a4-web.pdf`, `-300dpi.png`) through the `print-export` hook; the downloads are checked by name and by their PDF or PNG signature, and the first renderer's are kept beside the suite's files.
- `A` and Escape close the preview back on Letter; Ctrl+P twice opens and closes it.
- Frame time, input latency and memory are written as `print-<renderer>` in `web-metrics.json`; two idle seconds make no `requestAnimationFrame` request and draw no frame; the page logs no errors.

The browser's own print (`window.print()`, Ctrl+P's default) is deliberately not used: it would print the canvas at the browser's scaling, with its headers and margins, not the library's page. The downloads are the same PDF and PNG every other target writes.

**Performance (M10, section 13)** runs the shared `--perf-check` suite (`chart/src/perf_check.rs`, see [M10-ACCEPTANCE.md](M10-ACCEPTANCE.md)) on each renderer, in a 1100 × 900 CSS px page at devicePixelRatio 1:

- `stavro.requestPerfCheck()` pushes the `perf-check` hook. The wasm host (`web/src/web.rs`, `WebPerfHost`) then drives the 100-page document on a controlled 60 Hz clock and presents every frame on the page's real canvas. WebGL 2 sizes the canvas, renders through Ganesh, and waits for the GPU at the end of each frame (`GlSurface::finish`) so the GPU work is counted in the frame. The CPU renderer rasterises in wasm and blits through `stavro.perfBlit` (`putImageData`). The browser's own animation loop is held off while the suite runs.
- **Resource loss.** WebGL 2 really loses its context: `stavro.loseContext()` calls `WEBGL_lose_context.loseContext()`, and the `webglcontextlost` handler calls `restoreContext()` on the next task. `webglcontextrestored` pushes `perf-resume`. The host abandons the old Skia context, builds a new `GlSurface` on the restored context and continues the suite. The frame after recovery must record the same draw ops and read back the same pixels as the frame before the loss. The CPU renderer has no context to lose, so it drops its raster target and offscreen pool and recreates them.
- **Waiting for the GPU.** Skia's `flush_submit_and_sync_cpu` ends in `glFinish`, which Chromium's WebGL runs as a flush: it returns at once and the queued GPU work is billed to whichever later call waits (a shader status query, a capture). The first M10 runs therefore blamed a pinch or a turn for hundreds of ms of earlier frames' work. `GlSurface::finish` now also reads one pixel, which waits for every earlier command on any GL. The 4-byte read is for measuring and is not counted as a readback.
- **Pages under WebGL.** Page images for the page cache are rastered on the CPU (an `OffscreenPool` in the wasm heap) and drawn as textures: each page is uploaded once per render and then drawn, scaled and curled on the GPU. Rendering a page's text and vector paths through Ganesh took over a second per page on SwiftShader. Skia's GPU resource cache is capped at 96 MiB (`GPU_CACHE_LIMIT`, Skia's default is 256 MiB), which keeps the 64 MiB of cached page textures plus glyph atlases and programs under the 160 MB GPU budget.
- **A new area's context.** The renderer starts before the page is laid out (`Instance::create` in `web/src/web.rs`). A context compiles its shader programs when they are first drawn with, on the GPU's side, and closing an area waits for whatever its context has queued. So the host first draws a fill, a line and one glyph (`warm::first_shapes`) and submits them with a fence (`stavro.submitGpu()`; a flush alone can leave them queued): the compile then runs beside the layout and the first frame, which clears those shapes. Only the three WebGL extensions Skia's WebGL backend uses are enabled (`SKIA_EXTENSIONS` in `app.js`), because each one is a round trip to the GPU process, and Skia is told of those only. They are enabled again after a lost context. Compressed textures are therefore not available to Skia here; nothing on the web draws them.
- **Warm-up.** After creating a context (at start and after each recovery) the host draws `DocView::warm_up` once: a scaled cached page, a turned page's back and a lifted curl. The first use of those draws then lands in that frame, which the suite reports as the recovery frame, instead of the first frame of a pinch or a page drag. The cards below the page are warmed separately (`web/src/warm.rs`, WebGL 2 only): after the first frame, while the area is at rest and no document or print preview is open, the host draws a scratch chart's cards one slice per idle tick, so Skia compiles their shader programs before the first ease, and redraws the area's own view over each slice in the same callback. Slices are not page frames, so they are outside the frame percentiles (their times are in `metrics().warmUpMs`), and input that arrives during the warm-up waits for the slice in progress. A slice also waits until no area has opened or closed for 500 ms (`warm::REST`): its GPU work would otherwise delay the new area's first frame and the close. The page does not report idle while slices are left.
- Memory is the wasm heap (`HEAPU8.buffer.byteLength`, which never shrinks) plus, on WebGL 2, Skia's GPU resource bytes and count. `stavro.machine()` adds the user agent, `hardwareConcurrency`, `deviceMemory` and the `WEBGL_debug_renderer_info` renderer string. `run.mjs` adds the runner's CPU model, core count, RAM and OS.
- The report is saved as `m10-perf-web-<renderer>.json`. `run.mjs` fails the run when:
  - the suite misses any budget or check;
  - WebGL 2 records fewer than three passing recoveries;
  - two idle seconds after the suite make a `requestAnimationFrame` request or draw a frame;
  - the page logs an error.

**Native integration (M11, section 14)** runs on both renderers, in a 1100 × 900 CSS px page:

- **Shared check.** `stavro.requestIntegrationCheck()` runs `--integration-check` inside the wasm build (parity, commands, focus routing, accessibility, display change, gestures, 5 + 50 create and dispose cycles, idle; see [M11-ACCEPTANCE.md](M11-ACCEPTANCE.md)). Its report must pass.
- **Toolbar and keys.** Every toolbar control is named and has the expected role. Tab walks the controls to the area; `+` zooms on the focused area but not on a focused toolbar button; arrows move within the tool group; Enter presses a button. A toolbar click during a pen drag must leave the controls working.
- **Accessibility.** The ARIA snapshot (`m11-aria-<renderer>.txt`) and the mirror's HTML (`m11-mirror-<renderer>.html`) are saved. Clicking a word in the mirror must select it in the engine. axe-core (`@axe-core/playwright`) fails the run on any serious or critical violation; moderate findings are reported.
- **Lifecycle.** 5 warm-up and 50 measured cycles of "New drawing area", first frame and close, through the page's own buttons. The run fails unless live areas and canvases return to baseline after every close, the wasm heap grows at most 8 MB between the end of the warm-up and the end of the loop (the growth after cycle 10 is printed as a diagnostic), no "too many WebGL contexts" warning appears, and the first area's canvas is still laid out.
- **Display change.** devicePixelRatio 2, 1.25 and 1 mid-session must keep the logical size and resize only the backing store.
- **Frame time and latency.** The area's frame times (min and max, and the median, p95 and p99 by nearest rank, since a17b278) and the first and steady input latency are recorded. Section 14 judges the frame median, p95 and p99 against the M10 web budgets, and a missing reading fails. The create and dispose times and latency are **recorded, not gated**, by section 14; they are judged against [M11-BUDGETS.md](M11-BUDGETS.md) in [M11-ACCEPTANCE.md](M11-ACCEPTANCE.md). On `b0c925c` the area measured 3.5 / 8.4 / 87.7 ms on WebGL 2 and 20.7 / 45.1 / 100.7 ms on the CPU.
- **Idle.** Two idle seconds with no `requestAnimationFrame` request and no frame.
- The report is `m11-web-<renderer>.json`, with a screenshot (`m11-web-<renderer>.png`).

### Renderer parity (WebGL 2 against the CPU raster)

The layout dump comes from the recorder, so it is the same for both renderers by construction. To check the pixels the two renderers make, `run.mjs` draws the same states on each, reads them back through the test-only `capture` hook and compares them pixel by pixel, at devicePixelRatio 1, 1.25 and 2: the chart, the selected word after the fade, and ink (a pen stroke with rising pressure and a highlighter stroke) at 125%. The canvases share their width; their heights can differ by the header's wrap (the status line names the renderer), so the rows both frames have are compared.

A pixel is **flat** when its 3 × 3 neighbourhood in the CPU frame is one colour, and an **edge** pixel otherwise. Tolerances:

- **flat pixels:** max channel |Δ| ≤ 1 (fills, backgrounds, highlight alpha);
- **edge pixels:** at most 0.5% may differ by more than 48 in a channel. Ganesh and the CPU rasterizer compute anti-aliasing coverage differently (analytic coverage in shaders against scanline coverage), so glyph and stroke edges move by a few levels. The M4 path gallery (state `gallery`, after **G**) is almost all curved, dashed and gradient path edges and allows 1% (CI on the first M4 revision: 0.40%, 0.53% and 0.34% at ratio 1, 1.25 and 2); its flat pixels are held to the same ≤ 1, so a moved or missing shape still fails.

**Result (local, headless Chromium with SwiftShader, 816 CSS px wide):**

| ratio | state | px compared | differing | flat max \|Δ\| | edge max \|Δ\| | edge mean \|Δ\| | edge px over 48 |
|---|---|---|---|---|---|---|---|
| 1 | chart | 585,072 | 19,190 | 0 | 28 | 0.67 | 0 / 61,816 |
| 1 | selected | 585,072 | 19,313 | 0 | 28 | 0.67 | 0 / 62,080 |
| 1 | ink at 125% | 585,072 | 28,428 | 0 | 86 | 2.22 | 15 / 77,806 |
| 1.25 | chart | 913,920 | 29,698 | 0 | 22 | 2.28 | 0 / 81,826 |
| 1.25 | selected | 913,920 | 29,823 | 0 | 22 | 2.27 | 0 / 82,136 |
| 1.25 | ink at 125% | 913,920 | 35,710 | 0 | 79 | 1.95 | 30 / 104,267 |
| 2 | chart | 2,338,656 | 44,634 | 0 | 28 | 2.40 | 0 / 155,561 |
| 2 | selected | 2,338,656 | 44,880 | 0 | 28 | 2.39 | 0 / 156,173 |
| 2 | ink at 125% | 2,338,656 | 55,191 | 0 | 71 | 1.56 | 47 / 194,822 |

Every flat pixel is identical. Text and staff edges differ by at most 28 levels; the only larger differences are on the anti-aliased rims of the ink strokes, under 0.03% of edge pixels. The table is written to `renderer-parity.json` and `renderer-parity.txt` in the parity report and printed in the run summary.

### Frame time and memory by renderer

Local run, headless Chromium (WebGL 2 through SwiftShader, so on the CPU as well), 816 × 900 CSS px, medians over the smoke run (the first WebGL frame, which compiles shaders, is the max):

| | WebGL 2, ratio 1 | WebGL 2, ratio 1.25 | CPU, ratio 1 | CPU, ratio 1.25 |
|---|---|---|---|---|
| frame time, median (max) | 0.6 ms (65 ms) | 0.6 ms (69 ms) | 23.5 ms (33 ms) | 39.7 ms (75 ms) |
| input latency, median | 0.7 ms | 0.6 ms | 23.6 ms | 38.4 ms |
| ink latency, median | 0.9 ms | 1.0 ms | 22.6 ms | 37.0 ms |
| ink frame time, median | 0.7 ms | 0.8 ms | 19.9 ms | 35.9 ms |
| wasm heap | 24.1 MB | 24.1 MB | 24.1 MB | 24.1 MB |
| JS heap used | 9.5 MB | 11.3 MB | 29.8 MB | 40.2 MB |
| Skia GPU resources (after ink) | 5.4 MB (6.5 MB) | 6.1 MB (7.8 MB) | – | – |

WebGL removes the per-frame CPU raster and the `putImageData` copy (and the JS-side garbage of the copied frames). Its frame time is the CPU side only: the GPU work runs in the browser's GPU process afterwards. Numbers on a real GPU and display are **pending** a hands-on check.

The screenshots (`web-<renderer>-*.png`) and both dumps are uploaded with the parity report.

The desktop reference is the native Linux build on the CI runner; the macOS and Windows desktop jobs keep their own recorder and PDF tests.

## CI

`.github/workflows/web.yml` runs on GitHub-hosted `ubuntu-24.04` (free for a public repository) on push, pull request and `workflow_dispatch`. It:

1. installs the wasm target, poppler-utils (for `scripts/validate-print.py`), the system clang, libclang 20 (or 19; Ubuntu 24.04's default 18 is too old), and the Emscripten SDK (cached);
2. restores the cached Cargo and `target/web` directories;
3. runs `STAVRO_INSTALL_BROWSER=1 ./scripts/web.sh package`, which builds, runs the parity diff, the smoke and ink tests on both renderers and the renderer pixel parity, then zips and checks the site. Headless Chromium on the runner has no GPU; `run.mjs` launches it with `--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist` so WebGL 2 runs on SwiftShader (override with `STAVRO_CHROMIUM_ARGS`; `STAVRO_RENDERERS=cpu` skips WebGL).

It uploads these artifacts:

- **`stavro-graphics-web-<sha>-r<attempt>.zip`**, the runnable site: `index.html`, `app.js`, `stavro-graphics-web.js`, `stavro_graphics_web.wasm`, the font licences and a one-line `README.txt` on how to serve it;
- **`stavro-graphics-web-parity-<sha>-r<attempt>`**: both dumps, `parity-report.json` and the screenshots.
- **`m8-comparison-web-<sha>-r<attempt>`** (since M8): `m8-text-check-*.json`, `m8-geometry-web-*.json` and the text screenshots.
- **`m9-comparison-web-<sha>-r<attempt>`** (since M9): the print suite's files from inside the wasm build (`m9-*.pdf`, `m9-*.png`, the page ops, `print-check.json`), `poppler-check.json` from `scripts/validate-print.py` and the print preview screenshots.
- **`m10-comparison-web-<sha>-r<attempt>`** (since M10): `m10-perf-web-gl.json` and `m10-perf-web-cpu.json`, the performance reports with growth per run, recovery and idle. `scripts/perf-summary.py` prints their budget tables in the run summary.
- **`m11-comparison-web-<sha>-r<attempt>`** (since M11): `m11-web-gl.json` and `m11-web-cpu.json` (section 14 with the in-wasm integration report), the ARIA snapshots, the mirror HTML, the screenshots and `web-metrics.json`. `scripts/regression-summary.py` adds the regression table to the run summary.
- **`packages-npm`**: the npm tarball. A second job installs it in a clean project and runs it ([PACKAGING.md](PACKAGING.md)).

The run summary links both and prints the parity numbers.

## Running locally

```sh
# once: rustup target add wasm32-unknown-emscripten; install and activate emsdk 6.0.9
source /path/to/emsdk/emsdk_env.sh
STAVRO_INSTALL_BROWSER=1 ./scripts/web.sh package   # dist/web/site, dist/web/parity, dist/web/stavro-graphics-web.zip
cd dist/web/site && python3 -m http.server 8000      # then open http://localhost:8000/ (add ?renderer=cpu for the fallback)
```

`/index.html?device-check` measures the browser it is opened in against the M10 and M11 budgets and shows a report to save ([DEVICE-RESULTS.md](DEVICE-RESULTS.md)).
