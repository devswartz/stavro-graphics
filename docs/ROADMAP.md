# Roadmap

Stavro Graphics grows one milestone at a time. Every milestone targets four
platforms: **Windows, macOS, Linux and web**. A milestone is complete only when
all four pass; a green build alone covers only the checks it ran. Per-target
status for the current milestone is in [M0-ACCEPTANCE.md](M0-ACCEPTANCE.md).

| # | Title | Goal |
|---|---|---|
| M0 | Visual and typographic parity | One page with the same fonts, content and page width gives matching line breaks, baselines, chord anchors, note positions, stem joins and clip boundaries at 100% and 125%, on screen and in the PDF sheet; density changes keep the logical layout. |
| M1 | Stylus and ink | Pressure-aware stylus input and ink strokes that follow zoom and pan, with coalesced samples in order and predicted samples kept in the host. |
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
