# Roadmap

Stavro Graphics grows one milestone at a time. Every milestone targets four
platforms: **Windows, macOS, Linux and web**. A milestone is complete only when
all four pass; a green build alone covers only the checks it ran. Per-target
status per milestone: [M0-ACCEPTANCE.md](M0-ACCEPTANCE.md), [M1-ACCEPTANCE.md](M1-ACCEPTANCE.md), [M2-ACCEPTANCE.md](M2-ACCEPTANCE.md), [M3-ACCEPTANCE.md](M3-ACCEPTANCE.md), [M4-ACCEPTANCE.md](M4-ACCEPTANCE.md).

| # | Title | Goal |
|---|---|---|
| M0 | Visual and typographic parity | One page with the same fonts, content and page width gives matching line breaks, baselines, chord anchors, note positions, stem joins and clip boundaries at 100% and 125%, on screen and in the PDF sheet; density changes keep the logical layout. |
| M1 | Stylus and ink | Write on the M0 sheet with pen, mouse or touch through native colour, width, highlighter and eraser controls. Pointer id, device type, timestamps, optional pressure and tilt and the order of coalesced samples are preserved; a claimed contact is captured beyond the drawing area; velocity comes from timestamps; predicted samples are display-only. Replayable input recordings run on every target. |
| M2 | Animation | Movement, scale, opacity and colour with configurable duration and easing; concurrent additive animations with cancel, reverse, redirect and completion; drag, pause, release into eased or velocity motion and catch without a jump; frames requested only until settled. Five overlapping 100-unit moves sum to exactly 500. |
| M3 | Viewport | Zoom, pan and scroll of a large document with a stable focal point and visible-region rendering. |
| M4 | Vector paths | Filled and stroked paths, curves, joins and caps, and SVG-style shapes through the same painter. |
| M5 | Images and offscreen | Bitmap drawing and offscreen surfaces that a view can render into and reuse. |
| M6 | Nested views | Child views that inherit the parent's transform and clip, with hit testing and event routing. |
| M7 | Page curl | A page-turn effect between two rendered pages. |
| M8 | Typography | Rich text: mixed styles, bidirectional and complex scripts, hyphenation and script-appropriate line breaking. |
| M9 | Printing | Paginated output to the system print path, with margins and scaling controls. |
| M10 | Performance | Measured frame time, input latency and memory budgets, GPU rendering where supported, and damage-region repaint. |
| M11 | Native integration | Embedding in native shells (WinUI, AppKit, UIKit, GTK) with platform accessibility, menus and system gestures. |

## Status

- **M0**: built and checked on all four targets; hands-on rows pending ([M0-ACCEPTANCE.md](M0-ACCEPTANCE.md)).
- **M1**: implemented on all four targets with replay fixtures run in CI on each; hands-on pen rows pending for Devon ([M1-ACCEPTANCE.md](M1-ACCEPTANCE.md)).
- **M2**: implemented and checked in CI on all four targets (controlled-clock motion check, motion replay fixture, real-clock window and browser runs, Swift frame-pacer test); hands-on rows pending for Devon ([M2-ACCEPTANCE.md](M2-ACCEPTANCE.md)).
- **M3**: implemented and checked in CI on all four targets (controlled-clock `--viewport-check` on every target and inside the wasm build, the viewport replay fixture, real-clock window and Chromium wheel, key and touch runs, Swift display-link test); hands-on rows pending for Devon ([M3-ACCEPTANCE.md](M3-ACCEPTANCE.md)).
- **M4**: implemented and checked in CI on all four targets (`--paths-check` on every target and inside the wasm build: joins, holes, nested restores, scaling, the M0 glyphs and a reference capture; the gallery card in the window and on the web page under both renderers; the M4 page as page 2 of each PDF; the M0 chart ops pinned per OS); hands-on rows pending for Devon ([M4-ACCEPTANCE.md](M4-ACCEPTANCE.md)).
- **M10 (early, web)**: the web page renders through WebGL 2 (Skia Ganesh) with the CPU raster as the fallback (`?renderer=cpu`, or no WebGL 2); GL against CPU pixel parity and per-renderer frame time and memory run in CI ([WEB.md](WEB.md)).

### M1 design in one paragraph

