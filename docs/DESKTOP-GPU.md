# Desktop GPU rendering (Windows, Linux)

The winit window of `stavro-graphics-demo` draws on the GPU through **Skia
Ganesh over OpenGL** on Windows and Linux. The CPU path is kept: the Skia raster
surface copied into the window through softbuffer. It is chosen with
`--renderer=cpu`, and it is used automatically whenever GPU set-up fails. The
web page already renders through WebGL 2 ([WEB.md](WEB.md)). The native Apple
apps keep their CPU raster; Metal there is a separate later step.

## Renderer per OS

| OS | Window renderer | Context | Fallback |
|---|---|---|---|
| Windows (x86_64) | Skia Ganesh GL | WGL (glutin), desktop GL, else GLES | softbuffer CPU raster |
| Linux (X11, Wayland) | Skia Ganesh GL | GLX or EGL (glutin picks; EGL on Wayland), desktop GL, else GLES | softbuffer CPU raster |
| macOS (winit demo) | CPU raster (softbuffer) | none | — |
| macOS / iPad apps | CPU raster in a layer (unchanged) | none | — |
| Web | Skia Ganesh WebGL 2 | browser | CPU raster (`?renderer=cpu`) |

### Why GL, and the alternatives

- **OpenGL (chosen for Windows and Linux).**
  - One host path serves both OSes: glutin + glutin-winit make the context
    on the winit window, and the same `GlSurface` already serves the web.
  - skia-safe ships a prebuilt binary for the key
    `ganesh-gl-jpegd-jpege-pdf-textlayout` on `x86_64-pc-windows-msvc` and
    `x86_64-unknown-linux-gnu`, so no Skia source build is needed.
  - Hosted CI runners have no GPU, but Mesa's llvmpipe provides a real
    software GL on both OSes, so the GPU path runs in CI.
  - It needs only two lines of first-party `unsafe` (below).
  - Costs:
    - on Windows, GL quality depends on the vendor's ICD;
    - the GL libraries are loaded at run time (`dlopen`/`LoadLibrary`) and
      add resident memory (see the numbers).
- **Direct3D 12 (Windows).** It is the native API, and WARP would give CI a
  software device. But skia-safe's `d3d` feature has no prebuilt for our
  feature set, and the device, queue and swap-chain glue is COM code with
  more `unsafe`. It is worth revisiting if a Windows GL driver proves
  unreliable on real hardware (hands-on row below).
- **Vulkan (Linux, Windows).** It needs an installed loader and ICD
  (lavapipe in CI), more glue (instance, device, swapchain through `ash`) and
  more `unsafe`, for no gain at M0-M5 drawing loads.
- **Metal (macOS).** It is the right macOS backend, but it belongs to the
  Apple hosts (`apple/`, `ffi/`), which are a separate task. The winit demo on
  macOS keeps the CPU path. The Skia key for `aarch64-apple-darwin` is
  unchanged, so `apple.yml` builds exactly what it did before.

## How it fits the contract

- **`GlWindow`** (in `stavro-graphics-skia` with the feature `desktop-gl`, on
  Windows and Linux only) is a concrete `Surface` holder:
  - a winit `Window`;
  - a glutin context and window surface;
  - a `GlSurface` over the default framebuffer (FBO 0, RGBA8, bottom-left
    origin, the config's stencil and samples).
- The host borrows a `Painter` for one pass (`gl.surface().painter(book)`)
  and then calls `present()`, which flushes Skia and swaps buffers. Nothing
  is read back. The traits are unchanged.
- **Offscreen caches (M5)** on the GPU path are GPU render targets on the
  same context (`SkiaOffscreen::gl`), refreshed before each pass, as on
  WebGL 2. The CPU path keeps the raster pool (`OffscreenPool::raster`).
- **Renderer choice** is `--renderer=auto|gpu|cpu` (default `auto`).
  - `auto` tries the GPU, then falls back to the CPU in a fresh window. The
    reason goes to stderr and into the smoke output (`renderer_why`).
  - `gpu` fails instead of falling back. CI uses it to prove the GPU path
    really ran.
  - Interactive runs swap on vertical sync. The smoke run swaps immediately,
    so its timings measure drawing rather than the display.
- **Linking.** The binary does not link GL. glutin loads `libEGL`/`libGL`
  (or `opengl32.dll`) at run time, so the CPU fallback still starts on a
  machine with no GL at all.

### First-party `unsafe`

This is the only first-party `unsafe` code added. It was approved
provisionally, with the conditions listed below.

| Site | Call | Why it is sound |
|---|---|---|
| `skia/src/desktop_gl.rs`, `create_context_and_surface` | `display.create_context(config, attrs)` (desktop GL, then GLES) | The raw window handle belongs to a live window. `GlWindow` owns that window and drops it last. |
| same function | `display.create_window_surface(config, attrs)` | Same reason: the surface is a `GlWindow` field dropped before the window. |

The conditions, and how each is met:
- **Drop order.** Rust drops fields top to bottom. `GlWindow`'s fields are
  `skia`, `surface`, `context`, `window`, and the struct documents that the
  order is load-bearing. Rust cannot test drop order, so the comment and
  review pin it.
- **Scope of the allowance.**
  - With `desktop-gl` on Windows and Linux, the crate is
    `deny(unsafe_code)`, and only that one function carries
    `#[allow(unsafe_code)]`.
  - Every other build of the crate keeps `forbid(unsafe_code)`.
  - The portable crate keeps `forbid(unsafe_code)`, and so does the demo.
- **The CPU path does not depend on this module.**

Everything else in the module is safe glutin and skia-safe API: config
selection, making the context current, Skia's GL interface from
`get_proc_address`, resizing and swapping.

GLX and WGL return a non-null stub for *any* function name. Skia would then
call a bogus `eglGetCurrentDisplay` while listing extensions and crash; this
happened under GLX. So the loader gives Skia `egl*` pointers only on an EGL
display.

## What CI runs

`m0-desktop.yml` runs every window smoke run in full:
- the ink replay, the M2 animation, the M3 navigation and the M5 images
  segments;
- two idle seconds that must request no frame;
- frame time, latency and memory.

Each smoke JSON names the renderer that ran (`"renderer"`, and on the GPU a
`"gpu"` object with platform, API, samples and stencil).

| Runner | `--renderer=gpu` | `--renderer=cpu` | Fallback |
|---|---|---|---|
| Linux (ubuntu-24.04, xvfb) | Mesa llvmpipe via GLX | yes | `auto` with `GALLIUM_DRIVER=none`: Mesa fails for real (`GLXBadFBConfig`) and the host must come up on the CPU |
| Windows (windows-2025) | Mesa llvmpipe: `opengl32.dll` + `libgallium_wgl.dll` from mesa-dist-win 26.3.1 (pinned, sha256-checked) placed beside a copy of the exe | yes | `auto` on the runner's own GL (Microsoft's GDI 1.1). Skia cannot use it, and the host falls back (`no current GL context for Skia`) |
| macOS | not built (CPU only, `apple.yml`) | — | — |

