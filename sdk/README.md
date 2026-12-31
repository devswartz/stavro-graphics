# stavro-graphics-sdk

[Stavro Graphics](https://github.com/devswartz/stavro-graphics) in one crate: measure text, draw to pixels, keep images and write PDFs. It holds everything of `stavro-graphics` and the surfaces of its renderer, and no name in it says which renderer that is.

```rust
use stavro_graphics_sdk::{fonts::bundled, Painter, RasterSurface, Rect};

fn square(painter: &mut dyn Painter) {
    painter.fill(Rect(8., 8., 16., 16.), [32, 39, 47, 255]);
}

let fonts = bundled::book().expect("the bundled fonts load");
let mut surface = RasterSurface::new(64, 64, 2.).expect("a small surface");
surface.clear([255; 4]);
square(&mut surface.painter(&fonts));
assert_eq!(surface.take_errors(), vec![]);
assert_eq!(surface.pixels().get(20, 20), [32, 39, 47, 255]);
```

| Feature | Adds |
| --- | --- |
| `gl` | `GlSurface`: the same drawing on the GPU, through the current OpenGL or WebGL 2 context. On macOS and the web this builds the renderer from source. |
| `test-support` | `recording`: a surface that records what is drawn and a synthetic text measure, for tests. |

Platforms, threads, ownership, limits and the way from older versions: [handoff](https://github.com/devswartz/stavro-graphics/blob/main/docs/sdk/HANDOFF.md).

The crate is MIT OR Apache-2.0. The fonts compiled into the renderer are under the SIL Open Font License 1.1; a program that ships them must ship their notices (`stavro-graphics-skia`, `assets/fonts`).
