# M5 acceptance, per target

This file covers roadmap M5, "Images and offscreen" ([ROADMAP.md](ROADMAP.md)). A milestone is complete only when **all four targets pass**. Each M5 item is listed below for every target, with the evidence behind each cell.

The same CI runs also repeat the M0 to M4 checks unchanged:
- M0 web parity stays at maximum difference 0 in every category.
- All M1 ink fixtures and the M2 motion and M3 viewport replay fixtures still match.
- The M2 `--motion-check`, M3 `--viewport-check` and M4 `--paths-check` pass.

See [M0-ACCEPTANCE.md](M0-ACCEPTANCE.md) to [M4-ACCEPTANCE.md](M4-ACCEPTANCE.md). The M0 chart's recorded ops are still pinned by hash per OS (`demo/tests/m0_ops.rs`) and still match.

**Revision under test:** `e521a32`. This file and the roadmap note are added in the next commit, which changes documentation only.

**CI runs (all on this revision):**
- Demo (Windows, Linux): [49759392173](https://github.com/devswartz/stavro-graphics/actions/runs/49759392173)
- Stavro Graphics Apple (macOS app, iPad build): [49759392245](https://github.com/devswartz/stavro-graphics/actions/runs/49759392245)
- Web: [49759392338](https://github.com/devswartz/stavro-graphics/actions/runs/49759392338)

Cell values:
- **pass**: a check ran in CI on that target and passed.
- **fail**: a check ran and failed.
- **pending**: needs a person with real hardware.
- **n/a**: the target has no such path.

## What is under test

The library adds one module, `stavro_graphics::image` (`src/image.rs`), and two painter calls:

- **`Image`**: an opaque, reference-counted handle to backend pixels (a decoded bitmap or an offscreen surface's content). It has a pixel size, a scale and an `ImageId` that is new for every content change, so a stale cache shows up as an old id.
- **`Painter::draw_image(image, src, dst, opacity)`**: crop (`src`, in image units) and scale (`dst`) in one call.
- **`Painter::save_layer(&Layer)`**: draws into a layer that is composited once, on the matching `restore`, with:
  - an opacity;
  - a `Blend` (normal, multiply, screen, darken, lighten);
  - an optional `Mask`: `Mask::Paint` (a solid colour or a gradient, for example a fade) or `Mask::Image` (an image's alpha);
  - an optional `Shadow` (offset, blur, colour).

  Layers nest, and the current transform and clip apply as usual.
- **`Offscreen`**: a trait a host's backend supplies. `render(view, width, height, scale, recycle)` renders any `View` once into a surface compatible with the host's target and returns an `Image`. If the old image is handed back while it is the only handle, its surface is recycled. Plain-data errors: `OffscreenError`.
- **`CountingPainter`**: wraps any painter and counts glyph runs, images, layers and fills, so a host or test can see what a pass cost.
- **Recorder**: `Op::DrawImage` (id, size, `src`, `dst`, opacity) and `Op::SaveLayer`.
- **Skia** (`stavro-graphics-skia`):
  - `decode_image`, `image_from_rgba`.
  - `OffscreenPool` (CPU raster surfaces, with `OffscreenStats`: renders, surfaces created and reused, live surfaces).
  - `GlSurface::offscreen`: render targets on the same GL context, drawn back as textures. It has `readbacks()` (always 0 on the drawing path) and `gpu_resource_count()`.
  - In the PDF, layers with a mask or shadow become images with soft masks (`/SMask`), rasterized at 288 dpi. Everything else on the page stays vector.

`Surface` stays concrete in each backend: the portable traits name only `Painter`, `View`, `Image` and `Offscreen`. There is **no mesh API**; M7 decides it.

### The board (the demo, `demo/src/board.rs`)

The demo owns the pages, annotations and cache policy. The board is a 576 × 560 card under the M4 gallery. **J** eases the viewport down to it, and **0** comes back.

| Panel | Contents |
|---|---|
| Photo | a generated 480 × 320 photo, cropped and scaled; a radial vignette mask fades its corners; translucent text over it; a multiply highlighter and a translucent shape |
| Image mask, blend, gradients, shadows | the photo through an image mask (a brush shape's alpha); linear and radial gradient fills; drop shadows on cards |
| Cached page | a note page ("Evening Hymn": title, two verses, a staff with two notes) and its hand-drawn annotations (a loop, an underline, a check mark, an arrow, a star), each cached in an offscreen surface; a 40% thumbnail of the same caches; **Y** slides the cached page as a moving layer; **W** edits the annotation; **U** turns the page cache off and on |

The cache policy:
- The cache scale is device × zoom × board scale.
- The host calls `FixtureChart::refresh_caches(&mut dyn Offscreen, device_scale)` before a pass. It does nothing unless the board is in view.
- An edit re-renders only the annotation cache, at once, into its recycled surface.
- An eased zoom reuses the caches while it runs and re-renders them once at the new scale when it ends.
- Print draws the board directly as **page 3** of each platform's PDF, so the page text stays vector text.

## Evidence names

- **T:name**: a Rust test run by `cargo test --workspace --locked` in every Rust CI job. They live in:
  - `src/image.rs` and `src/recording.rs`;
  - the Skia backend tests;
  - `demo/src/images_check.rs` (the whole suite);
  - `ffi/tests/engine.rs` (`images_check_passes_through_the_ffi`, `the_engine_refreshes_the_board_caches_only_when_needed`);
  - `demo/tests/export.rs` (`the_m4_page_is_vector_and_the_m5_page_has_masked_images`, `the_validator_rejects_a_misplaced_board`).
- **IC**: `--images-check [dir]`, the M5 acceptance run, headless (`demo/src/images_check.rs`). It drives the real chart and board with the hosts' own `refresh_caches` call, on a controlled clock.
  - It prints a JSON report and exits 1 on any failure. With a directory it also writes `m5-board.png` and `images-check.json`, which CI uploads as `m5-comparison-<platform>-<sha>-r<attempt>`.
  - Where CI runs it:
    - the packaged binary on Windows (`scripts/windows.ps1`) and Linux (`scripts/linux.sh`);
    - the demo binary on macOS (`scripts/macos.sh smoke`);
    - the AppKit app through the FFI (`"Stavro Graphics M0" --images-check` in `scripts/macos.sh package`);
    - inside the wasm build in Chromium, on both renderers (W).
  - Its sections:
  - **agree**: cached against direct pixels in the page's rectangle at device scales 1, 1.25 and 2, at rest and after the page has slid. Tolerance: channel difference ≤ 2, and at most 0.02% of pixels over it. The thumbnail difference is reported.
  - **moving**: a whole Y slide (25 frames) with the caches on, then again with them off. With caches on, the slide has:
    - 0 text layouts;
    - 0 page and annotation renders;
    - 0 surfaces created;
    - 4 glyph runs per frame (the board's own labels) instead of 14.

    With caches off, the page renders twice per frame (page and thumbnail: 50 renders).
  - **edit**: W re-renders only the annotation cache (page false, annotation true), into a recycled surface (0 created, 1 reused). The frame changes (392 pixels) and still equals the direct render.
  - **zoom**: an eased zoom step makes 0 offscreen renders during its 13 frames and 2 at rest, at the new cache scale.
  - **layers**: pixel probes for the photo crop, the vignette (corner paper, centre photo), the image mask (inside photo, outside paper), the multiply highlighter and the shadows.
  - **idle**: after the slide, 0 frames requested in 2 seconds.
  - **reference**: the board at 100%, device scale 1, against the committed `assets/reference/m5-board.png` (rendered on Linux x86_64), with the M4 tolerance (mean ≤ 1.0, ≤ 0.4% of pixels over 48).
- **PDF**: `scripts/validate-pdf.py` on each platform's print sheet (all three desktop jobs; on macOS both the demo's and the app's PDF). The file has exactly three pages; pages 1 and 2 keep their M0 and M4 checks. On page 3:
  - `pdfimages` lists at least 2 images and at least 2 soft masks;
  - the panel titles and the cached page's text ("Evening Hymn", verse lines) are real text;
  - nothing is printed outside the board;
  - a 96 dpi render cropped to the board matches the reference capture (mean ≤ 4.0, at most 3% of pixels over 48; Poppler rasterizes it, not Skia).

  T `the_validator_rejects_a_misplaced_board` moves the board 72 points down and expects `FAIL  page 3`.
- **SW**: Swift package tests against the real engine: `testImagesCheckPassesThroughTheEngine` (IC through the FFI).
- **S**: the winit window smoke run (`--smoke`). It has a new `images` segment, run through the window's real draw path:
  - J to the board, then a Y slide: frames, cached draws, and 0 layouts, page renders, offscreen renders and surfaces created while moving;
  - a W edit (which cache refreshed);
  - the pool's counters;
  - frame time.

  Frame time, input latency, memory and the two idle seconds come from the whole run.
- **W**: the web CI run (`web/parity/run.mjs`, section 8), on both renderers (WebGL 2, the default, and `?renderer=cpu`), each at device pixel ratios 1 and 1.25:
  - IC passes inside the wasm build and its report is kept (`m5-images-check-<renderer>.json`).
  - The page makes no offscreen render while the board is out of view.
  - J brings the board into view with 2 cache renders.
  - During a Y slide:
    - no layout, page render, offscreen render or surface allocation;
    - every frame draws the cached page;
    - **0 GPU-to-CPU readbacks**.
  - W refreshes only the annotation into a reused surface.
  - A screenshot is kept, and two idle seconds pass with 0 `requestAnimationFrame` requests and 0 frames.
  - The renderer parity section compares the board between WebGL 2 and the CPU raster at DPR 1, 1.25 and 2.
- **P**: web parity (`web/parity/diff.mjs`): the wasm and native layout and op dumps, now including the board's image, layer and annotation ops, differ by 0.

## Demonstration

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Image behind translucent text, vector shapes and handwritten annotations | pass | pass | pass | pass | board "Photo" and "Cached page" panels; IC `layers`, `reference`; W screenshots |
| Crop, scale, mask and fade layers independently | pass | pass | pass | pass | `draw_image` src/dst crop and scale; vignette `Mask::Paint` fade, `Mask::Image` brush, layer opacity, multiply blend: IC `layers` probes |
| Render a View once to an offscreen Surface and reuse it as a thumbnail and as a moving layer | pass | pass | pass | pass | IC `moving` (0 page renders in 25 frames, the page drawn as one image), `agree` (thumbnail reported); S `images`; W |
| Gradients and shadows | pass | pass | pass | pass | board panels; IC `layers` (shadow under the page and cards) |
| PDF page with images, soft masks and transparency | pass (page 3: 8 images, 8 `/SMask`) | pass | pass (page 3: 8 images, 8 `/SMask`) | n/a (no PDF on the web) | PDF |
| The demo owns pages, annotations and cache policy | pass | pass | pass | pass | `demo/src/board.rs`; the library has only `Image`, `Layer`, `Offscreen` |
| No M7 mesh API | pass | pass | pass | pass | design |

## Pass criteria

| Condition | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Cached and directly rendered content agree at the intended resolution | pass (max channel difference 1, 0 outliers at 1, 1.25 and 2×) | pass (max 1, 0 outliers; demo binary and the app through the FFI) | pass (max 1, 0 outliers) | pass (max 1, 0 outliers; WebGL 2 and CPU builds) | IC `agree` (tolerance ≤ 2, ≤ 0.02%); IC `zoom` (re-rendered at the new scale at rest) |
| Moving a cached page avoids repeated text layout and painting (instrumented) | pass (0 layouts, 0 page renders, 0 surfaces in 25 frames; S: 13 slide frames, 0 / 0 / 0 offscreen renders) | pass (IC as Windows; S: 4 slide frames, 0 / 0 / 0) | pass (IC as Windows; S: 15 slide frames, 0 / 0 / 0) | pass (GL and CPU, DPR 1 and 1.25: 0 layouts, 0 renders, 0 surfaces; 23 / 18 GL and 7 / 5 CPU slide frames) | IC `moving`; S `images`; W `BoardCounters` and `OffscreenStats` |
| Editing an annotation refreshes the affected content | pass (annotation only, surface reused, 392 px changed) | pass | pass | pass | IC `edit`; S `edit_refreshed`; W |
| Resource reuse | pass (2 surfaces created for the session, 1 reused on edit; 2 live) | pass | pass | pass (2 created, 1 reused, 2 live; GL resource count 57 to 62) | IC, S `offscreen`, W `offscreen`, `gpu_resources` |
| No avoidable GPU-to-CPU copies on accelerated backends | n/a (CPU raster window) | n/a (CPU raster offscreen; see notes) | n/a (CPU raster window) | pass (WebGL 2: 0 readbacks while sliding; caches are GL render targets drawn back as textures) | W `readbacks` (counted by `GlSurface`) |
| Board matches the reference across targets | pass (mean 0.145, 0.015% strong, max 79) | pass (mean 0.073, 0.0014% strong, max 59) | pass (mean 0, the reference machine) | pass (mean 0.0097, max 2, 0 strong; GL against CPU: flat max 1, edge off 0.034% / 0.025% / 0.013% at DPR 1 / 1.25 / 2) | IC `reference` (mean ≤ 1.0, ≤ 0.4% over 48); W renderer parity (board edge ≤ 1%) |
| PDF board matches the reference | pass (mean 2.47, 1.72% strong) | pass (mean 2.47, 1.72% strong; demo and app PDFs) | pass (mean 2.47, 1.72% strong) | n/a | PDF (mean ≤ 4.0, ≤ 3%) |

**Accelerated backends:** the web page's default renderer is WebGL 2 (Skia Ganesh), and its offscreen caches are GPU render targets on the same context. The desktop demo windows (winit + softbuffer) and the CPU web fallback are CPU raster. The macOS and iPad apps present through the platform but render their offscreen caches on the CPU raster (see the notes).

## Every target

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| M0 re-run (parity Δ = 0) | pass | pass | pass | pass (every category 0.00e+0; PARITY OK) | Same CI jobs; T `m0_chart_ops_are_unchanged` |
| M1 ink replays | pass | pass | pass | pass | `--replay-check`, S; P ink replay 0.00e+0 |
| M2 motion checks | pass | pass | pass | pass | `--motion-check`, S animation, W motion (sum 500) |
| M3 viewport checks (rest exactly at last + 200 ms) | pass (S 1.6105100000000008, rest 200.000 ms, visible 209.5 ms) | pass (S 1.6105100000000008, rest 200.000 ms, visible 254.0 ms) | pass (S 1.6105100000000008, rest 200.000 ms, visible 203.7 ms) | pass (VC in wasm; wheel 161.0510%) | `--viewport-check`, S navigation, W |
| M4 path checks | pass | pass | pass | pass | `--paths-check`, PDF page 2, W section 7 |
| Board render time (CPU raster, 576 × 560 at 4/3) | 26.3 ms | 19.2 ms | 13.0 ms | wasm: 67.5 ms (GL page), 68.3 ms (CPU page) | IC `reference.render_ms` |
| Frame time | board slide median 15.55 ms (max 16.39; 13 frames); navigation median 6.54 ms | board slide median 14.44 ms (max 18.34; 4 frames, see notes); navigation median 2.64 ms | board slide median 11.50 ms (max 11.83; 15 frames); navigation median 4.26 ms | board slide, GL: median 2.5 / 2.8 ms (max 5.9; 23 / 18 frames). CPU: median 68.5 / 107.9 ms (7 / 5 frames). DPR 1 / 1.25 | S `images.frame_ms`, `navigation.frame_ms`; W `slide_frame_ms` |
| Input latency (first / steady median) | 5.06 / 5.57 ms (max 16.23; 22 inputs) | 2.50 / 2.19 ms (max 14.66; 22 inputs) | 4.47 / 3.80 ms (max 11.43; 22 inputs) | Board keys (J, Y, W, U). GL: 6.4 / 12.1 ms and 6.5 / 17.1 ms (one 226 ms outlier at DPR 1.25). CPU: 28.9 / 71.7 ms and 38.4 / 122 ms. DPR 1 and 1.25 | S `input_latency_ms`; W `input_latency` |
| Memory | RSS 45.1 MB | RSS 125.5 MB (winit demo, with the system frameworks; M4: 120.4 MB) | RSS 37.9 MB | wasm heap 48.9 MB (58.8 MB after the CPU suite); JS heap 9.5 MB (48 MB at CPU DPR 1.25) | S `rss_mb`; W metrics |
| 0 frames requested in 2 idle seconds | pass | pass | pass | pass (0 rAF, 0 frames on the board; GL and CPU, DPR 1 and 1.25) | S `idle_frames_requested` 0; IC `idle`; W |
| CI publishes desktop apps, web ZIP and comparison files (M5 capture, image report, PDF with the M5 page) | pass | pass | pass | pass | Run links above; artifacts `m5-comparison-<platform>-<sha>-r<attempt>`, `stavro-graphics-web-parity-…` (board screenshots, `m5-images-check-*.json`) |

## Hands-on rows (PENDING, for Devon)

| Check | Windows | macOS | Linux | Web | iPad |
|---|---|---|---|---|---|
| J eases down to the board; the photo, text over it, masks, gradients and shadows look as their titles say; 0 comes back | pending | pending | pending | pending | pending (scroll down past the gallery) |
| Y slides the cached page smoothly with no flicker or blur; the thumbnail matches the page | pending | pending | pending | pending | pending |
| W changes the annotation at once (arrow, colour); U off and on shows no visible difference | pending | pending | pending | pending | pending |
| After a zoom, the page and annotations sharpen at rest (no lasting blur) | pending | pending | pending | pending | pending (pinch) |
| The printed PDF page 3 shows the photo, soft fades and shadows, with selectable text | pending | pending | pending | n/a | n/a |

## Departures and notes

- **Caching is not faster on the CPU raster here.** The requirement is to avoid repeated text layout and painting, and the counters show that. On the CPU raster, though, the whole board costs more per frame with the caches than without:
  - Linux IC: 9.9 ms cached against 7.5 ms direct;
  - Windows: 14.8 against 11.7;
  - macOS: 15.9 against 13.5;
  - wasm: 85 to 92 against 65 to 69.

  The page has only five glyph runs, and drawing two filtered 430-pixel-high images costs more than drawing those few runs. Caching pays off for pages with heavy text or paths, and on the GPU (WebGL 2 slide frames: 2.5 ms median). Cache policy is the demo's, so a host can turn it off (U).
- **The PDF rasterizes filtered layers.** Skia's PDF backend cannot express a layer with a mask filter or a shadow as vectors, so those layers (the photo's vignette and image mask, the shadows) become images with `/SMask`. Their resolution is 288 dpi, a power of two of 72; at 200 dpi the MediaBox picked up a rounding error (792.00006) and failed the page-size check. The page is drawn so that only the paper rectangles cast shadows, which keeps "Evening Hymn" and the rest of the page as real text.
- **Annotation points are snapped to 1/1024 unit.** The board's hand-drawn strokes and star are made with `sin` and `cos`, which are not correctly rounded. Native and wasm differed by one ulp, a draw-op difference of 1.78e-15 in web parity, under the 0.01 tolerance but not 0. Snapping the generated points (far below a pixel) makes every category exactly 0.
- **Offscreen caches on Apple are CPU raster.** The macOS and iPad apps render through the Rust engine. The engine's `OffscreenPool` keeps the caches on the CPU raster and refreshes them before each frame, and only while the board is in view (`ffi/src/lib.rs`, `offscreen_summary()`). No GPU-to-CPU copy is involved. A Metal offscreen path is a later step.
- **GL against CPU on the board.** The board has many antialiased curves, gradients and blurred shadows, so it uses the gallery's 1% edge tolerance. At most 0.034% of edge pixels go over it. Every flat pixel is within 1.
- **Windows reference.** Windows differs strongly on 0.015% of the board's pixels (mean 0.145; antialiased text from a different font scaler), well inside the tolerance.
- **Web CPU fallback frame time.** With `?renderer=cpu`, each frame rasterizes the whole board in wasm (68 to 108 ms per slide frame). The fallback exists for browsers without WebGL 2. The default WebGL 2 renderer slides the cached page at 2.5 to 2.8 ms.
- **macOS window smoke.** As in M2 to M4, `thread::sleep` oversleeps on the hosted macOS runner, so the real-clock runs see fewer frames. Rate independence is checked by IC's controlled clock.
- **No mesh API.** As the roadmap asks, M7 decides the public mesh interface.
