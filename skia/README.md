# stavro-graphics-skia

The Skia backend for [Stavro Graphics](https://github.com/devswartz/stavro-graphics). It gives a `stavro_graphics::Painter` for a CPU raster surface, a PDF page or, with a feature, an OpenGL surface, and it shapes text with the same font bytes it draws. Applications depend on `stavro-graphics-sdk`, which re-exports this crate without its name.

```rust
use stavro_graphics::{Painter, Rect};
use stavro_graphics_skia::{fonts::bundled, RasterSurface};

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

## Features

| Feature | Adds |
| --- | --- |
| `gl` | Skia Ganesh over OpenGL or WebGL 2, and `GlSurface`. Always on for Windows and Linux. Its constructors, `GlSurface::new_current` and `GlSurface::with_loader` (a host's own GL function loader), are `unsafe`. |
| `desktop-gl` | `GlWindow`, a GL context and surface for a winit window (Windows and Linux). For this repository's demo, not part of the SDK. |
| `_backend-access` | Skia itself, for this repository's diagnostics. Not part of the SDK. |

`skia-safe` is pinned to one version, because its feature set selects a prebuilt Skia binary. The first build downloads that binary; a target without one builds Skia from source.

## Fonts and licence

The crate is MIT OR Apache-2.0. The fonts under `assets/fonts` are compiled into it and keep their own SIL Open Font License 1.1; each folder has its `OFL.txt`, and `assets/fonts/README.md` lists sources and hashes. An application that ships this crate must ship those notices too.