On the GPU, each smoke run also checks:
- **0 interactive readbacks.** The run fails if any frame before the
  test-only segment read pixels back.
- **Renderer parity** (test-only readbacks, counted separately). The run draws
  the same state on the GPU and with the CPU raster, then compares the
  frames with the web's tolerances from `web/parity/run.mjs`:
  - flat pixels within 1 per channel;
  - at most 0.5% of edge pixels (1% on the board) off by more than 48.
  - The states compared:
    - the M0 page at 100%;
    - the M5 board drawn directly;
    - the GPU's cached board against its direct board.

The headless checks (`--replay-check`, `--motion-check`, `--viewport-check`,
`--paths-check`, `--images-check`) do not use a window renderer, and they run
unchanged. Their window counterparts (the smoke segments above) run under
both renderers. M0 parity is unchanged: the PDF and the pinned chart ops do
not touch the window renderer.

## Numbers

These are from CI run 49768593066 (commit ed19d3f) on hosted runners **with
no GPU**: "GPU" here means Skia Ganesh on Mesa llvmpipe, a CPU emulation of
a GPU. Read them as proof that the path works and as a regression baseline,
not as GPU speed.

- Window: 1000 × 700 px at scale 1.
- Draw is the median of every frame. First latency is the first input to its
  frame. Steady latency is the median of the rest.
- RSS is resident memory at the end of the run. GPU MB is Skia's GPU
  resource cache (glyph atlas, programs, offscreen targets).

| Runner | Renderer | Draw median (ms) | Max draw (ms) | Latency first / steady median (ms) | M5 slide frame median (ms) | RSS (MB) | GPU MB |
|---|---|---|---|---|---|---|---|
| Linux | GPU (llvmpipe) | 3.10 | 629 (first frame: shader compile) | 2.94 / 2.78 | 15.0 | 233 | 34.0 |
| Linux | CPU | 3.99 | 11.8 | 4.28 / 3.69 | 11.9 | 38 | — |
| Linux | fallback (auto, GL broken) | 4.01 | 12.1 | 3.56 / 3.85 | 11.9 | 89 | — |
| Windows | GPU (llvmpipe) | 3.79 | 2993 (first frame: shader compile) | 3.65 / 3.90 | 26.2 | 178 | 33.8 |
| Windows | CPU | 5.84 | 18.6 | 5.84 / 4.12 | 14.1 | 46 | — |
| Windows | auto (GDI GL → CPU) | 5.70 | 18.2 | 4.26 / 4.29 | 14.1 | 47 | — |

What the numbers show:
- llvmpipe already beats the CPU raster on ordinary frames. It loses on the
  M5 slide, which composites large textures in software.
- The software driver costs 140–190 MB of resident memory, and its first
  frame compiles shaders on the CPU.
- On Linux, a failed GL attempt leaves about 50 MB of driver libraries
  mapped.
- Real-GPU numbers are a hands-on row.

## Hands-on (PENDING)

CI proves the GPU path only on a software GL. These rows need real hardware:

| Row | Windows | Linux |
|---|---|---|
| GPU renderer starts on a real driver (`--smoke --renderer=gpu`, check the `gpu` object) | PENDING | PENDING (X11 and Wayland) |
| Frame time, latency and memory on that GPU against `--renderer=cpu` | PENDING | PENDING |
| Interactive feel with vsync: fade, zoom easing, fling, the M5 slide | PENDING | PENDING |
| Resize, and a move between monitors with different scale factors (the surface follows; text stays sharp) | PENDING | PENDING |
| A machine with no usable GL falls back to the CPU and is usable | PENDING | PENDING |

## Known limits

- The whole window is redrawn each frame, on both renderers. Damage regions
  are M10 work.
- The `version` field is the platform string (for example `GLX 1.4` or
  `EGL 1.5`). It is not `GL_RENDERER`, so it does not name the driver. Reading
  that string would need a raw GL call.
- Windows on ARM and Linux on ARM are not built in CI.
