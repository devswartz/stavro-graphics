# Web target (M0)

The M0 demo chart runs in a browser. The page draws the same `FixtureChart`, from the same Rust source, as the desktop and Apple hosts. It also uses the same `FontBook`, SkParagraph `TextMeasure` and `SkiaPainter`, the same bundled fonts, and the same fixture (`assets/fixture/chart.cho`). It is all compiled to WebAssembly for `wasm32-unknown-emscripten`. The crate is `stavro-graphics-web` (`web/`), with `#![forbid(unsafe_code)]`.

## Route and tradeoffs

**Chosen: skia-safe 0.159 on `wasm32-unknown-emscripten`, with Skia built from source.** Every crate above the browser glue is unchanged:

- `stavro-graphics`, `stavro-graphics-skia` and `stavro-graphics-demo` compile for wasm as they are.
- The demo needed no `cfg` at all.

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
- **Size.** `stavro_graphics_web.wasm` is 11.8 MB (3.9 MB gzipped). Skia, ICU data and the three bundled fonts are inside it. The web ZIP is 4 MB.
- **Toolchain pin.** The build is pinned to Emscripten SDK **6.0.9**, the version rust-skia 0.159 uses, set in `scripts/web.sh` and `web.yml`. The link prints one harmless warning: `WASM_BIGINT is deprecated`, from a flag rustc passes.

### Rendering: CPU now, WebGL 2 as a follow-up

M0 web renders in software. A CPU Skia `RasterSurface` sized to `ceil(css × devicePixelRatio)` is drawn at the device pixel ratio, and its RGBA pixels are copied to the canvas with `putImageData`. CLAUDE.md allows software rendering for M0 on every platform. It keeps the browser host free of GPU state, and it works headless in CI.

WebGL 2 is the preferred follow-up and is mostly plumbing. The page creates a WebGL 2 context. The wasm builds `skia-safe` with the `gl` feature and wraps framebuffer 0 with `gpu::surfaces::wrap_backend_render_target`. That surface then needs a `SkiaPainter`, which is the blocker:

- **Blocker:** `SkiaPainter::new` is `pub(crate)` in `skia/`.
- **Fix:** make it public, or add a GL `Surface` beside `RasterSurface` in `stavro-graphics-skia`.

`skia/` belongs to the backend crate and was out of scope for this change. The software path would stay as the fallback when WebGL 2 is unavailable.

## The host

- **`web/src/host.rs`** is portable and tested natively. It holds:
  - the page-width policy: the page follows the canvas width minus 48 CSS px, with a minimum of 240 and a lyric size of 16, as in the native apps;
  - the input-line parser;
  - `Host`, which owns the `FontBook` and `FixtureChart`, routes input through `stavro_graphics::dispatch`, and re-wraps on resize. Re-wrapping keeps zoom, pan and the selection.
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
| Two-finger touch pinch | `zoom` (midpoint anchor, distance ratio) and `pan` (midpoint motion) | `Zoom`, `Pan` |
| Wheel or two-finger scroll, one-finger drag | `pan dx dy t` | `Pan` |
| An unmodified printable key, no repeat or IME composition (Z toggles 100%/125%) | `key k t` | `Key` |
| `ResizeObserver`, or a change in `devicePixelRatio` | `resize w h dpr` | the host re-wraps (width) or reallocates the surface (dpr) |

Zoom samples are never merged; only consecutive `resize` lines collapse. `devicePixelRatio` changes the raster size only. The logical layout depends on the CSS width alone, and both the parity test (density cases) and a unit test check this.

The web has no stylus samples yet. A `pointerType == "pen"` mapping to `Event::Stylus` is a natural addition, but nothing requires it in M0.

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
- **Within 0.01 logical units** (1/100 pt, far below a device pixel at any density): every coordinate, size and scale.

A negative control confirms the diff is live. It flags a 0.02 glyph shift, a changed glyph ID, a changed font ID and a changed line, and it accepts a 0.005 shift.

**Result (local and CI):** 13,829 values compared, including 1,638 positioned glyphs.

- **Max |Δ| = 0** in every category: baselines, chord anchors, glyph positions, notehead origins, stems, staff lines, clips, fills and transforms, word boxes, and text bounds. The web layout is bit-identical to the desktop layout.
- Line breaks are identical in all six cases.
- The three density cases are identical to each other.

The same script also smoke-tests `index.html` at devicePixelRatio 1 and 1.25:

- the chart renders;
- the canvas is `ceil(css × dpr)` pixels;
- a click runs the fade over several frames and the loop settles;
- the word's box turns amber;
- ctrl-wheel redraws;
- a resize to 488 CSS px re-wraps and redraws;
- after the last repaint, two idle seconds make **no `requestAnimationFrame` request and draw no frame** (the page wraps `requestAnimationFrame` with a counter);
- the page logs no errors.

It also measures and prints, per ratio (and writes `web-metrics.json` into the parity report artifact and the run summary):

- **frame time**: `app.js` records the time from draining the input queue to the finished frame copied to the canvas (input handling, layout, CPU raster in wasm, copy);
- **memory**: the size of the wasm heap and, in Chromium, `performance.memory.usedJSHeapSize`;
- **input latency**: `performance.now()` at the DOM event handler to the moment `putImageData` has copied the resulting frame (six real Playwright inputs: one click and five ctrl-wheel zooms). It excludes the browser's own compositing and the display scan-out, which headless Chromium cannot show. Hands-on latency on a real display is **pending**.

The screenshots and both dumps are uploaded with the parity report.

The desktop reference is the native Linux build on the CI runner; the macOS and Windows desktop jobs keep their own recorder and PDF tests.

## CI

`.github/workflows/web.yml` runs on GitHub-hosted `ubuntu-24.04` (free for a public repository) on push, pull request and `workflow_dispatch`. It:

1. installs the wasm target, the system clang, libclang 20 (or 19; Ubuntu 24.04's default 18 is too old), and the Emscripten SDK (cached);
2. restores the cached Cargo and `target/web` directories;
3. runs `STAVRO_INSTALL_BROWSER=1 ./scripts/web.sh package`, which builds, runs the parity diff and the smoke test, then zips and checks the site.

It uploads two artifacts:

- **`stavro-graphics-web-<sha>-r<attempt>.zip`**, the runnable site: `index.html`, `app.js`, `stavro-graphics-web.js`, `stavro_graphics_web.wasm`, the font licences and a one-line `README.txt` on how to serve it;
- **`stavro-graphics-web-parity-<sha>-r<attempt>`**: both dumps, `parity-report.json` and the screenshots.

The run summary links both and prints the parity numbers.

## Running locally

```sh
# once: rustup target add wasm32-unknown-emscripten; install and activate emsdk 6.0.9
source /path/to/emsdk/emsdk_env.sh
STAVRO_INSTALL_BROWSER=1 ./scripts/web.sh package   # dist/web/site, dist/web/parity, dist/web/stavro-graphics-web.zip
cd dist/web/site && python3 -m http.server 8000      # then open http://localhost:8000/
```
