# stavro-graphics-host

Host support for [Stavro Graphics](https://github.com/devswartz/stavro-graphics): what a native window, widget or canvas needs to show a `View`, without choosing a toolkit.

- `DrawingArea`: a view as one embeddable control, rendered to an RGBA buffer that repaints only what changed.
- `Session`: a view with its scheduling state (repaint, next frame) and frame counters, for a host that paints by itself.
- `PointerRouter`: pointer capture, and the tap, pan and pinch fallback for contacts no view claims.

The host creates the window, translates the platform's input and presents the pixels. `examples/embed.rs` is a complete host for a small view, checked by its own test:

```sh
cargo run --example embed
```

Licensed under MIT OR Apache-2.0.
