# Roadmap

Stavro Graphics grows one milestone at a time. Every milestone targets four
platforms: **Windows, macOS, Linux and web**. A milestone is complete only when
all four pass; a green build alone covers only the checks it ran. Per-target
status per milestone: [M0-ACCEPTANCE.md](M0-ACCEPTANCE.md), [M1-ACCEPTANCE.md](M1-ACCEPTANCE.md).

| # | Title | Goal |
|---|---|---|
| M0 | Visual and typographic parity | One page with the same fonts, content and page width gives matching line breaks, baselines, chord anchors, note positions, stem joins and clip boundaries at 100% and 125%, on screen and in the PDF sheet; density changes keep the logical layout. |
| M1 | Stylus and ink | Write on the M0 sheet with pen, mouse or touch through native colour, width, highlighter and eraser controls. Pointer id, device type, timestamps, optional pressure and tilt and the order of coalesced samples are preserved; a claimed contact is captured beyond the drawing area; velocity comes from timestamps; predicted samples are display-only. Replayable input recordings run on every target. |
| M2 | Animation | Time-based animation with frame scheduling that stops when the view is settled. |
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
- **M10 (early, web)**: the web page renders through WebGL 2 (Skia Ganesh) with the CPU raster as the fallback (`?renderer=cpu`, or no WebGL 2); GL against CPU pixel parity and per-renderer frame time and memory run in CI ([WEB.md](WEB.md)).

### M1 design in one paragraph

The library adds only small portable pointer types (`PointerId`, `PointerKind`, `PointerPhase`, `PointerSample` with optional pressure and tilt, `Tilt`, `VelocityTracker`), the `Event::Pointer` and display-only `Event::Predicted` events, and one reply flag, `Reply::capture`, which a host turns into its native capture (`setPointerCapture` on the web, the implicit grab on winit, AppKit and UIKit). There is no capture manager in the library. The demo owns strokes, smoothing, tools, eraser, undo and page coordinates (`demo/src/ink.rs`), the shared router that acts on `capture` (`demo/src/pointers.rs`) and the replay line format (`demo/src/replay.rs`, fixtures in `assets/replay/`).