The library adds only small portable pointer types (`PointerId`, `PointerKind`, `PointerPhase`, `PointerSample` with optional pressure and tilt, `Tilt`, `VelocityTracker`), the `Event::Pointer` and display-only `Event::Predicted` events, and one reply flag, `Reply::capture`, which a host turns into its native capture (`setPointerCapture` on the web, the implicit grab on winit, AppKit and UIKit). There is no capture manager in the library. The demo owns strokes, smoothing, tools, eraser, undo and page coordinates (`demo/src/ink.rs`), the shared router that acts on `capture` (`demo/src/pointers.rs`) and the replay line format (`demo/src/replay.rs`, fixtures in `assets/replay/`).

### M2 design in one paragraph

The library adds one module, `anim`. `Easing` covers linear, the CSS standard curves, `cubic-bezier` and an exponential decay. A `Track<T>` holds a settled value plus additive contributions, each a delta with a start, a duration and an easing. A value at time `t` is the settled value plus each contribution's eased share, so overlapping relative moves add up exactly. `advance(now)` folds finished contributions into the settled value in finish-time order, returns one `Completion` per contribution, and frees the storage once idle. `Fling` turns a release velocity into a decaying contribution. Time comes only from the `now` the host passes to the view, and frames are requested only through `Reply::next_frame`. The demo's motion tile (`demo/src/motion.rs`) owns every policy: keys, durations, curves, drag capture, eased or velocity release, and catching in flight. Its checks (`demo/src/motion_check.rs`) run on every target from the packaged app and through the FFI.

### M3 design in one paragraph

The library adds one optional module, `viewport`, built on the M2 `Track` rather than a second animation core. A `Viewport` holds a settled page-to-view `Transform` and a list of steps; each step is the map `v -> anchor + g^e (v - anchor) + e * pan`, whose progress `e` is one `Track` contribution with its own duration and easing. The displayed transform applies every running step in input order, so relative zooms multiply about their own anchors (fixed while they ease), pans and scrolls add, absolute destinations freeze what runs and retarget from what is shown, and finished steps fold in order with their exact factor, so five ×1.1 zooms land on the floating-point product 1.6105100000000008 bit for bit. `fling` and `stop` reuse the M2 `Fling` and catching. Two events, `Scroll` (a discrete step) and `PanEnd` (a release velocity), join `Pan` and `Zoom`. The demo owns the policy (`demo/src/interact.rs`): eased zoom and scroll, immediate pan with an inertial release, keys, limits and the eased/immediate switch; the shared pointer router turns touches into pans, pinches and flings, and its checks (`demo/src/viewport_check.rs`) run on every target. "Settles 200 ms after the last sample" means the rest time: the last step's `Completion.at`, which is exactly the last sample + 200 ms on the controlled clock at every frame rate. The visible settle is the first repaint at or after the rest time, so it trails by up to one frame interval; checks report both.

### M4 design in one paragraph

The library adds one module, `path`, of plain data: a `Path` of move, line, quad, cubic and close verbs with a nonzero or even-odd `FillRule`, built by `arc`, `add_circle`, `add_ellipse`, `add_rounded_rect`, `add_polygon` and `add_path` (compound paths), which append cubic Béziers so every backend draws only five verbs; a general `Affine` for rotation, shear and non-uniform scale; `Stroke` with joins, a miter limit, caps and dashes; and `Paint` as a solid colour or a linear or radial gradient. The `Painter` gains `concat`, `clip_path`, `fill_path` and `stroke_path`, all scoped by `save` / `restore`, one call per shape. The recorder records and replays them (`states`, `top_level_blocks`), and Skia draws them on the CPU raster, WebGL 2 and the PDF, where they stay vectors and shadings. There is no mesh API: `Path::map_points` and `Path::flatten` already hand a later deformation every point, and M7 decides the mesh interface. The demo owns the music and the architecture (`demo/src/gallery.rs`): a gallery card with the tilted ellipse, slur, crescendo, the M0 glyphs and a floor plan, drawn under the page (G eases to it) and as page 2 of the PDF, before the chart's own block, which stays byte-identical to M0. Its checks (`demo/src/paths_check.rs`: joins, holes, nested restores, scaling, M0 glyphs and a reference capture) run on every target.
