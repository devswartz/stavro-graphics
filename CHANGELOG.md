# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/). While the version is 0.x, the public API may change in any release. How a release is cut: [docs/RELEASING.md](docs/RELEASING.md).

## [Unreleased]

## [0.3.0] - Unreleased

0.2.0 was never released. A project on 0.1.0 needs the notes of both sections.

### Removed

- **Breaking:** `stavro-graphics-host` is no longer packaged, and neither is `stavro-application`, which it needs. The SDK is `stavro-graphics-sdk` with the two crates it is made of, `stavro-graphics` and `stavro-graphics-skia`: the `.crate` files and the API reference hold these alone, and CI fails if another crate of the repository gets into them or their dependencies. Both crates stay in the repository. **Migration:** a project that uses `stavro-graphics-host` takes `stavro-application` from a checkout of this repository, together with `stavro-graphics` and `stavro-graphics-skia` from the same checkout, and imports from `stavro_application` what it imported from `stavro_graphics_host`; the names are the same. Or it keeps its code and takes `stavro-graphics-host` from the checkout. Steps and an example: [PACKAGING.md](docs/PACKAGING.md#from-the-host-crate-to-030). A project that uses only the SDK crates needs the new version number, and code changes only for the next entries.
- **Breaking:** the interactive types left `stavro-graphics` and are defined in `stavro-application`: `View`, `Event`, `Reply`, `Modifiers` and `dispatch`; `PointerId`, `PointerKind`, `PointerPhase`, `PointerSample`, `Tilt`, `VelocityTracker` and the module `pointer`; the module `access`; `TextEdit` and `TextTarget`; and `nest::{Router, Routed, deliver, render_child}`. Names and behaviour are unchanged. **Migration:** import them from `stavro_application`. `nest::Placement` and the offset conversions in `text_input` stay in `stavro-graphics`. A program that only draws needs no `View`: pass a function the painter.
- **Breaking:** `Offscreen::render(view, ..)` is gone, and `Offscreen::paint` is now the required method. **Migration:** call `offscreen.paint(&mut |p| view.render(p), ..)`, or `stavro_application::render_offscreen(offscreen, view, ..)`. A backend implements `paint` instead of `render`.
- **Breaking:** movement policy left the core. **Migration:** `paragraph.move_caret(caret, motion, goal)` is `stavro_application::caret::move_caret(&paragraph, caret, motion, goal)`, with `Motion` beside it; `viewport.scroll_easy(..)`, `scroll_by(..)` and `fling(..)` are functions in `stavro_application::scroll` that take `&mut viewport` first. Without the companion: `pan_easy` and `pan_by` with the opposite sign scroll, and `anim::Fling` gives the values for an inertial `pan_easy`. Results are the same.
- **Breaking:** the module `recording` (the recorder and the synthetic text measure) is no longer in the default API of `stavro-graphics`. **Migration:** tests that use it turn on the feature `test-support`, best in `[dev-dependencies]`: `stavro-graphics-sdk = { version = "0.3", features = ["test-support"] }`.
- **Breaking:** the renderer's library is hidden. `stavro_graphics_skia::skia_safe`, `SkiaPainter`, `SkiaOffscreen`, `SkiaImage`, `GlSurface::with_interface` and `GlSurface::with_context` are no longer public. **Migration:**
  - Depend on `stavro-graphics-sdk` and import everything from `stavro_graphics_sdk`; `stavro_graphics` and `stavro_graphics_skia` keep the same items under the same names.
  - `painter(..)` of every surface returns `impl Painter`. Write `&mut dyn Painter` or `impl Painter` where `SkiaPainter` stood, and have the trait `Painter` in scope. The compiler now keeps the surface borrowed until the painter is dropped, not only until its last use: call it in the argument, as in `draw(&mut surface.painter(&fonts))`, or end its scope before the surface is used again.
  - `SkiaOffscreen` is `PoolOffscreen`.
  - `skia_safe::graphics::purge_all_caches()` is `purge_caches()`.
  - A GL surface is made on the context the program made current, with `GlSurface::new_current` or, instead of `with_interface`, with `GlSurface::with_loader`, which takes a function that finds GL functions and the sample count. Both are `unsafe fn`s (next entry). There is no public way left to pass an existing context of the renderer.
- **Breaking:** `GlSurface::new_current` is an `unsafe fn`, as `with_loader` is. The renderer keeps calling GL and cannot check the context, so a safe call could lead to undefined behaviour. **Migration:** call it in an `unsafe` block and keep the rules of its `# Safety` section: the same context is current whenever the surface is used or dropped, and whenever its images are drawn or dropped. A crate with `forbid(unsafe_code)` needs `deny` and one `allow` there.
- Desktop GL windows (feature `desktop-gl`, not part of the SDK): a thread has at most one live GL context, so safe code that swaps, keeps or mixes up window surfaces no longer reaches undefined behaviour, as long as the host has no GL context of its own current while it uses or drops them or their images. A second `GlShare` on the thread joins it, with one cache limit for both, and `contexts_made` and `windows` count what they share. `GlWindow::surface`, `resize` and `present` make their window current themselves. After `GlSurface::abandon` on a window's surface `GlWindow::is_lost` is true, and the next window gets a new context. The internal `backend::gl_surface` is replaced by `backend::replace_context`.
- **Breaking:** public structs gained fields: `ShapedRun::direction`; `PlacedRun::fonts` and `LaidOutLine::fonts`; `ParagraphLine::ascent`, `descent` and `fonts`. Only code that writes these structs out is affected. **Migration:** `direction: Direction::Ltr` and `fonts: None`, or `..Default::default()` for the two lines.
- **Breaking:** `PdfDocument::new` takes a `&mut Vec<u8>`, not any `io::Write`: the renderer did not report a writer that failed, so a cut-off file looked complete. **Migration:** for a file or another writer call `PdfDocument::write_to(&mut file, |doc| ..)`, which returns `PdfError::Write`; code that passes a `Vec` is unchanged.

### Documentation

- `GlSurface::new_current` does not work on Linux, where the renderer cannot find the GL functions itself; its documentation now says to use `GlSurface::with_loader` there. A complete example is [packaging/consumers/window](packaging/consumers/window/src/lib.rs).
- On the RTX A2000 PC cold launches are over the judged 192 MB again (medians 192.20 and 192.11 for `485057f` and `f273c7b1`), so code between those commits is not the cause. At the first start of a new program file something outside the process makes 16 MiB of it resident ([FIRST-LAUNCH-MEMORY.md](docs/FIRST-LAUNCH-MEMORY.md#cold-launches-again-2026-12-31)).
- [HANDOFF.md](docs/sdk/HANDOFF.md): platforms, safe use, old names to new ones, and the evidence for each SDK requirement.
- Why a first launch on a graphics card uses more memory, and ways to lower it ([FIRST-LAUNCH-MEMORY.md](docs/FIRST-LAUNCH-MEMORY.md)). Measured on an RTX A2000: drawing early or replacing the GL context does not lower the peak of a cold launch (medians 190.48 and 189.50 MB against 189.86), so neither is used. The comparison is the demo's example `first_launch`, run by `scripts/first-launch.py`; what the demo and the libraries do is unchanged.
- GPU cache limits of 96, 64, 48, 32 and 0 MiB compared on an RTX A2000: none changes the process's memory or the peaks, so the limit stays at 96 MiB ([DEVICE-RESULTS.md](docs/DEVICE-RESULTS.md#gpu-cache-size-on-this-pc)). The heavier scenario is the demo's example `gpu_cache`.
- First launches on that graphics card: with a cold driver shader cache M10 on the GPU peaks at 184.84 to 198.09 MB and fails the judged 192 MB in 8 of 9 launches; later launches peak near 130 MB. The window cold create passes 500 ms in all five cold launches and missed once (560.3 ms) with a warm cache ([DEVICE-RESULTS.md](docs/DEVICE-RESULTS.md#first-launch-driver-shader-cache-cold-against-warm)).
- First results on a real graphics card (NVIDIA RTX A2000, Windows): the M11 shell passes on the GPU and the CPU, and M10 on the GPU peaked at 196.36 MB, over the judged 192 MB, with 0.32 MB growth ([DEVICE-RESULTS.md](docs/DEVICE-RESULTS.md#windows-desktop-pc-2026-12-26)). On a later build (`9f27c0e`) the GL reset check reports `glGetGraphicsResetStatus`, five M10 GPU processes peaked at 129.50 to 141.84 MiB, and M11 GPU cold create missed 500 ms in 2 of 4 runs. 28 further runs of that build and the one before it passed (231 to 347 ms); the two misses stay open and unexplained. In Chrome on the same PC the web device check passes on WebGL 2 and on the CPU.

### Added

- Font identity: `FontBook::id` is a `FontSetId` made from the bytes and order of the fonts, the same on every thread, and a finished layout, paragraph and placed run carry it (`fonts`). A run measured with other fonts than the painter's is not drawn: it is reported as `PaintError::StaleFonts`. `TextMeasure::check_fonts` asks before.
- `FontBook::families`, `faces` and `resolve(family, FontStyle)`, which picks weight and slant as CSS does and says when the match is not exact. `TextLayout::substitutions` and `Paragraph::substitutions` list the text set in another font than the first one asked for.
- `TextMeasure::glyph_metrics` (advance, bearings, ink box) and `ink_bounds` of a placed run, both unhinted; the direction of each `ShapedRun`; ascent and descent of each `ParagraphLine`. No position changed.
- `fonts::bundled::glyph_anchors`: a music symbol's anchors from Bravura's metadata, as names and points.
- `Painter::glyph_run`, which `PlacedRun::draw` now calls. Its default is `glyphs_with_text`; a painter that wraps another should forward it.
- Compile-time checks that layouts, paragraphs, runs and the types in them are `Send` and `Sync`. `FontBook` is neither: each thread makes its own from the same bytes.
- `stavro-graphics-sdk`: the SDK in one crate, without the name of the renderer. It re-exports `stavro-graphics` and the renderer's surfaces, fonts and image functions; the feature `gl` adds `GlSurface`, and `test-support` the module `recording`.
- The compiled SDK: a bundle of `.rlib` files for one exact Rust version, for Linux x86-64, Windows x86-64 and macOS arm64, built by CI. Another compiler is refused with a message that names the right one ([PACKAGING.md](docs/PACKAGING.md#the-compiled-sdk)).
- `GlSurface::with_loader` (`unsafe`): a GL surface with the host's own function loader and sample count.
- `WorkMeter` and `Work`: counters for passes, rasterized shapes and glyph runs, composited images and layers, and changed, repainted and presented pixels. Off until a surface is given a meter with `set_meter` (`RasterSurface`, `RetainedFrame`, `OffscreenPool`, `GlSurface`; `GlSurface::set_offscreen_meter` for its images). The module `work` tells how damage grows and which part the caller adds. Cache hits and evictions stay in `CacheStats`.
- A caret fixture that uses only the SDK (`sdk/tests/caret`): a document kept as an image, with a caret that blinks over it on the caller's timer. It runs on the CPU as a test and on OpenGL as the demo's example `caret_gpu`.
- `GlSurface::paint`: repaints only the damaged part of a frame on OpenGL and WebGL. It keeps the last frame in a texture and puts that back whole, so it relies on nothing in the back buffer. A frame that repaints everything keeps no copy and costs what it did.
- `Work::copied_pixels`: the pixels copied between the framebuffer and that texture.
- `DrawingArea::take_damage`, for a host that draws a partial frame itself, and `DrawingArea::set_meter` and `set_offscreen_meter` (`stavro-application`).
- A sliding page fixture that uses only the SDK (`sdk/tests/slide`), on the CPU as a test and on OpenGL in `caret_gpu`.
- `Recording`: a drawing kept as its commands and replayed into any painter, with the same pixels and, on a PDF page, the same text. Shaping and layout do not run again.
- `Tiles`: a drawing larger than a surface or its memory budget, kept as square images of what is in view, painted again after an eviction or a lost context. `TileStats` counts the tiles painted and the places drawn without one.
- `ByteCache::make_room`: evicts before a new value is made, and hands back what it evicted for reuse.
- `purge_caches`: frees the process-wide caches of fonts, glyphs and decoded images.
- `Offscreen::paint`: draws an offscreen image from a closure, without a `View`.
- `Paragraph::caret_left` and `caret_right`: the next caret stop on the same line.
- `StavroGraphicsKit` (the demo): `ChartEngine.presented()`, which a host calls after it shows a frame, and `ChartEngine.workSummary()`, what drawing cost as JSON (`presented()` and `work_summary()` in the FFI). **Breaking** for a type of your own that conforms to `ChartEngineProtocol`: the protocol now requires both.
- `stavro-application`, an **experimental** companion crate that is not part of the library ([README](application/README.md)). It holds `DrawingArea`, `Session`, `PointerRouter` and the `embed` example, all moved from `stavro-graphics-host`, and defines the interactive types that left the core. `stavro-graphics-host` is now an adapter that re-exports the items moved from it, under the same paths. The `embed` example moved too: run it with `cargo run -p stavro-application --example embed`.
- The demo's shell reports the time from process start to the first frame under `launch`, and on Windows `GlShare::create_steps` times the parts of the GL start-up one by one (`hidden_window`, `gl_display`, `pixel_format`). Loading the graphics driver on another thread was tried, measured on an RTX A2000 and not kept: the first frame came later ([COLD-CREATE.md](docs/COLD-CREATE.md)).
- `GlShare::refuse` in `stavro-graphics-skia` (feature `desktop-gl`): makes new GL contexts fail, to test a host's fallback to the CPU. The demo's `--smoke` uses it, and now checks the document, the annotations, the draw ops and the pixels after a lost context and after a fallback.
- Windows and Linux: a GPU driver reset is detected where the driver supports robustness. Every present asks for the driver's reset status, and a reset is recovered from like any lost GL context. New in `stavro-graphics-skia` (feature `desktop-gl`): `GlWindow::reset_check`, `GlShare::reset_queries`, and `GlShare::pretend_reset` for tests. The demo reports the check as `reset_check`.
- iPad: a memory warning now drops the cached page images and layouts and redraws; the document, ink and view state stay. New in the FFI and `StavroGraphicsKit`: `ChartEngine.purge` and `ChartController.purge`. It also frees the kept frame, as large as the view, and the next frame is drawn whole.
- macOS: `ChartNSView` drops the same caches on a memory-pressure warning or critical event.
- `--renderer=gpu --perf-check` reports two memory targets for the desktop GPU, 192 MB for the process and 128 MB for GPU resources, under `gpu_targets`. The rows do not decide the result. The process peak is also judged, as before, by the `peak_rss` check at the same 192 MB; the GPU resources figure is report only ([M10-BUDGETS.md](docs/M10-BUDGETS.md#desktop-gpu-memory-targets-not-budgets)).
- On Windows, `--perf-check` also judges the peak memory that Windows itself counted for the process, as `peak_rss_os`, at the same 192 MB as `peak_rss`. A peak between two samples of the suite now fails it, and so does a figure that cannot be read. `peak_rss` and every other check are unchanged. Linux reports the kernel's `VmHWM` without judging it. `--device-check` and `scripts/perf-summary.py` show the figure ([M10-BUDGETS.md](docs/M10-BUDGETS.md#the-systems-own-peak-added-2026-12-27)).
- `PdfDocument::write_to`: builds the document in memory, then writes and flushes it, and returns a `PdfError` (`Paint`, `NoPages` or `Write`). Nothing is written unless the document is complete.
- A probe of one content on screen frames, raster pages and a PDF (`sdk/tests/output`), which also runs against the compiled SDK.

### Changed

- The desktop demo and the web page report the work counters: the demo under `work` in `--smoke` and `--shell-smoke`, the page as `metrics().work`. On the GPU they still draw whole frames, and the checks turn partial ones on: over retained content a partial frame took longer on the one graphics card measured (`GlSurface::paint`).
- A partial frame composites only the damaged part of a page image that lies pixel for pixel on the surface; the pixels stay the same.
- The Swift and npm packages are labelled companion demo artifacts, which are not part of the SDK. Their names and what they do are unchanged.
- The demo application (`chart`, `demo`, `ffi`, `web`, `gtk`) imports the interactive types from `stavro_application` and no longer depends on `stavro-graphics-host`. Imports only: behaviour and public signatures are unchanged.
- The bundled fonts, Bravura's metadata and the board's photo are in a program once, not once per codegen unit, and Skia reads the bundled fonts where they lie instead of from a copy. The Windows demo shrinks from 41.3 to 25.5 MiB, and its first launch on an RTX A2000 peaks about 11 MB lower: at most 187.04 MB as the suite judges it (budget 192), 193.05 as Windows counts it, over the 189 MB aimed at for the whole process ([FIRST-LAUNCH-MEMORY.md](docs/FIRST-LAUNCH-MEMORY.md#results-of-the-first-comparison-2026-12-27)). No public item changes.
- The desktop demo is built for size (`opt-level = "s"`), with a Cargo profile of its own. Its first launch on that card then peaks at up to 182.84 MB as Windows counts it and 176.77 as the suite judges it, and what it draws is the same ([figures](docs/DEVICE-RESULTS.md#first-launch-the-build-settings-undisturbed)). The library crates, the web build, the Apple framework and the GTK host are built as before.
- `stavro-graphics-skia` now declares its licence as `(MIT OR Apache-2.0) AND OFL-1.1`, because it compiles in SIL OFL 1.1 fonts (`skia/assets/fonts/README.md`).

### Fixed

- A right-to-left `paragraph` at `f64::INFINITY` had positions near 3.4e38. Its lines now end at the paragraph's own width, so they start at 0 or right of it.
- Laying out many clusters without width at one place, in both directions, could panic in the sort of the visual order. In mixed-direction text with invisible direction marks or joiners, the new sort can change the order or the places of carets among clusters at the same place.
- `FontBook::paragraph` no longer asks the renderer for the direction of every run again. This extra step, new in 0.3.0, had raised the 95th percentile of the demo's frame time from 4.51 to 5.42 ms on an RTX A2000; it is 4.62 ms now.
- On the GPU a shape's pixels no longer depend on what else the frame draws. A slanted line or a skewed rectangle or image anywhere took the faint edge column from bars under a pixel wide and changed the corners of rectangles between pixels, so a partial frame could differ slightly from a whole one.
- The large document frees the page images it is about to lose before it makes a new one, and those at an old scale once a zoom or resize is at rest. The web's WebGL page therefore no longer grows its memory now and then on a resize, and holds less of it on the graphics card. Pages are rendered again if their old scale comes back ([KNOWN-GAPS.md](docs/KNOWN-GAPS.md)).
- The large document draws the spread view from page images at once when it is opened during a pinch, an eased zoom or scroll, or a fling. It painted both pages in full on every frame until that motion came to rest.
- On a large view whose page images are over 12.8 MiB each, the large document no longer renders the same pages again and again. With four pages visible (more than about 4,350 pixels, such as a portrait 5K display), visible pages were rendered again on every other frame, and when a page scrolled in from above. With three, two neighbours took each other's place, one page render a frame, also while a page turned in the spread on a full 3840 × 2160 view. A neighbour is now made ready only when its image fits beside the others ([KNOWN-GAPS.md](docs/KNOWN-GAPS.md)).
- `--help` no longer says that `--integration-check` judges the system's memory peak. Only `--perf-check` does, and `--device-check` through it.
- The demo's tests and examples build without its `window` feature again.
- The M0 window on `--renderer=auto` goes on with the CPU when a new GL context is lost in its first frame. It closed with an error.
- A PDF page with a side that is not a positive number panicked; it is now reported as `PaintError::NonFinite`.

## [0.2.0] - Unreleased

### Added

- Packages for use outside this repository, with checksums and identity files: `stavro-graphics`, `stavro-graphics-skia` and `stavro-graphics-host` as crates, `StavroGraphicsKit` for SwiftPM with a binary XCFramework, and `stavro-graphics-web` for npm. CI builds them and tries each in a clean project. None is on a registry yet; see [docs/PACKAGING.md](docs/PACKAGING.md).
- `Capability`, `Painter::supports` and `Painter::unsupported`. Every `Painter` method added after M0 now has a default, so a painter with only the M0 methods compiles; what a default cannot draw it reports as unsupported.
- `PaintError::Unsupported`.
- CI fails when a library crate's public API breaks code written against the baseline, and when the API reference has a warning. Every public item of the three library crates is documented.
- `stavro-graphics-host`, a library crate that embeds any `View` in a native host: `DrawingArea`, `Session` and `PointerRouter`, taken out of the demo and made generic over the view. Its `embed` example is a complete host for a small view.
- `stavro-graphics-chart`, the demo application's chart, cards, command catalog, `ChartArea` and check suites, taken out of the `demo` crate so every demo host can use them.
- Input-method composition: `TextEdit` (preedit, commit, finish, select), `Event::Text`, `View::on_text`, and `View::text_target`, which tells a host what is being edited and where the candidate window goes. The winit window, GTK, web, macOS and iPad hosts each translate their native text input to it.
- The on-screen keyboard on iPad, with its input methods, autocorrect and dictation.
- `WordBreak::KeepAll` with `TextMeasure::layout_with` and `paragraph_with`: Korean lines break at spaces, not inside words. The chart's lyrics and text card use it.
- `Painter::glyphs_with_text`: a glyph run with its source text, which the PDF surface writes into the page.
- `AccessTextRun` and `AccessNode::text_runs`: where each character of a text input is. On Windows, screen readers get the caret, the selection and text by character, word and line.
- The native Windows menus are in the window's UI Automation tree.
- [docs/SCREEN-READERS.md](docs/SCREEN-READERS.md), the checks to do by hand with a screen reader and an input method.
- `Damage` and `Reply::damage`: a reply says which part of the view to repaint, up to two rectangles, or all of it (the default). `Reply::repaint` and `Reply::map_damage` build and convert it, and `nest` maps a child's damage to its parent.
- `RetainedFrame` in `stavro-graphics-skia`: a kept raster frame that repaints only the damage, to the same pixels as a whole repaint. `DrawingArea::render_rgba` uses it, and `Frame` gains `painted` (the pixels repainted) and `serial`.
- `ChartArea::with_backdrop`.
- `GlShare` in `stavro-graphics-skia` (feature `desktop-gl`): one GL context and one Skia context for every window. A second window no longer compiles Skia's programs again.
- `GlSurface::with_context`: a GL surface on a Skia context that exists already.
- Recovery from a lost GL context. The desktop windows and the web page draw again on a new context with the same document, or fall back to the CPU.
- A benchmark for a named device: `--device-check` on Windows, Linux and macOS, **Device Check** on iPad and `?device-check` on the web. It reports the M10 and M11 budgets with what the machine is. Instructions and results: [docs/DEVICE-RESULTS.md](docs/DEVICE-RESULTS.md).
- `--renderer=gpu --perf-check`: the performance suite on the desktop GPU renderer.
- `GlShare::create_steps`: how long each step of the last completed `window` or `attach` took. It is a diagnostic: the step names are not a stable contract.
- The M11 reports split window creation into named steps and an "other" that add up to the judged time, for the cold create and for the median, 95th percentile and slowest warm cycles: the desktop shell, the macOS app, **Device Check** on iPad and the GTK host. Report only: what is judged, and against which budget, is unchanged.
- The GTK host's M11 report names each gesture's first input sample and splits it into input handlers, `frame(t)`, raster, tiles, GTK and waiting. Report only.

### Changed

- Web: closing a drawing area on WebGL waits less for the GPU. A new area starts its shader programs before it lays the page out, enables only the WebGL extensions Skia uses, and the background shader warm-up rests while areas open and close.
- **Breaking:** `PaintError` is `#[non_exhaustive]`: a `match` on it needs a wildcard arm.
- The bundled fonts are in `skia/assets/fonts` (they were in `assets/fonts`), so that the crate contains them.
- The CPU renderers of the winit windows, the GTK area and the web canvas repaint and copy only what changed. GPU renderers, the Apple apps and the FFI still draw whole frames.
- **Breaking:** `Reply` has a new public field `damage`, and `Reply` and `Routed` no longer implement `Eq` (they hold coordinates). `PartialEq` stays.
- The `ffi`, `web` and `gtk` hosts depend on `stavro-graphics-host` and `stavro-graphics-chart` and no longer on the `demo` crate. Behaviour is unchanged.
- `stavro-graphics-chart` pins `chordsketch-chordpro` 0.11.0 instead of 0.10.0, which was yanked from crates.io. The fixture chart is unchanged. A chart that starts with a byte order mark no longer loses its first directive.
- The `demo` crate keeps the winit window and the command line, and re-exports the chart crate. The chart's drawing area is now `area::ChartArea`; `DrawingArea` is the generic type from `stavro-graphics-host`.
- `Paragraph::placed` returns `(PlacedRun, Rgba)` pairs, and `ShapedRun` and `PlacedRun` have a `source` field with the text they were shaped from.
- A page turn fills fewer pixels: the pages under the turning sheet are not drawn where it hides them, and the back of an upright fold (every key turn) is drawn as rects, not paths. Its shadow's rim and its edge pixels differ slightly.
- The desktop's shared GL context limits Skia's cache of GPU resources to 96 MiB, as the web page does. It was Skia's default of 256 MiB.
- The back of a slanted fold (a dragged page) is one short contour and its shadow's rim a filled convex shape, not a stroke, so that the GPU renderer can draw them without page-sized masks. Its shadow and edge pixels differ slightly.
- `GlSurface::release_scratch` frees the GPU buffers and textures Skia keeps only for reuse. The web page calls it when it renders new page images, and paths of more than 10 verbs no longer leave masks in Skia's GPU cache.

### Fixed

- `ChartNSView`'s `NSTextInputClient` conformance compiles without a warning, which Swift 6 mode reports as an error.
- Text extracted from an exported PDF is the source text, also through ligatures (`fl`, `ff`), right-to-left runs and wrapped lines.

## [0.1.0] - 2026-12-23

The first version: roadmap milestones M0 to M11 ([docs/ROADMAP.md](docs/ROADMAP.md)) for Windows, macOS, Linux and web, with an iPad app. Each milestone's evidence, departures and pending hands-on checks are in its `docs/M<n>-ACCEPTANCE.md` file; known limitations are in [docs/KNOWN-GAPS.md](docs/KNOWN-GAPS.md).

### Added

- **M0, visual and typographic parity:** the portable `View`, `Painter` and `TextMeasure` traits, the recorder `Surface`, the Skia backend with raster and PDF surfaces, bundled fonts, the ChordPro fixture chart, headless PDF export, the window hosts, the AppKit and iPad apps over UniFFI, and the web build with a desktop/web layout parity test.
- **M1, stylus and ink:** pointer samples with pressure, tilt, timestamps and capture; ink tools in the demo; replayable input recordings.
- **M2, animation:** the `anim` module (easing, additive tracks, fling).
- **M3, viewport:** the `viewport` module (zoom, pan and scroll with a stable focal point) and the `Scroll` and `PanEnd` events.
- **M4, vector paths:** the `path` module; filled and stroked paths, clip paths, gradients and general transforms.
- **M5, images and offscreen:** the `image` module, layers with opacity, blend, mask and shadow, and the `Offscreen` trait.
- **M6, nested views:** the `nest` module (placement, inherited clip and transform, event routing and capture).
- **M7, page curl:** textured meshes (`Painter::draw_mesh`) and the demo's page-turning book.
- **M8, typography:** the `paragraph` module (rich text, bidirectional and complex scripts, carets, selection and editing support).
- **M9, printing:** the `print` module (physical units, page sizes, margins), page PDF and PNG export, print preview, and native print on Apple hosts.
- **M10, performance:** budgets fixed before measuring, a byte-budget cache, WebGL 2 rendering on the web, and a performance suite on every target.
- **M11, native integration:** the embeddable `DrawingArea` in the demo, native hosts (Win32 menus and UI Automation, GTK 4, AppKit, iPad toolbar, HTML toolbar with an ARIA mirror), and the `access` module. Shipped to TestFlight as build 149.
- **After M11:** GPU rendering for the Windows and Linux windows (Skia Ganesh over OpenGL, with a CPU fallback); see [docs/DESKTOP-GPU.md](docs/DESKTOP-GPU.md). Not in TestFlight build 149.
- Dual licence, MIT OR Apache-2.0 ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)), declared in every package manifest. The desktop and web downloads carry both licences, [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES) and the font licences.
- A `Scans` workflow on every push and pull request: a dependency audit (cargo-deny, [deny.toml](deny.toml)) and a gitleaks secret scan of the full history.
- This changelog and [docs/RELEASING.md](docs/RELEASING.md).

### Changed

- The README describes the project as of M11.

### Fixed

- Web (WebGL 2): the first ease to the cards below the page could compile most of their shader programs in one frame, missing the frame p99 budget. The host now compiles them in idle ticks after the first frame.

### Known limitations

- No hyphenation and no IME composition. Korean text can break inside a word.
- PDF text extraction drops the `fl` and `ff` ligatures.
- On Windows, an open native drop-down or context menu is an unnamed pane in UI Automation; its rows are read through MSAA. The menus in the window's UI Automation tree are not affected.
- Hands-on checks on real hardware are still pending.
