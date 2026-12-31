# stavro-application

> **Experimental.** The API may change in any version, without a deprecation period. This crate is an optional companion of [Stavro Graphics](https://github.com/devswartz/stavro-graphics), not a part of it: the drawing crates never depend on it, and a program that only draws, prints or measures text does not need it.

What an interactive program needs around a drawing, with no window system in it: input, routing, focus, text input, accessibility, frame scheduling and an embeddable drawing area. The host still creates the window, translates the platform's input and presents the pixels.

## What it holds

Everything here worked before this crate existed and is kept as it was. No features were added.

| Capability | Items | Defined in |
| --- | --- | --- |
| A view as one embeddable control: input, resize, scale, focus, partial repaint, resource counts, disposal | `DrawingArea`, `Hooks`, `area` | here |
| Repaint and frame scheduling, frame counters | `Session`, `Stats` | here |
| Pointer capture; the tap, pan and pinch fallback; cancellation on focus loss | `PointerRouter`, `pointers` | here |
| The interactive view and its messages | `View`, `Event`, `Reply`, `Modifiers`, `dispatch` | `stavro-graphics` |
| Mouse, touch and pen samples (pressure, tilt), release velocity | `pointer` | `stavro-graphics` |
| Routing, capture and focus for child views | `nest::{Router, Routed, deliver, render_child}` | `stavro-graphics` |
| The accessibility tree and its actions | `access` | `stavro-graphics` |
| Input-method composition | `TextEdit`, `TextTarget`, `text_input` | `stavro-graphics` |

## Which path to import

**Import all of these from `stavro_application`.** That is the documented path. Items defined in `stavro-graphics` are re-exported here, so `stavro_application::View` and `stavro_graphics::View` are the same trait and code on either path works together. The definitions are planned to move here, and the `stavro_graphics` paths will then end.

Import drawing from `stavro_graphics`: `Painter`, geometry, `Damage`, text, paths, images, animation, `nest::Placement`, and the UTF-8 and UTF-16 offset conversions in `text_input`.

`stavro-graphics-host` is an adapter with the older paths `stavro_graphics_host::{DrawingArea, Session, …}`. It re-exports the host items of this crate and has no code of its own.

## Build, test and run

From the root of the repository. The first build downloads a prebuilt Skia; Linux also needs the fontconfig and FreeType development packages.

```sh
packaging/companion.sh     # format, clippy, build, tests, embed, documentation and a project outside the workspace

cargo test --locked -p stavro-application -p stavro-graphics-host
cargo run --locked -p stavro-application --example embed
```

`embed` is a complete host for a small view, without a window: it presses a box, drags it, lets go, runs the frames the view asks for and checks the pixels. The same check runs as a test. CI runs `packaging/companion.sh` in the Packages workflow on Linux, Windows and macOS, and the tests again with the whole workspace. The iPad and web builds compile the crate for iOS and WebAssembly.

Larger users in the repository are the demo's chart (`chart/`) and its native hosts (`demo/`, `gtk/`, `ffi/` with the Swift package, `web/`). All of them import the interactive types from `stavro_application`.

## Known gaps

- The view side is still defined in `stavro-graphics`, so a drawing-only program compiles it too.
- The tests of `stavro-graphics` and `stavro-graphics-skia` still use the older paths, on purpose.
- `DrawingArea` needs `stavro-graphics-skia`; there is no other renderer.
- Platform bridges (UI Automation, AT-SPI, AppKit, UIKit, input methods, menus) are in the demo's hosts, not in this crate.
- There is no widget set, layout, command system or view tree, and none is planned.
- Screen readers, input methods and touch have not been checked by hand on every platform: [docs/KNOWN-GAPS.md](https://github.com/devswartz/stavro-graphics/blob/main/docs/KNOWN-GAPS.md), [docs/SCREEN-READERS.md](https://github.com/devswartz/stavro-graphics/blob/main/docs/SCREEN-READERS.md).

## Status and resuming development

It is not packaged or published, and no compatibility is promised. Use it from a checkout, with `stavro-graphics` and `stavro-graphics-skia` from the same one: [docs/PACKAGING.md](https://github.com/devswartz/stavro-graphics/blob/main/docs/PACKAGING.md#from-the-host-crate-to-030). [packaging/consumers/companion](https://github.com/devswartz/stavro-graphics/blob/main/packaging/consumers/companion/src/main.rs) is a project that does.

To resume, read [docs/sdk/REQUIREMENTS-MAP.md](https://github.com/devswartz/stavro-graphics/blob/main/docs/sdk/REQUIREMENTS-MAP.md), "Proposed steps". This crate is step 4, step 5 pointed the repository's own crates at it, and step 6 took it out of the packaged set and gave it a CI job of its own. The next ones that concern it:

1. Step 7: move the definitions of the view side here, one group at a time.
2. Step 8: move caret, scroll and fling policy here.

Revision `485057f349e94a3b6e260380db48e105e4b8eef6` is the last one before this work, with its test results in [docs/sdk/BASELINE.md](https://github.com/devswartz/stavro-graphics/blob/main/docs/sdk/BASELINE.md). The host code was moved with `git mv`: `git log --follow application/src/area.rs` shows its history.

Licensed under MIT OR Apache-2.0.
