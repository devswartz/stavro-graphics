> **Stavro's revisions in docs/REVISIONS.md take precedence over M0.md where they conflict.**
>
> **The SDK direction of 2026-12-30, recorded there under Decisions, takes precedence over this file where they conflict.**

# Stavro Graphics · Instructions for Claude Code

Build **Stavro Graphics**, a reusable Rust graphics library, and prove it with one small native desktop demo. A tester must be able to download and run the demo from GitHub Actions on Windows, macOS and Linux without installing Rust or building the source. Each platform must also print the same test view to its own PDF surface and supply a downloadable sheet for comparison.

Read `M0.md` before coding. Inspect the repository and available toolchains, state a brief plan, then implement and verify it. Finish the three print files and report verification before stopping at M0. Defer all other graphics work.

## Names and ownership

Use the Cargo package `stavro-graphics`, the Rust crate `stavro_graphics` and the separate demo package and executable `stavro-graphics-demo`. Call the demo window **Stavro Graphics M0**. Keep the names `View`, `Painter` and `Surface` consistent across code, tests, documentation and build outputs.

Follow the Salami Method. Share drawing geometry, interaction behavior and tests. Keep native hosts thin and free to use their operating system directly.

| Owner | Responsibility |
| --- | --- |
| **View** | A portable trait for rendering and interaction, owned by the optional companion `stavro-application`, not by the graphics-only core. Borrow a `Painter` during `render`. Receive portable input and monotonic time. Return small requests the host can act on. A static view needs only `render`. |
| **Painter** | A portable drawing trait. Support save/restore, translation and scale, scoped clipping, filled rectangles, a stroked line and positioned glyph runs with a font identity. The renderer implements this contract. |
| **Surface** | A concrete drawing destination in a backend, such as a window target, a PDF page or the test recorder. The host manages its lifetime and obtains a painter for a draw pass. Keep it out of the portable trait signatures. |
| **Demo application** | Supply the actual chart view, sample text, staff and note geometry, glyph positions, selection, hit testing, zoom policy, shortcut and fade. Consume only public library APIs. |
| **Host and renderer** | Create windows and surfaces, translate input, handle DPI, manage graphics resources, schedule frames and present. Reuse an implementation across targets where practical. |

The test host uses a recording backend. The window and PDF hosts each follow this pattern with a concrete `Surface`.

```rust
use stavro_graphics as graphics;
use recording::Surface;

fn draw(view: &dyn graphics::View, surface: &mut Surface) {
    let mut painter = surface.painter();
    view.render(&mut painter);
}
```

The borrow ends before the host presents a frame, finishes a PDF page or reads the result. The same view can render to a different surface on its next call. Keep `Surface` concrete in each backend. M0 needs only the two portable traits.

Two rules apply across backends and hosts. A child view inherits the parent’s transform and clip. Hosts may combine repaint requests while preserving the order, timing, precision and anchor of each zoom sample. Use the small fixtures in `M0.md` to verify both rules without building a view hierarchy or animation framework.

Keep supporting geometry, event and reply types small. The library must be usable without a window or GPU. Keep native handles, SDK types, OS conditionals and toolkit imports at the edge. Use safe Rust and `#![forbid(unsafe_code)]` in the portable crates. Leave commands in application code. Omit `on_command` from both traits.

Keep music-specific decisions in the demo. It resolves noteheads and stem positions and sends ordinary glyphs, lines and rectangles to the painter. The two-note test requires no notation API, rotated ellipse, new transform or music-specific event.

## Preserve native capabilities

The shared contract sets a baseline. Never remove a useful native capability solely because another OS lacks it. Let hosts offer richer input or faster rendering while preserving shared behavior.

- Translate an OS feature into a shared operation when it fits. A precision pinch can supply its actual fractional zoom and focal point. A keyboard can supply a fixed zoom step. Both exercise the same view logic.
- If a feature needs richer semantics, keep it in the host or a narrow, typed, opt-in extension beside the shared contract. Document the behavior when unavailable. Preserve native precision and leave unrelated hosts untouched.
- Test both the enhanced and ordinary paths. Keep the ordinary path usable on hardware without the feature. No synthetic replacement for an unavailable device is required in the app.
- Add an abstraction only when it supports a current test or a real implementation difference. Avoid a universal Window interface, feature registry, event bus, scheduler framework or parallel wrappers for every native API.

## Implementation freedom

The starter demonstrates one design. Keep the agreed names, ownership boundaries and observable acceptance criteria. You may revise data structures, signatures, module boundaries, private implementations, the workflow template and the test harness. Preserve behavioral coverage and briefly explain significant departures.

**GPU-accelerated rendering is preferred for interactive windows where supported. Software rendering is sufficient for M0 on every platform.** Keep headless tests, CI and PDF export usable without a GPU.

Prefer Skia through `skia-safe`. Choose another renderer if it materially simplifies M0 and record the tradeoff. A shared windowing crate such as `winit` is fine. Use native facilities directly where needed. Choose private types, dependencies, module layout and testing tools. Keep rendering batch-friendly and avoid per-glyph host calls or forced GPU readbacks.

Proceed independently on routine choices. Raise a specific decision if you must change a required behavior or boundary, or introduce first-party unsafe code. Continue independent work. Keep evidence of any failing case.
