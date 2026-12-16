# M4 acceptance, per target

This file covers roadmap M4, "Vector paths" ([ROADMAP.md](ROADMAP.md)). A milestone is complete only when **all four targets pass**. Each M4 item is listed below for every target, with the evidence behind each cell.

The same CI runs also repeat the M0 to M3 checks unchanged. M0 web parity stays at maximum difference 0 in every category, all M1 ink fixtures and the M2 motion and M3 viewport replay fixtures still match, and the M2 `--motion-check` and M3 `--viewport-check` pass ([M0-ACCEPTANCE.md](M0-ACCEPTANCE.md), [M1-ACCEPTANCE.md](M1-ACCEPTANCE.md), [M2-ACCEPTANCE.md](M2-ACCEPTANCE.md), [M3-ACCEPTANCE.md](M3-ACCEPTANCE.md)). The M0 chart's own recorded ops are pinned by hash (`demo/tests/m0_ops.rs`, per OS; the Linux values were taken on `50b5ca3` before any M4 change) and still match. Each OS's PDF page 1 is byte-identical to its M3 page 1 (see the notes).

**Revision under test:** `4361715`. This file and the roadmap note are added in the next commit, which changes documentation only.

**CI runs (all on this revision):**
- Demo (Windows, Linux): [49746356075](https://github.com/devswartz/stavro-graphics/actions/runs/49746356075)
- Stavro Graphics Apple (macOS app, iPad build): [49746356023](https://github.com/devswartz/stavro-graphics/actions/runs/49746356023)
- Web: [49746356109](https://github.com/devswartz/stavro-graphics/actions/runs/49746356109)

Cell values:
- **pass**: a check ran in CI on that target and passed.
- **fail**: a check ran and failed.
- **pending**: needs a person with real hardware.
- **n/a**: the target has no such path.

## What is under test

The library adds one module, `stavro_graphics::path` (`src/path.rs`), and four painter calls. Everything in it is plain data:

- **`Path`**: a list of verbs (move, line, quad, cubic, close) with a `FillRule` (nonzero or even-odd). Builders: `move_to`, `line_to`, `quad_to`, `cubic_to`, `close`, `arc` (elliptical, any start and sweep), `add_circle`, `add_ellipse`, `add_rect`, `add_rounded_rect`, `add_polygon`, `add_polyline`, `add_path` (compound paths), `regular_polygon`. Arcs, circles, ellipses and rounded rectangles become cubic Béziers when built, so every backend draws only five verbs and the recorder compares geometry exactly. `transformed`, `map_points`, `reversed`, `flatten(tolerance)`, `winding` / `contains` and `control_bounds` work on the value.
- **`Affine`**: a general 2D affine map (`translate`, `scale`, `rotate`, `rotate_about`, `then`, `invert`) for rotation, shear and non-uniform scale. The M0 `Transform` (uniform scale plus offset) is unchanged.
- **`Stroke`**: width, `Join` (miter with a miter limit, round, bevel), `Cap` (butt, round, square) and an optional `Dash` (intervals and offset).
- **`Paint`**: solid colour, `Linear` or `Radial` gradient with `GradientStop`s, in the painter's current coordinates.
- **`Painter`** gains `concat(Affine)`, `clip_path(&Path)`, `fill_path(&Path, &Paint)` and `stroke_path(&Path, &Stroke, &Paint)`. All are scoped by the existing `save` / `restore`. A path goes to the painter whole: one call per shape, never one per segment.
- **Recorder**: `Op::Concat`, `Op::ClipPath`, `Op::FillPath`, `Op::StrokePath`; `states(ops)` replays the matrix and clip stack after each op, and `top_level_blocks(ops)` splits a pass into its top-level save/restore blocks.
- **Skia** (`stavro-graphics-skia`) draws them on the CPU raster, the WebGL 2 surface and the PDF document. In the PDF they stay vectors: fills and strokes are PDF path operators and gradients are PDF shadings, with no images.

There is **no mesh API** and no deformation operation yet. `Path::map_points` and `Path::flatten` give a later pass every point of a path, which is all an M7 deformation needs from a path; the painter interface itself is unchanged by that choice. The public mesh interface is decided in M7, as the roadmap says.

### The gallery (the demo, `demo/src/gallery.rs`)

Music and architecture stay in the demo. The gallery is a 576 × 820 card in nine panels, drawn only through the public painter:

| Panel | Contents |
|---|---|
| Shapes and arcs | circle, ellipse, a pie (an arc closed to its centre), rounded rectangle, regular hexagon, an open arc with round caps |
| Bézier curves | a quadratic and a cubic curve with their dashed control polygons and control points |
| Fill rules | a star under nonzero and under even-odd, an even-odd ring, a nonzero frame with a reversed inner contour (compound paths with holes) |
| Joins, caps, dashes | miter, round and bevel joins on a 20-unit bend; butt, round and square caps; dash patterns with offsets |
| Gradients | a linear fill, a radial fill and a linear-gradient stroke |
| Rotation | the tilted ellipse (drawn through `concat(rotate_about)`, with its rotated axes, and outlined again from `Path::transformed` on top: the two coincide), six squares turned by 15° steps about one point |
| Nested transforms and clips | nested transforms, rotation, a rounded-rectangle and a circle path clip and a rectangular clip around a radial fill, then corner markers drawn after the restores (they must show) |
| M0 glyphs, slur and crescendo | a staff with the M0 quarter and half note glyphs (the chart's own glyph IDs and stems), a tilted-ellipse notehead drawn as a path, a slur (a filled crescent of two cubics, thick in the middle and pointed at the ends) and a crescendo hairpin |
| Plan | a small floor plan: outer walls as one even-odd compound path, an interior wall with a door gap, door swings as arcs, windows, a column, a table with chairs, a bay, a dashed beam, dimensions, a north arrow and a scale bar |

The chart draws the gallery under its page, scaled to the page width. **G** eases the viewport down to it (the M3 `scroll_to_easy`), **0** comes back. The gallery is drawn as the **first** top-level block of a pass; the chart's own block follows, byte-identical to M0. The print sheet gets the gallery as **page 2** of each platform's PDF.

## Evidence names

- **T:name**: a Rust test run by `cargo test --workspace --locked` in every Rust CI job. Path unit tests are in `src/path.rs` and `src/recording.rs`; the whole suite runs as a test in `demo/src/paths_check.rs`, through the FFI in `ffi/tests/engine.rs` (`paths_check_passes_through_the_ffi`), and as `the_m4_page_is_vector` and `the_validator_rejects_a_misplaced_gallery` in `demo/tests/export.rs`.
- **PC**: `--paths-check [dir]`, the M4 acceptance run, headless (`demo/src/paths_check.rs`). It prints a JSON report and exits 1 on any failure; with a directory it also writes this target's `m4-gallery.png` and `paths-check.json`, which CI uploads as `m4-comparison-<platform>-<sha>-r<attempt>`. CI runs it from the packaged binary on Windows (`scripts/windows.ps1`), Linux (`scripts/linux.sh`) and macOS (`scripts/macos.sh smoke`), from the AppKit app through the FFI (`"Stavro Graphics M0" --paths-check` in `scripts/macos.sh package`), and inside the wasm build in Chromium (W). Its sections:
  - **joins**: a 20-unit stroke bent at 90° and 60°, at 100%, 125%, 161.051%, 200% and 300%. Every join inks the bevel triangle; round and miter ink past it; only miter inks the miter tip (100 probes). The same two segments as separate subpaths leave the wedge open, so a missing join is detected.
  - **holes**: even-odd stars and rings and a nonzero frame with a reversed inner contour show paper in the holes and ink in the bodies, matching `Path::contains`, at five scales (45 probes). A same-direction ring under nonzero fills its centre: the rule is what opens the hole.
  - **nested**: every save in a whole chart-and-gallery render restores the recorder's matrix and clip stack bit for bit (26 pairs). A Skia render of a four-deep save, transform, rotate, scale, clip and path-clip block followed by a full fill equals the fill alone at device scale 1 and 2 (0 pixels differ).
  - **scaling**: the chart at 100%, 125% and 161.051%, reached through the view's own keys. The recorded path ops are identical at every scale (only the view transform changes). A circle edge, a rounded-rectangle edge and a stroke edge rasterize where the geometry says, within 0.35 px, with at most two partially covered pixels.
  - **m0_glyphs**: the chart's ops with the gallery hidden are an exact suffix of the ops with it shown, and the music panel draws the chart's own glyph IDs (158, 157).
  - **reference**: the gallery at 100%, device scale 1, against the committed `assets/reference/m4-gallery.png` (rendered on Linux x86_64). Tolerance: mean absolute channel difference ≤ 1.0, and at most 0.4% of pixels with a channel difference over 48. A shift of the card by one pixel fails it (2.7% strong, mean 2.4 to the right; 4.3%, mean 3.7 down).
- **PDF**: `scripts/validate-pdf.py` on each platform's print sheet (all three desktop jobs). The file has exactly two pages. Page 1 is the M0 sheet with its M0 checks. On page 2, `pdfimages` lists no images, the panel titles are real text, nothing is drawn outside the gallery region, and a render of the page at 72/0.875 dpi cropped to the gallery matches the reference capture (mean ≤ 4.0, at most 4% of pixels over 48; the PDF rasterizer is Poppler, not Skia). A mirrored reference fails it (mean 25.3, 19.6%), and T `the_validator_rejects_a_misplaced_gallery` moves the gallery 72 points down and expects `FAIL  page 2`.
- **SW**: Swift package tests against the real engine: `testPathsCheckPassesThroughTheEngine` (PC through the FFI).
- **S**: the winit window smoke run (`--smoke`), which now draws a chart whose pass includes the gallery block; frame time, input latency, memory and the two idle seconds come from it.
- **W**: the web CI run (`web/parity/run.mjs`, section 7), on both renderers (WebGL 2, the default, and `?renderer=cpu`), each at device pixel ratios 1 and 1.25:
  - PC passes inside the wasm build (the reference comparison included).
  - **G** eases down to the gallery and settles at 100%; a screenshot of each renderer and ratio is kept.
  - Two idle seconds afterwards: 0 `requestAnimationFrame` requests and 0 frames.
  - The renderer parity section also compares the gallery state between WebGL 2 and CPU.
- **P**: web parity (`web/parity/diff.mjs`): the wasm and native layout dumps, now including path ops, differ by 0.

## Demonstration

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Circles, ellipses, rounded rectangles, polygons, arcs | pass | pass | pass | pass | gallery "Shapes and arcs"; T (`src/path.rs` builders: arc end points, circle and ellipse control points, rounded corners); PC reference |
| Bézier curves (quadratic and cubic) | pass | pass | pass | pass | gallery "Bézier curves"; T; PC reference |
| Compound paths and fill rules (nonzero, even-odd) | pass | pass | pass | pass | gallery "Fill rules" and the plan's walls; PC `holes` (45 probes) |
| Rotation (general affine) | pass | pass | pass | pass | gallery "Rotation": `concat(rotate_about)` and `Path::transformed` give the same outline; PC `nested` |
| Gradients (linear, radial, gradient stroke) | pass | pass | pass | pass | gallery "Gradients"; PDF: `/Shading` present, no images (T `the_m4_page_is_vector`) |
| Stroke joins, caps, dashes | pass | pass | pass | pass | gallery "Joins, caps, dashes"; PC `joins` (100 probes) |
| Tilted ellipse | pass | pass | pass | pass | gallery "Rotation" and the tilted notehead in the music panel |
| Musical slur and crescendo | pass | pass | pass | pass | gallery music panel (a filled two-cubic crescent; a hairpin whose acute join falls back to a bevel under the miter limit) |
| Simple architectural plan | pass | pass | pass | pass | gallery "Plan" |
| M0 music glyphs kept as a comparison | pass | pass | pass | pass | PC `m0_glyphs` (glyph IDs 158 and 157, the chart's ops an exact suffix); T `m0_chart_ops_are_unchanged` |
| Music and architecture stay in the demo; no mesh API | pass | pass | pass | pass | `demo/src/gallery.rs`; the library has no notation, plan or mesh types |
| PDF renders paths as vectors | pass (page 2: 0 images) | pass | pass (page 2: 0 images) | n/a (no PDF on the web) | PDF |

## Pass criteria

| Condition | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Paths scale cleanly | pass | pass | pass | pass (PC in wasm) | PC `scaling`: identical path ops at 100%, 125% and 161.051%; circle, rounded-rectangle and stroke edges within 0.35 px of the geometry, at most one partial pixel each (measured); PC `joins` and `holes` at five scales |
| Joins meet | pass | pass | pass | pass | PC `joins`: 2 angles × 3 joins × 5 scales, plus the detected missing join |
| Holes remain open | pass | pass | pass | pass | PC `holes` (even-odd star and ring, reversed inner contour under nonzero, the same-direction ring filled as a control) |
| Nested transforms and clips restore correctly | pass | pass | pass | pass | PC `nested`: 26 save/restore pairs restore the recorder state bit for bit; four-deep Skia block then a full fill = the fill alone (0 pixels differ at device scale 1 and 2) |
| The renderer can accept a later deformation operation | pass | pass | pass | pass | design: a path is plain data with `map_points` / `flatten`; every backend draws only five verbs. No mesh API until M7 |
| Geometry matches across targets within documented tolerances | pass (reference: mean 0.044, 14 strong pixels, max 72) | pass (reference: mean 0.016, 0 strong pixels, max 44) | pass (mean 0, the reference machine) | pass (mean 0.0003, max 1, 0 strong; GL against CPU: flat max 0, edge off 0.40% / 0.53% / 0.34% at DPR 1 / 1.25 / 2) | PC `reference` (tolerance mean ≤ 1.0, ≤ 0.4% over 48); W renderer parity (flat ≤ 1, gallery edge ≤ 1%); P `paths` 0.00e+0 |
| PDF gallery matches the reference | pass (mean 1.81, 1.36% strong) | pass (mean 1.81, 1.36% strong; demo and app PDFs) | pass (mean 1.81, 1.36% strong) | n/a | PDF (tolerance mean ≤ 4.0, ≤ 4%) |

## Every target

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| M0 re-run (parity Δ = 0) | pass | pass | pass | pass (every category 0.00e+0, including the new path category; PARITY OK) | Same CI jobs; T `m0_chart_ops_are_unchanged` |
| M1 ink replays | pass | pass | pass | pass | `--replay-check`, S; P ink replay 0.00e+0 |
| M2 motion checks | pass | pass | pass | pass | `--motion-check`, S animation (sum 500), W motion (sum 500) |
| M3 viewport checks | pass (S scale 1.6105100000000008, rest 200.000 ms after the last zoom, visible 211.2 ms) | pass (S 1.6105100000000008, rest 200.000 ms, visible 294.3 ms) | pass (S 1.6105100000000008, rest 200.000 ms, visible 216.4 ms) | pass (VC in wasm; wheel 161.0510%) | `--viewport-check`, S navigation, W |
| Recorded input replayed | pass | pass | pass | pass | `assets/replay/*.txt` |
| Gallery render time (CPU raster, 576 × 820) | 4.05 ms | 1.87 ms (demo), 2.00 ms (app) | 2.54 ms | wasm: 14.7 ms (GL page), 15.0 ms (CPU page) | PC `reference.render_ms` |
| Frame time | navigation median 6.71 ms (p95 9.14, max 9.35; 24 frames) | navigation median 7.35 ms (p95 7.44, max 10.01; 6 frames, see notes) | navigation median 3.60 ms (p95 3.98, max 4.03; 30 frames) | gallery ease, GL: median 9.6 / 6.1 ms (9 / 11 frames); CPU: median 16.4 / 25.4 ms (13 / 9 frames). DPR 1 / 1.25 | S `navigation.frame_ms` (full CPU repaint and present); W `gallery_frame_ms` |
| Input latency | median 5.14 ms (max 9.56; 18 inputs) | median 3.06 ms (max 6.49; 18 inputs) | median 3.22 ms (max 3.93; 18 inputs) | Navigation, first input / steady median (steady max), DPR 1 and 1.25. GL: 38.3 / 3.6 (17.5) and 4.9 / 5.2 (17.3) ms. CPU: 26.8 / 23.2 (40.0) and 33.7 / 24.7 (58.1) ms. The G press to the gallery (one input, so first only): GL 34.3 and 3.4 ms, CPU 23.5 and 28.1 ms | S `input_latency_ms`; W `input_latency` (`first_ms`, `steady_ms`: only inputs that produce a frame, test hooks excluded) |
| Memory | RSS 41.9 MB | RSS 120.4 MB (winit demo, with the system frameworks; M3: 116.1 MB) | RSS 36.0 MB | wasm heap 26.6 MB (31.9 MB after the CPU path suite); JS heap 9.5 to 10.7 MB in the path section | S `rss_mb`; W metrics |
| 0 frames requested in 2 idle seconds | pass | pass | pass | pass (0 rAF, 0 frames on the gallery; GL and CPU, DPR 1 and 1.25) | S `idle_frames_requested` 0; W |
| CI publishes desktop apps, web ZIP and comparison files (M4 capture, path report, PDF with the M4 page) | pass | pass | pass | pass | Run links above; artifacts `m4-comparison-<platform>-<sha>-r<attempt>` |

## Hands-on rows (PENDING, for Devon)

| Check | Windows | macOS | Linux | Web | iPad |
|---|---|---|---|---|---|
| G eases down to the gallery; every panel reads as its title says; 0 comes back | pending | pending | pending | pending | pending (scroll down past the page) |
| Zoomed to 300% and more, curves, the slur and the plan stay smooth with no faceting; joins have no notches; holes are open | pending | pending | pending | pending | pending (pinch) |
| The M0 notes beside the path-drawn slur and tilted notehead look consistent in weight and position | pending | pending | pending | pending | pending |
| The printed PDF page 2 (open it, zoom in) shows crisp vector curves and smooth gradients | pending | pending | pending | n/a | n/a |
| Motion over the gallery looks smooth at the display's own refresh rate | pending | pending | pending | pending | pending (ProMotion) |

## Departures and notes

- **The gallery is drawn first.** The chart's pass is two top-level blocks: the gallery card, then the chart's own block. Drawing the gallery first keeps the chart's block byte-identical to M0 and leaves the M1 ink, which the chart draws last, on top. Tests that compared a whole pass with M0 now take the chart's block (`top_level_blocks(...).pop()`).
- **M0 op hashes per OS; M4 did not cause the difference.** `m0_chart_ops_are_unchanged` (`demo/tests/m0_ops.rs`, added by this milestone) hashes the chart's block bit for bit. Glyph advances come from each OS's font scaler, so the exact coordinates differed between desktop OSes before M4 as well: the M3 PDFs (`9d34372`) already differ between Linux, Windows and macOS on page 1 (offsets such as 7.8600616 against 7.8600006 pt; Windows against macOS 90 numbers, at most 6e-5 pt; the same glyph sequence everywhere). M4 leaves each OS's page 1 byte-identical to its own M3 page 1 (content stream MD5 equal on Linux, Windows and macOS between `9d34372` and the M4 revision). The Linux hashes were recorded on M3 (`50b5ca3`) and still match; the Windows and macOS hashes were recorded by CI on the first M4 revision and are backed by that PDF identity. The exact cross-target geometry check is unchanged: `web/parity/diff.mjs` (driven by `web/parity/run.mjs`, from `web/src/parity.rs`) compares the wasm build's line breaks, baselines, glyph positions, chord anchors and every painter call with the native Linux build and reports |Δ| 0 in every category (PARITY OK). It now also covers the path ops. Desktop OSes have never been compared to each other exactly: M0 compares them by structure (`demo/tests/fixture.rs`, `demo/tests/parity.rs`) and by the tolerances in M0-ACCEPTANCE.md.
- **Reference tolerance.** The reference capture is rendered on Linux x86_64. Windows differs strongly on 14 pixels (mean 0.044; macOS on none, mean 0.016; antialiased edges, most likely the small labels from a different font scaler); the tolerance (mean ≤ 1.0, ≤ 0.4% of pixels over 48) sits well under what a one-pixel shift of the card produces (2.7% to 4.3%).
- **GL against CPU on the gallery.** The gallery is almost all curved, dashed and gradient path edges, where Ganesh's coverage and the CPU's differ most: 0.40%, 0.53% and 0.34% of its edge pixels are over 48 at DPR 1, 1.25 and 2. The gallery state allows 1% (the chart keeps 0.5%); every flat pixel is still identical (max 0), so a moved, missing or wrongly filled shape still fails.
- **The PDF comparison is looser** (mean ≤ 4.0, ≤ 4%) because page 2 is rasterized by Poppler, not Skia; it is a placement and content check. Vector-ness is checked structurally (no images, shadings present).
- **`--paths-check [dir]`.** With a directory it also writes `m4-gallery.png` and `paths-check.json`, which CI uploads per platform for side-by-side comparison with `assets/reference/m4-gallery.png`.
- **macOS window smoke frame interval.** As in M2 and M3, `thread::sleep` between smoke frames oversleeps on the hosted macOS runner (interval median 120.4 ms), so the real-clock navigation saw 6 frames and the zoom became visible at 294.3 ms; the rest time is still exactly 200.000 ms after the last zoom at 1.1^5. Rate independence is VC's controlled clock.
- **Frame time is the chart's.** The window smoke run measures the M3 navigation over the page; the gallery's own cost is PC `render_ms` (a full CPU raster of the card) and, on the web, the frames of the G ease.
- **No mesh API.** As the roadmap asks, M7 decides the public mesh interface once the page curl shows what it needs.
