# M7 acceptance, per target

This file covers roadmap M7, "Page curl" ([ROADMAP.md](ROADMAP.md)). A milestone is complete only when **all four targets pass**. Each M7 item is listed below for every target, with the evidence behind each cell.

The same CI runs also repeat the M0 to M6 checks unchanged:
- M0 web parity stays at maximum difference 0 in every category, with draw ops compared exactly (see [WEB.md](WEB.md)).
- All M1 ink fixtures and the M2 motion and M3 viewport replay fixtures still match.
- These checks still pass: the M2 `--motion-check`, M3 `--viewport-check`, M4 `--paths-check`, M5 `--images-check` and M6 `--nested-check`.

See [M0-ACCEPTANCE.md](M0-ACCEPTANCE.md) to [M6-ACCEPTANCE.md](M6-ACCEPTANCE.md). The M0 chart's recorded ops are still pinned by hash per OS (`demo/tests/m0_ops.rs`) and still match.

**Revision under test:** `3677f8e`. The next commit adds this file, the roadmap status and design paragraph, and the M7 notes in WEB.md. It changes no code.

**CI runs (all on this revision):**
- Demo (Windows, Linux): [49786588593](https://github.com/devswartz/stavro-graphics/actions/runs/49786588593)
- Stavro Graphics Apple (macOS app, iPad build): [49786588615](https://github.com/devswartz/stavro-graphics/actions/runs/49786588615) (attempt 2; attempt 1 was cancelled at 15 minutes in the queue with no step started)
- Web: [49786588608](https://github.com/devswartz/stavro-graphics/actions/runs/49786588608)

Cell values:
- **pass**: a check ran in CI on that target and passed.
- **fail**: a check ran and failed.
- **pending**: needs a person with real hardware.
- **n/a**: the target has no such path.

## What is under test

### The library: the public mesh interface (the decision M4 deferred)

The library adds one module, `stavro_graphics::mesh` (`src/mesh.rs`), and one `Painter` method. Both are generic. Nothing in the library knows about pages or curls.

- **`Mesh`** is plain data:
  - `positions: Vec<Point>`: vertex positions in the painter's current coordinates, under its transform and clip like any other call.
  - `texcoords: Vec<Point>`: one per position, in the image's **logical units**. These are the units of a `draw_image` source rectangle, so a mesh over an `Offscreen` image cached at any device scale uses the same numbers. Coordinates outside the image repeat its edge pixels.
  - `colors: Option<Vec<Rgba>>`: optional, one per position. Each multiplies the texture per channel (white leaves it, grey shades it, alpha fades it), interpolated linearly. Shading is therefore part of the same draw, not a second pass.
  - `indices: Vec<u16>`: three per triangle. Later triangles draw over earlier ones.
- **Helpers:**
  - `Mesh::grid(src, dst, cols, rows)` maps an image rectangle onto a rectangle;
  - `validate()` returns a `MeshError`: `LengthMismatch`, `NotTriangles`, `IndexOutOfRange`, `TooManyVertices` (over `MAX_VERTICES` = 65,536) or `NonFinite`;
  - `bounds()`;
  - `locate(t)` finds where a texture point is drawn, in the topmost triangle that contains it. Hit tests and the checks use it.
- **`Painter::draw_mesh(&Image, &Mesh, opacity)`** draws the image through the triangles with bilinear sampling, like `draw_image`.
  - **It is required: there is no default.** A painter that cannot draw a mesh must say so. An invalid mesh or another backend's image is reported by the backend and not drawn. It is never skipped silently.
  - The recorder keeps it as `Op::Mesh(image, mesh, opacity)`. Web parity compares those ops exactly.
  - `CountingPainter` counts meshes (`meshes`).
  - Skia draws it with `draw_vertices` and an image shader, with per-vertex colours in modulate mode. This covers the CPU raster, WebGL 2 (textures stay on the GPU, no readback) and the PDF. A bad mesh is reported as `PaintError::InvalidMesh(MeshError)`, and a foreign image as the existing image error.
- **Why this shape:**
  - Triangles with texture coordinates are what every GPU API and Skia take directly, so a backend draws one call per mesh with no per-triangle host calls.
  - `u16` indices keep a page mesh small (a page is 26 triangles per face).
  - Logical texture units decouple the effect from the cache's density.
  - Colours carry the fold shading inside the same draw.
  - **Not added:** depth, perspective-correct interpolation, blend modes per mesh, or a curl API. Layers (M5) already give opacity, blend, mask and shadow around any mesh.

`Surface` stays concrete in each backend. M7 reuses the M5 `Offscreen`, `Layer` and `Shadow`, the M4 paths and gradients, the M2 `Track` and `VelocityTracker`, the M1 `Ink` and the M6 `Placement` and `Router` unchanged.

### The demo: curl maths and the book

- **`demo/src/curl.rs`**, the curl maths: a reusable effect in the demo crate.
  - The page wraps a cylinder of radius `r`. The cylinder's axis is placed so that **the grabbed page point lands exactly on the pointer** (`Curl::solve(grab, pointer, radius)`).
  - Points before the axis stay flat. Points past it wrap the cylinder, and past half its circumference they lie flat again, mirrored over the fold.
  - `sheet()` builds the front and back meshes of a page. They split at the top of the cylinder, with strips no wider than a chord tolerance.
  - `hit()` is the inverse map: the page point under a view point, front or back.
  - `silhouette()` gives the fold's visible edge.
  - **Every vertex and every shading and shadow point is snapped to 1/1024 page unit**, so every target and the wasm build draw the same numbers (see departures).
- **`demo/src/book.rs`**, the book card: 576 × 432 under the M6 desk.
  - **K** eases the document viewport down to it, and **0** comes back.
  - The card shows an open spread of a three-page document. Each page has a title, text, a staff and seeded M1 ink, and is cached in an M5 offscreen image at device × zoom scale.
  - The right side is the current page. The left side is the back of the page turned before it: paper, with its front showing through mirrored at 16%.
  - **Grabbing.** A press in the 40-unit band along a page's free edge (a corner or anywhere along it) grabs the page. On the left page it grabs the page lying there, to turn it back. Elsewhere on the right page the pen writes ink.
  - **While grabbed:**
    - the page bends under the pointer;
    - its back and the page beneath show;
    - the front shades across the fold (mesh colours);
    - the lifted back casts an M5 layer shadow;
    - a gradient cast shadow on the page beneath starts at the silhouette and moves with the curl.
  - **The app decides the turn on release:**
    - A flick faster than 400 page units per second wins by its direction.
    - Otherwise the side of the spine the grabbed point is on wins.
    - The page then eases to rest from where it is, starting at its release speed.
    - A press on the moving page grabs it again without a jump.
    - `Cancel` (focus loss) sends the page back where it started.
  - **Keys:** **Q** turns forward and **A** turns back, as if flicked.
  - **No page is re-rendered during a turn.** Every page is drawn from its cache, the turning one as two meshes.

## Evidence names

- **T:name**: a Rust test run by `cargo test --workspace --locked` in every Rust CI job:
  - `src/mesh.rs`:
    - `grid_maps_src_onto_dst_and_validates`
    - `validation_names_each_fault`
    - `locate_prefers_the_triangle_on_top`
  - `skia/tests/mesh.rs`:
    - `an_identity_grid_matches_draw_image`
    - `mirrored_texcoords_flip_and_colours_shade`
    - `bad_meshes_and_foreign_images_are_reported_not_skipped`
    - `meshes_print_to_pdf`
  - `demo/src/curl.rs`:
    - `the_grabbed_point_lands_on_the_pointer`
    - `the_mesh_carries_the_grab_within_the_chord_tolerance`
    - `a_sharp_fold_mirrors_the_page_across_the_line`
    - `faces_split_at_the_top_of_the_cylinder_and_the_back_is_mirrored`
  - `demo/src/curl_check.rs`: `m7_acceptance_passes`, which runs the whole suite.
  - `ffi/tests/engine.rs`: `curl_check_passes_through_the_ffi`.
- **CC**: `--curl-check [dir]`, the M7 acceptance run, headless (`demo/src/curl_check.rs`).
  - It drives the real chart and its book through the chart's own `View` entry points, in view coordinates, on a controlled clock, as a host does. Geometry comes from the recorder (exactly what the painter was asked to draw) and pixels from the CPU raster.
  - It prints a JSON report and exits 1 on any failure. With a directory, it also writes the following files, which CI uploads as `m7-comparison-<platform>-<sha>-r<attempt>`:
    - `m7-curl.png`: mid-turn;
    - `m7-curl-far.png`: past the spine;
    - `m7-curl-back.png`: turning back from the left;
    - `m7-curl-2x.png`: device scale 2;
    - `curl-check.json`.
  - Where it runs:
    - the packaged binary on Windows (`scripts/windows.ps1`) and Linux (`scripts/linux.sh`);
    - the demo binary on macOS (`scripts/macos.sh smoke`);
    - the AppKit app through the FFI (`"Stavro Graphics M0" --curl-check` in `scripts/macos.sh package`);
    - inside the wasm build in Chromium, on both renderers (W).
  - Its sections:
    - **follow**: a drag of 64 samples grabs page 0 low on its edge, moves out, pauses, reverses, crosses the spine and comes back.
      - After every sample, the grabbed page point is located in the **recorded** mesh (`Mesh::locate`, barycentric) and mapped through the recorded transform. It must lie within the chord tolerance (0.08 page units) of the pointer in view units. The curl model itself maps it to within 1e-9.
      - **Pause**: 30 frames and repeated samples at one place change no recorded op and request no frame.
      - **Reversal**: every step moves the page's corners by at most 8 times the pointer's step. The fold turns the far corners about the grabbed point, so 3.84 was measured; a jump of half a page in one step would be 15.
    - **release**: four release positions (0.7, 0.2, −0.2 and −0.7 page widths from the spine) times five velocities (−900, −200, 0, 200 and 900 units/s). Each runs forward from page 0 and back from the turned side. Each case expects complete or cancel by the book's rule, then checks the page, the completed and cancelled counts and the settle frames.
    - **regrab**: a press during automatic motion. Three cases: a `Q` turn grabbed at the grabbed point, a `Q` turn grabbed mid-page, and a released drag grabbed again. The page does not move on the press (`press_moved` 0) and follows the pointer from there.
    - **orientation**:
      - the front's 26 triangles keep their winding and the back's 26 are flipped;
      - the back's texture is the page mirrored;
      - a turned page lies exactly mirrored on the left (error 0).
    - **page_order**: `Q Q Q A A A` through every spread: which page is flat and which is a mesh, and which page turns mid-turn. A third `Q` and a third `A` do nothing at the ends.
    - **shadows**: at two curls, the lifted back's layer shadow (alpha 70) and the cast shadow (alpha 90), which starts at the silhouette and moves with it.
    - **ink**: at device scales 1, 1.25 and 2:
      - the flat page's cache agrees with a direct render;
      - on a curled page, every seeded ink point on the visible front shows ink (22 of 22) where the curl puts it;
      - points on the back are counted (21).
      - A stroke written after two turns stays on its page: strokes per page go from 3 / 2 / 1 seeded to 4 / 3 / 1.
    - **reuse**: 69 frames of drags and keyed turns. They record 0 page renders and 0 refreshes, 165 mesh draws and 70 cached draws. With caching off (the control), 34 frames re-render pages 101 times.
    - **idle**: after a drag turn and a `Q` turn, 0 frames are requested in 2 seconds.
    - **reference**: the book mid-turn at device scale 1, against the committed `assets/reference/m7-curl.png` (rendered on Linux x86_64). It uses the M4 tolerance: mean ≤ 1.0, and at most 0.4% of pixels over 48.
- **SW**: Swift package tests against the real engine: `testCurlCheckPassesThroughTheEngine` (CC through the FFI).
- **S**: the winit window smoke run (`--smoke`). It adds a `curl` segment that runs through the window's real input and draw paths (`inject`, `refresh_caches`, softbuffer present):
  - K to the book.
  - A mouse grab on the right page's edge, then 24 moves at the frame period that carry it 1.5 page widths left, then release. The turn completes (page 1).
  - **A** turns it back (page 0).
  - Checks: 0 page renders, offscreen renders and surfaces while turning, and the mesh draws.
  - Frame time and input latency (first and steady).

  RSS and the two idle seconds come from the whole run.
- **W**: the web CI run (`web/parity/run.mjs`, section 10), on both renderers (WebGL 2, the default, and `?renderer=cpu`), each at device pixel ratios 1 and 1.25, with real Chromium input:
  - CC passes inside the wasm build, and its report is kept (`m7-curl-check-<renderer>.json`).
  - K shows the book at page 0.
  - A real mouse grabs the right page's edge and moves out (8 steps), back (4 steps) and over the spine (12 steps). After each move, the grabbed point's view position must be within 1 CSS px of the mouse.
  - A screenshot mid-turn is kept (`web-<renderer>-dpr<dpr>-curl.png`).
  - A 500 ms pause draws 0 frames and keeps the pointer.
  - Release past the spine completes the turn, and **A** turns it back.
  - Page renders and refreshes are unchanged, as are offscreen renders and surfaces. Mesh draws increase, and there are **0 GPU-to-CPU readbacks**.
  - Two idle seconds pass with 0 `requestAnimationFrame` requests and 0 frames, and there are no page errors.
  - The renderer parity section adds `book` (at rest) and `curl` (mid-drag) states: WebGL 2 against the CPU raster at DPR 1, 1.25 and 2.
- **P**: web parity (`web/parity/diff.mjs`) adds a `book` case, compared exactly:
  - the book mid-drag at two pointer positions, recorded (21 ops per pass), including every mesh position, texture coordinate and colour;
  - the ops of both page pictures the meshes texture;
  - the offscreen counters.

## Demonstration

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| A three-page document turned forward and backward with a mouse (finger and stylus: same pointer path, hands-on pending) | pass | pass | pass | pass | CC `release`, `page_order`; S `curl` (drag forward, A back); W (real mouse drag, A back) |
| Grab a corner or another point along the edge | pass | pass | pass | pass | CC `follow` (low on the edge), `regrab` (mid page), the reference (near the corner); W grab |
| The page bends beneath the pointer; reverse side and underlying page revealed | pass | pass | pass | pass | CC `orientation`, `m7-curl*.png`; W screenshots |
| Shading and cast shadow move with the curl | pass | pass | pass | pass | CC `shadows` (cast shadow starts at the silhouette at both curls) |
| Handwritten annotations preserved on their page | pass | pass | pass | pass | CC `ink` (22 / 22 ink points on the curled front; strokes per page 4 / 3 / 1 after turns) |
| Uses the M5 offscreen content (textured mesh) | pass | pass | pass | pass | each page an `Offscreen` image drawn through `draw_mesh`; CC `reuse` |
| Deformation and compositing in the library; curl maths in the demo; the app chooses the page and decides the turn | pass | pass | pass | pass | design (`src/mesh.rs`, `Painter::draw_mesh`; `demo/src/curl.rs`; `demo/src/book.rs` owns the rule) |

## Pass criteria

| Condition | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| The grabbed point follows the pointer | pass (max 0.053 view units over 64 samples from the recorded mesh, tolerance 0.08; model 1.2e-13) | pass (as Windows; demo binary and the app through the FFI) | pass (as Windows) | pass (CC in wasm the same; a real mouse within 1 CSS px: worst 0 on GL and CPU, DPR 1 and 1.25) | CC `follow`; W |
| Holds still during a pause | pass (30 frames: 0 ops changed, 0 frames requested) | pass | pass | pass (500 ms pause: 0 frames, same pointer) | CC `follow.pause`; W |
| Reverses without jumping | pass (corner step ratio 1.03 on the reversal, 3.84 on the whole path, bound 8) | pass | pass | pass (CC; the real drag reverses within 1 CSS px) | CC `follow` |
| Release at different positions and velocities completes or cancels | pass (40 of 40: 4 positions × 5 velocities, forward and back) | pass | pass (40 of 40) | pass (40 of 40 in wasm; a real release past the spine completes) | CC `release`; S; W |
| Grab again during automatic motion | pass (3 of 3; the press moves the page 0.0, follow error 2.8e-14) | pass | pass | pass (CC in wasm) | CC `regrab` |
| Front and back orientation | pass (26 front triangles kept, 26 back flipped; turned page mirror error 0) | pass | pass | pass | CC `orientation` |
| Page order | pass (`Q Q Q A A A`: spreads −/0, 0/1, 1/2, 1/2, 0/1, −/0; the turning page each time) | pass | pass | pass | CC `page_order` |
| Shadows | pass (layer shadow alpha 70, cast shadow alpha 90 starting at the silhouette, moving with the curl) | pass | pass | pass (GL against CPU `curl` state within tolerance) | CC `shadows`; W renderer parity |
| Ink at several display scales | pass (DPR 1 / 1.25 / 2: cache against direct max 7, 8 / 19 / 30 outliers (≤ 0.02%); 22 / 22 points inked when curled) | pass (as Windows) | pass (as Windows) | pass (identical in wasm) | CC `ink` |
| Static page content reused throughout the turn | pass (CC: 0 page renders in 69 frames, 165 mesh draws; S: 0 renders, 0 offscreen renders, 0 surfaces, 87 mesh draws) | pass (CC as Windows; S: 63 mesh draws, 0 / 0 / 0) | pass (S: 91 mesh draws, 0 / 0 / 0) | pass (0 refreshes, 0 offscreen renders or surfaces, 0 readbacks; GL 129 / 118 and CPU 70 / 60 mesh draws at DPR 1 / 1.25) | CC `reuse`; S `curl`; W |
| The app returns to idle | pass (0 frames requested in 2 s) | pass | pass | pass (0 rAF, 0 frames; GL and CPU, DPR 1 and 1.25) | CC `idle`; S `idle_frames_requested` 0; W |
| Book mid-turn matches the reference across targets | pass (mean 0.222, 0.002% strong, max 62) | pass (mean 0.126, 0% strong, max 47) | pass (mean 0, the reference machine) | pass (mean 0.026, max 3 in wasm; GL against CPU: flat max 0 / 1, edge over 48 ≤ 0.05%) | CC `reference`; W renderer parity |
| Native and wasm meshes and ops agree | n/a | n/a | n/a | pass (book and book mesh categories 0; every category 0; PARITY OK) | P |

## Every target

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| M0 re-run (parity Δ = 0, draw ops exact) | pass | pass | pass | pass (every category 0; 121,989 values; PARITY OK) | Same CI jobs; T `m0_chart_ops_are_unchanged` |
| M1 ink replays | pass | pass | pass | pass | `--replay-check`, S; P ink replay 0 |
| M2 motion checks | pass | pass | pass | pass | `--motion-check`, S animation, W motion |
| M3 viewport checks (rest exactly at last + 200 ms) | pass (S 1.6105100000000008, rest 200.000 ms, visible 201.7 ms) | pass (S 1.6105100000000008, rest 200.000 ms, visible 211.7 ms) | pass (S 1.6105100000000008, rest 200.000 ms, visible 214.1 ms) | pass (VC in wasm) | `--viewport-check`, S navigation, W |
| M4 path checks | pass | pass | pass | pass | `--paths-check`, PDF page 2, W section 7 |
| M5 image checks | pass (S: 14 slide frames, 0 / 0 / 0 / 0 while moving) | pass (S: 4 slide frames, 0 / 0 / 0 / 0) | pass (S: 14 slide frames, 0 / 0 / 0 / 0) | pass | `--images-check`, PDF page 3, S `images`, W section 8 |
| M6 nested checks | pass (S: stroke 0 / 8 / 0, slide 0 refreshes, capture held by the pad) | pass | pass (as Windows) | pass | `--nested-check`, S `nested`, W section 9 |
| Book render time (CPU raster, 768 × 576 at device scale 1, mid-turn) | 29.6 ms | 25.2 ms (demo), 21.1 ms (app) | 16.2 ms | wasm: 76.1 ms (GL page), 79.2 ms (CPU page) | CC `reference.render_ms` |
| Frame time | turn: input + whole-window draw + present, median 18.41 ms (p95 19.29, max 33.12; 46 frames); CC raster frame mean 11.0 ms; whole run draw median 7.60 ms | turn median 24.91 ms (p95 33.35, max 37.37; 33 frames, see notes); CC raster mean 13.4 ms; whole run draw median 6.38 ms | turn median 16.28 ms (p95 17.20, max 35.34; 48 frames); CC raster mean 7.8 ms; whole run draw median 3.70 ms | turn, GL: median 1.1 / 1.5 ms (max 29.4 / 32; 67 / 61 frames). CPU: median 68.6 / 116.6 ms (38 / 32 frames). DPR 1 / 1.25 | S `curl.frame_ms`, `draw_ms`; CC `reuse.raster_frame_ms`; W `turn_frame_ms` |
| Input latency (first / steady median) | curl segment 7.51 / 18.41 ms (25 samples); whole run 6.18 / 8.70 ms (62 inputs) | curl segment 3.10 / 24.91 ms (25 samples); whole run 11.78 / 6.61 ms (62 inputs) | curl segment 6.14 / 16.56 ms (25 samples); whole run 4.23 / 7.05 ms (62 inputs) | K, the mouse drag and A (27 inputs). GL: 1.9 / 1.5 ms and 3.0 / 1.8 ms (first pointer move 44.7 / 47.8 ms). CPU: 17.7 / 68.7 ms and 37.5 / 116.9 ms. DPR 1 and 1.25 | S `curl.input_latency_ms`, `input_latency_ms`; W `input_latency` |
| Memory | RSS 49.4 MB | RSS 136.3 MB (winit demo, with the system frameworks; M6: 127.7 MB) | RSS 41.3 MB | wasm heap 76.9 MB; JS heap 9.5 MB (GL), 22.0 / 23.4 MB (CPU) | S `rss_mb`; W metrics |
| 0 frames requested in 2 idle seconds after a turn | pass | pass | pass | pass (0 rAF, 0 frames on the book; GL and CPU, DPR 1 and 1.25) | S `idle_frames_requested` 0; CC `idle`; W |
| CI publishes desktop apps, web ZIP and comparison files | pass | pass | pass | pass | Run links above; artifacts `m7-comparison-<platform>-<sha>-r<attempt>` (curl captures, `curl-check.json`), `stavro-graphics-web-parity-…` (curl screenshots, `m7-curl-check-*.json`), `stavro-graphics-web-<sha>-r<attempt>.zip` |

## Hands-on rows (PENDING, for Devon)

| Check | Windows | macOS | Linux | Web | iPad |
|---|---|---|---|---|---|
| K eases to the book; the open spread and page 0 look right; 0 comes back | pending | pending | pending | pending | pending (scroll down past the desk) |
| Grabbing the right page by its corner or anywhere along its edge bends it under the pointer; the back (paper with the text showing through mirrored) and the next page show | pending | pending | pending | pending | pending (finger and Pencil) |
| The grabbed point stays under the pointer while dragging, holds still on a pause and comes back without a jump | pending | pending | pending | pending | pending |
| Releasing past the spine or flicking turns the page; releasing early falls back; the left page turns back the same way | pending | pending | pending | pending | pending |
| Grabbing the page while it settles (or during Q / A) catches it where it is | pending | pending | pending | pending | pending |
| The fold shading and the cast shadow look natural and move with the curl | pending | pending | pending | pending | pending |
| Ink written on a page stays on that page through turns, and shows on the curled page | pending | pending | pending | pending | pending (Pencil) |
| Switching apps mid-drag puts the page back cleanly | pending | pending | pending | pending | pending (swipe home mid-drag) |
| The turn feels smooth (frame rate, latency) at the display's own scale | pending | pending | pending | pending | pending |

## Departures and notes

- **Curl numbers are snapped to 1/1024 page unit.** The curl uses `sin`, `cos` and `atan2`, whose last bits differ between maths libraries (the wasm build's libm and each OS's). Every mesh vertex, the fold silhouette and the shading and cast-shadow points are snapped to a 1/1024 grid, so every target draws the same numbers and web parity compares meshes exactly. The grid is far below a device pixel (0.0013 px at device scale 1). It is why the grabbed point follows within the chord tolerance in recorded geometry, while the curl model maps it to within 1e-9.
- **"Follows the pointer" is measured in recorded geometry with a tolerance.** The page is drawn as strips no wider than a chord tolerance. The grabbed point is located inside the triangles actually recorded, so the measured error (0.053 view units) is the polygonal approximation, not the model (1.2e-13). The tolerance is 0.08 page units. In the browser, a real mouse is held to 1 CSS px, because Chromium may round mouse coordinates; the worst measured there was 0.
- **The back of a page is paper with its front showing through, mirrored at 16%.** The demo's pages are printed on one side, and show-through makes orientation visible (and checkable). A two-sided document would texture the back with its own cache; the mesh API is the same.
- **The book is drawn at scale 1 with the spine at card y 45.** On the iPad-width page (4/3 view units per card unit), this puts every page on whole pixels at device scales 1, 1.25 and 2, so a flat cached page is drawn 1:1. That keeps the "cache against direct" ink check tight (the M5 tolerance).
- **The cast shadow is limited to its band** on the page beneath, the region between the silhouette and the fold's shadow width. It is not a blurred copy of the whole page. The lifted back has a real M5 layer shadow.
- **The release decision is a decision, not a float.** The book records where a released turn is going (`Turn::to`) when it is released, so the settle animation cannot flip the outcome by rounding near the spine.
- **Re-grab during automatic motion.**
  - The press stops the animation where it is at the press's timestamp. The check presses at the timestamp of the last drawn frame, so "no jump" is measured against the page on screen. A real press a few milliseconds later continues from the motion made since.
  - If the page point under the press gives the same curl (every corner within 0.5 page units, `REGRAB_TOLERANCE`), it becomes the new grab point. Otherwise the old grab point moves with the pointer by the same offset. Either way the page does not jump.
- **Frame time in the window smoke is input + whole-window CPU raster + present** per pointer move (1000 × 700, the chart and every card above the book). That is about 16–18 ms on the hosted Linux and Windows runners and 24.9 ms on the hosted macOS runner. The book alone rasterizes in 7.8 ms (Linux), 11.0 ms (Windows) and 13.4 ms (macOS) mean in CC. GPU windows are M10. On WebGL 2 the turn takes 1.1 ms median per frame.
- **The CPU web renderer on the CI runner is slow for the book** (68.6 ms median at DPR 1). The `?renderer=cpu` page rasterizes the whole 816 CSS px wide canvas in wasm on every frame and copies it with `putImageData`, on a shared CI runner. The GL renderer is the default; the CPU path stays functional and correct.
- **No PDF page for the book.** The curl is interactive. Print keeps its three M0, M4 and M5 pages, and `meshes_print_to_pdf` checks that the PDF backend draws meshes.
- **Finger and stylus.** The book takes any `PointerKind` through the same path, and CI drives it with mouse events. Touch and Pencil are hands-on rows.
- **Window smoke.** On the hosted macOS runner, `thread::sleep` oversleeps as in M2 to M6, so real-clock runs see fewer frames there (the curl segment drew 33 frames against 46 to 48 elsewhere). CC's controlled clock checks the behaviour.
