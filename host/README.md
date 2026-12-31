# stavro-graphics-host

Host support for [Stavro Graphics](https://github.com/devswartz/stavro-graphics): what a native window, widget or canvas needs to show a `View`, without choosing a toolkit.

- `DrawingArea`: a view as one embeddable control, rendered to an RGBA buffer that repaints only what changed.
- `Session`: a view with its scheduling state (repaint, next frame) and frame counters, for a host that paints by itself.
- `PointerRouter`: pointer capture, and the tap, pan and pinch fallback for contacts no view claims.

The host creates the window, translates the platform's input and presents the pixels.

This crate is an adapter. The code, its tests and the `embed` example are in `stavro-application`, the experimental companion crate, and this one re-exports it under the paths it has always had. `tests/paths.rs` names each of them.

Neither is part of the SDK, and neither is packaged since 0.3.0. New code uses `stavro-application`; how to move: [docs/PACKAGING.md](https://github.com/devswartz/stavro-graphics/blob/main/docs/PACKAGING.md#from-the-host-crate-to-030).

Licensed under MIT OR Apache-2.0.
