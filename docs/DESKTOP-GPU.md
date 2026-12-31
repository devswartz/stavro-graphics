# Desktop GPU rendering (Windows, Linux)

The winit window of `stavro-graphics-demo` and the M11 winit shell (the
Windows host, also built on Linux) draw on the GPU through **Skia Ganesh over
OpenGL** on Windows and Linux. The CPU path is kept: the Skia raster
surface copied into the window through softbuffer. It is chosen with
`--renderer=cpu`, and it is used automatically whenever GPU set-up fails. The
web page already renders through WebGL 2 ([WEB.md](WEB.md)). The native Apple
apps keep their CPU raster; Metal there waits for a decision
([METAL-PROPOSAL.md](METAL-PROPOSAL.md)).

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
  - It needs only four small functions with first-party `unsafe` (below).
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
  - a glutin window surface;
  - a `GlSurface` over the default framebuffer (FBO 0, RGBA8, bottom-left
    origin, the config's stencil and samples);
  - a handle on the GL context and Skia `DirectContext` that it shares with
    every other window of the thread (`GlShare`, below).
- The host borrows a `Painter` for one pass (`gl.surface().painter(book)`)
  and then calls `present()`, which flushes Skia and swaps buffers. Nothing
  is read back. The traits are unchanged.
- **Offscreen caches (M5)** on the GPU path are GPU render targets on the
  same context (`PoolOffscreen::gl`), refreshed before each pass, as on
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

These are the only first-party `unsafe` operations in the crate. The first two
glutin calls were approved provisionally, with the conditions listed below. The
reset status call was approved on 2026-12-26. `find_wgl_config` came on
2026-12-27: it makes two calls that glutin-winit made for us until then, in the
same order, so that each part of the GL start-up is timed. glutin-winit makes
them in one call and offers no place for a clock in between.

| Site | Call | Why it is sound |
|---|---|---|
| `skia/src/desktop_gl.rs`, `create_context` | `display.create_context(config, attrs)` (desktop GL, then GLES) | The raw window handle belongs to a live window: the share's hidden anchor window, which it owns and drops last. |
| `skia/src/desktop_gl.rs`, `create_window_surface` | `display.create_window_surface(config, attrs)` | The surface is stored beside the window it draws in and dropped before it. |
| `skia/src/desktop_gl.rs`, `Shared::ask_driver` | `glGetGraphicsResetStatus()`, or its `ARB`, `KHR` or `EXT` name, through the pointer from glutin's `get_proc_address` | The pointer is not null and is used only if the context lists the extension that defines the function. All four names have the same signature, `GLenum f(void)`. The context it was loaded for is owned beside it and is checked to be current before each call. |
| `skia/src/desktop_gl.rs`, `find_wgl_config` (Windows only) | `Display::new(handle, WglThenEgl)` and `display.find_configs(template)` | Windows' display handle holds no pointer. The raw window handle belongs to the anchor window, which is borrowed for the whole call. Under WGL the config keeps that window's device context and uses it later, so the shared state owns both and drops the config before the window. |

The conditions, and how each is met:
- **Drop order.** Rust drops fields top to bottom. In `GlWindow` and in the
  shared state, the Skia objects go first, and every GL surface and context
  goes before the window it was made from. The structs document that the
  order is load-bearing.
  Rust cannot test drop order, so the comments and review pin it.
- **Scope of the allowance.**
  - A build of the crate with `GlSurface` (Windows, Linux and the web) is
    `deny(unsafe_code)`. Only those four functions carry
    `#[allow(unsafe_code)]`, and `GlSurface::new_current` and
    `GlSurface::with_loader`: they have no unsafe operation but are
    `unsafe fn`s, which the lint rejects too. A unit test calls the second.
  - A build without `GlSurface` keeps `forbid(unsafe_code)`.
  - The portable crate keeps `forbid(unsafe_code)`, and so does the demo.
- **The CPU path does not depend on this module.**

Everything else in the module is safe glutin and skia-safe API: config
selection, making the context current, Skia's GL interface from
`get_proc_address`, resizing and swapping.

GLX and WGL return a non-null stub for *any* function name. Skia would then
call a bogus `eglGetCurrentDisplay` while listing extensions and crash; this
happened under GLX. So the loader gives Skia `egl*` pointers only on an EGL
display.

## The M11 shell (several windows)

The shell (`demo/src/shell.rs`, `--shell` and the Windows default) opens one
OS window per document, and each window gets its own target:
- **GPU:** a `GlWindow` on the shell's one `GlShare`.
- **CPU:** the softbuffer surface and raster strip, as before.

The renderer is chosen per window:
- `auto` tries the GPU for each new window until one attempt fails. After
  that, every later window goes straight to the CPU, and the reason is kept
  in `renderer_why`.
- `gpu` makes a failed window an error.
- `cpu` never tries GL.

**One context for all windows.** `GlShare` makes the GL context and Skia's
`DirectContext` once, on a small window that is never shown, so they outlive
any document window. Each `GlWindow` adds only its own surface. Programs,
glyph atlases and the GPU cache are shared.
- `GlWindow::make_current` (safe glutin API) runs before each window's pass,
  and again before a closing window's area drops its GPU cache images.
  `surface`, `resize` and `present` make their window current themselves.
- A thread has at most one live context. A second `GlShare` on the thread joins
  the live one, and Skia's context is abandoned before its GL context goes. A
  surface or image that is swapped, kept too long or used out of turn is
  therefore in the current context or makes no GL calls. The host's part: a GL
  context this crate did not make (GTK's, or one from the host's own glutin) must
  not be current while a `GlWindow`'s surface or image is used or dropped. Safe
  calls can make one current, and nothing checks it.
- The shares of a thread have one cache limit, as they have one cache.
- `GlShare::contexts_made()` counts the contexts. The smoke run checks that
  it stays at one however many windows open.

**Where a window's create time went.** `GlShare::create_steps()` gives the times
of the last completed `window` or `attach`, step by step. The first window has
nine steps on Linux and eleven on Windows, from the GL display to Skia's
surface; a later one has the last three. The steps do not overlap and take no
longer than the call. The list is empty before the first window and after a
failed one. It is a diagnostic for reports: the names are not a stable contract.
On Windows the GL display is timed in three parts (`hidden_window`, `gl_display`,
`pixel_format`), to show which one is slow when a launch is. Loading the driver
on another thread was tried and taken out again: [COLD-CREATE.md](COLD-CREATE.md).

**When the context is lost**, no window can use it any more:
1. The failing call reports it, and `GlWindow::is_lost()` is true for every
   window.
2. The shell drops all GPU images, makes a new `GlShare` and gives each
   window a new target on it. Documents, selection and zoom are not touched.
3. If no new context can be made, each window is replaced by a fresh one on
   the CPU renderer. `--renderer=gpu` fails instead.

**How a driver reset is noticed.** The context is asked for with reset
notification (glutin's `RobustLoseContextOnReset`). If the platform does not
offer it, or refuses it, the context is made without, as before. With it, and
with a robustness extension in the context, `GlWindow::present` asks the
driver for its reset status after the flush and before the swap: one GL call
per frame.
- `GL_NO_ERROR` changes nothing.
- Any other status (guilty, innocent, unknown, or a value OpenGL does not
  define) loses the context, and the steps above follow.
- `GlWindow::reset_check()` names the GL function asked, or says why the check
  is unavailable. The reports carry it as `reset_check` in the `gpu` object.
  Unavailable means the behaviour before this check: a reset is seen when a
  call fails.
- GLX and WGL return a pointer for any name, so the extension decides, not the
  pointer.

If the new context is lost in its first frame, the driver is taken to be
still down: `auto` goes on with the CPU, `--renderer=gpu` fails.

A GPU pass in the shell:
1. Refresh the area's caches as GL render targets (`GlSurface::offscreen`).
2. Clear to the backdrop.
3. Draw the toolbar strip, clipped to its band.
4. Draw the area, translated below the strip and clipped to it.
5. Present.

Nothing is read back. The shell smoke report adds `renderer`,
`renderer_requested`, `renderer_why` and the `gpu` object.

`--perf-check` (M10) measures the CPU renderer, the path its budgets were set
for. `--renderer=gpu --perf-check` runs the same suite on the GPU and writes
`m10-perf-<os>-gpu.json`; it fails if there is no GPU renderer. **The GPU report
is judged by the same budgets**, the 192 MB process peak (`peak_rss`, and on Windows `peak_rss_os`) included,
although that budget's text describes the CPU renderer. The 128 MB figure for
GPU resources is a target and report only
([M10-BUDGETS.md](M10-BUDGETS.md#desktop-gpu-memory-targets-not-budgets)).

The GTK host has no GL context of its own. It draws on the CPU and gives GTK
each frame as a texture, so there is nothing for it to share.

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

**M11 shell.** The judged M11 Windows run (`windows.ps1 m11`, `m11/`) runs
the shell on `auto`. On the runner's GDI GL that is the **CPU fallback**
(`renderer_why`: `GPU unavailable: no current GL context for Skia`). An
informational step (`continue-on-error`, artifact `m11-renderers-*`) also
runs the shell smoke with `--renderer=gpu` and `--renderer=cpu` (its loss
checks are judged, see below):
- on Windows, with the Mesa llvmpipe DLLs as above;
- on Linux, the winit shell under xvfb. The Linux M11 host is the GTK app,
  which this branch does not change.

The headless checks (`--replay-check`, `--motion-check`, `--viewport-check`,
`--paths-check`, `--images-check`) do not use a window renderer, and they run
unchanged. Their window counterparts (the smoke segments above) run under
both renderers. M0 parity is unchanged: the PDF and the pinned chart ops do
not touch the window renderer.

**Shared context and its loss.** The shell smoke run on the GPU opens three
windows and checks that they made one context. It simulates a loss
(`GlShare::lose`) and checks that every window comes back on a new context
with the pixels it had. It then loses the context again while no new one can
be made, and every window must come back on the CPU.

`GlShare::refuse(Some(reason))` (`stavro-graphics-skia`, feature
`desktop-gl`) is how a test gets that second case: until
`GlShare::refuse(None)`, making a new context fails with `reason`, as on a
machine without usable GL. A context that is alive stays.

The M0 window's smoke run checks its one window in more states (the page, the
board, the desk, the book and the document) and prints one line:

```text
{"recovery": {"pass", "failed", "new_contexts", "loss_new_context",
  "loss_cpu_fallback", "driver_reset", "start_cpu_fallback",
  "renderer_gpu_refuses", "negative_controls"}}
```

- `loss_new_context`: one row per state after a loss on a new context. Each
  row compares the ink, annotations, draw ops and pixels with the state
  before (`against_before`) and with a window that lost nothing
  (`against_fresh`).
- `loss_cpu_fallback`: losses at the board and the document with the new
  context refused. The window must end on the CPU with the pixels of a window
  that started there.
- `driver_reset`: the reset statuses are injected (`GlShare::pretend_reset`,
  `"injected": true`); no driver is reset.
  - `new_context`: one row per state, as in `loss_new_context`, each after
    another status.
  - `twice_cpu_fallback`: the new context is reset too, and the window ends on
    the CPU.
  - `no_error`: the negative control. A present that finds `GL_NO_ERROR` must
    not start a recovery.
  - `check`, `check_available`: `GlWindow::reset_check()`.
    `driver_queries_without_loss` counts the real answers of this machine's
    driver in a walk that must keep its one context. It must be above 0
    exactly where the check is available.
- `start_cpu_fallback`: a window that starts with the context refused
  (`"injected": true`).
- `renderer_gpu_refuses`: the errors `--renderer=gpu` gives without a context,
  at start and after a loss.
- `negative_controls`: recoveries broken on purpose (old images kept, the last
  stroke lost). The checks must catch both.

A second line, `{"gl_shares": {"pass": true}}`, covers what safe code can do with
`GlWindow::surface`: use a window's surface after another share's window, draw one
share's image in another's window, swap two surfaces, keep an image longer than
its share, close a window after its context was lost, and abandon a surface.

On a machine with no usable GL, `--renderer=auto` prints the line with only
`pass`, `start_cpu_fallback` (`"injected": false`) and one negative control.
`--renderer=cpu` does not print it. The smoke run fails if `pass` is false.

**What is judged.** The last step of both `m0-desktop.yml` jobs, **GL context
loss and recovery on llvmpipe (judged)**, runs
`scripts/recovery-summary.py` over the reports of the two informational steps
and fails the job unless:

- the shell smoke's three shared-context and loss checks are present and pass;
- its three checks of the GL start-up are too: every step is reported, in order,
  for the first window and a later one, and `launch` times the first window. How
  long a step takes is not judged;
- the `--renderer=gpu --perf-check` `recovery` check and every run's loss pass,
  with one new context per loss.

A missing report fails it. It does not judge the other rows of those reports:
llvmpipe misses the memory budgets of the M10 suite
([Known limits](#known-limits)) and some M11 budgets, and both informational
steps stay informational. The M0 window's smoke run is judged as a whole.

**Device check.** `--device-check` runs as an informational step on both
runners ([DEVICE-RESULTS.md](DEVICE-RESULTS.md)).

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

## After the merge onto main (M11)

The branch was merged onto main `9d7504b`, the M11 judged tree, and measured
at `09fdbb9`:
- desktop run 50106727739;
- web run 50106727475;
- Apple run 50106728606.

The comparison is against main's runs on `b0c925c`: desktop 49971219716, web
49971219718 and Apple 49971219730. The hosted runners have **no GPU**:
- Every judged desktop row below measures the **CPU** path. M10 is CPU only.
  The judged M11 Windows shell is `auto`, which falls back to the CPU on GDI.
- "GPU" rows are Skia Ganesh on Mesa llvmpipe.

### Judged rows (M10 `--perf-check`, M11 `--regression-check` and hosts)

| Target | Row | Budget | Main (b0c925c) | Branch (09fdbb9) | Result |
|---|---|---|---|---|---|
| Windows | M10 frame median / p95 / p99 (ms), CPU | 25 / 50 / 100 | 8.48 / 12.81 / 15.40 | 13.69 / 18.97 / 22.27 | PASS |
| Windows | M10 latency first p95 / steady median (ms) | 100 / 33 | 15.23 / 6.46 | 23.03 / 10.27 | PASS |
| Windows | M10 peak RSS (MB) | 192 | 143.95 | 141.66 | PASS |
| Linux | M10 frame median / p95 / p99 (ms), CPU | 25 / 50 / 100 | 10.76 / 15.17 / 17.54 | 11.06 / 15.81 / 18.07 | PASS |
| Linux | M10 latency first p95 / steady median (ms) | 100 / 33 | 17.16 / 8.42 | 18.85 / 8.53 | PASS |
| Linux | M10 peak RSS (MB) | 192 | 146.53 | 150.76 | PASS |
| macOS | M10 winit / app frame median (ms) | 33 | 10.49 / 12.67 | 12.26 / 12.99 | PASS |
| Web GL | M10 frame median / p95 / p99 (ms) | 16 / 50 / 100 | 11.6 / 19.9 / 26.2 | 11.2 / 18.3 / 22.6 | PASS |
| Web CPU | M10 frame median / p95 / p99 (ms) | 120 / 200 / 300 | 64.9 / 98.7 / 135.4 | 69.9 / 101.3 / 134.2 | PASS |
| Windows, Linux, macOS | M11 `--regression-check` (M2–M11, 10 suites) | all pass | pass | pass | PASS |
| Windows | M11 shell (`auto`, CPU fallback): frame median / p95 / p99 (ms) | 25 / 50 / 100 | 2.05 / 5.03 / 5.77 | 3.40 / 7.69 / 8.75 | PASS |
| Windows | M11 shell warm create median / p95, cold (ms) | 150 / 250, 500 | 36.4 / 39.7, 77.6 | 47.5 / 50.2, 125.2 | PASS |
| Windows | M11 UI Automation, integration | pass | pass | pass | PASS |
| Web GL / CPU | M11 area frame p95, nearest rank (ms) | 50 / 200 | 8.4 / 45.1 | 11.1 / 33.4 | PASS |
| Linux | M11 GTK at `GDK_SCALE=2` | see M11-BUDGETS | FAIL (frame, first-input, warm create) | FAIL: frame 28.68 / 64.51 / 107.88, first-input max 115.09, warm create median 194.05 | **FAIL** (as on main) |

What the judged rows show:
- **The only judged FAIL is the GTK Linux host at scale 2.** That host is
  not part of this branch (`gtk/` is unchanged). It is the same honest FAIL
  as on main ([M11-ACCEPTANCE.md](M11-ACCEPTANCE.md)).
- **The runner CPUs differ between runs, and that explains the deltas.**
  Windows M10 ran on an AMD EPYC 9V45 on main and an Intel Xeon Platinum
  8573C on the branch (an EPYC 7763 in the first branch run, 50102535559).
  The M10 window code is unchanged CPU code.
- **No budget was changed.**

### Informational rows: GPU on Mesa llvmpipe (not judged)

Window smoke (`--smoke`, 1000 × 700, run 50106727739):

| Runner | Renderer | Draw median / max (ms) | Latency first / steady median (ms) | RSS (MB) |
|---|---|---|---|---|
| Linux | GPU (llvmpipe, GLX) | 4.57 / 1210 | 3.07 / 6.70 | 293.9 |
| Linux | CPU | 6.50 / 36.8 | 5.45 / 8.93 | 55.9 |
| Linux | fallback (`GALLIUM_DRIVER=none`) | 6.66 / 36.9 | 4.55 / 9.09 | 105.5 |
| Windows | GPU (llvmpipe, WGL) | 6.30 / 2476 | 5.50 / 7.45 | 249.8 |
| Windows | CPU | 8.69 / 42.1 | 6.91 / 9.49 | 60.2 |
| Windows | auto (GDI GL → CPU) | 8.39 / 42.4 | 5.44 / 9.57 | 60.1 |

Every smoke run passes, including the 0-readback and GPU/CPU parity checks.

The M11 shell smoke against the M11 budgets:

| Runner | Renderer | Frame median / p95 / p99 (ms) | Warm create median / p95 (ms) | Cold (ms) | Growth over 50 cycles (MB, ≤ 8) | Result |
|---|---|---|---|---|---|---|
| Windows | CPU | 3.40 / 7.88 / 8.91 | 47.5 / 51.3 | 111.1 | pass | PASS |
| Windows | GPU (llvmpipe) | 5.20 / **353.7** / **358.1** | **436.5** / **445.3** | **600.5** | **23.2** | **FAIL** (frame p95/p99, warm, cold, growth) |
| Linux (winit) | CPU | 2.89 / 5.21 / 6.17 | 23.4 / 24.9 | 38.5 | 0.0 | PASS |
| Linux (winit) | GPU (llvmpipe) | 3.17 / 24.73 / 26.56 | 51.2 / 53.2 | 107.3 | **12.2** | **FAIL** (growth) |

The first branch run (50102535559, commit 1a92265) had the same pattern:
- Windows GPU: frame p95 412.6 ms, warm create 491.3 ms and cold 648.9 ms
  failed; growth 4.1 MB passed.
- Linux GPU: passed every row, with growth 5.65 MB.

Why the GPU shell misses on llvmpipe:
- **First paint of each window.** Every new window has a fresh GL context
  and Skia `DirectContext`, so its first paint compiles Skia's GL programs
  again.
  - The shell's frame-time row counts every paint of the run, including the
    first paint of each of the 55 lifecycle windows (about 18% of the 298
    frames). On Windows llvmpipe a compile costs about 400 ms, so p95 and
    p99 land on those first paints, and so does warm create.
  - On Linux the same rows pass. Mesa's on-disk shader cache is the likely
    reason; it is not verified on Windows.
- **Memory growth** is driver warm-up, not a leak, and it varies by run
  (Linux 5.65 MB, then 12.2 MB). A local 200-cycle trace on Linux llvmpipe
  plateaued from about cycle 25 (RSS 227.4 MB, then flat to cycle 200).
  Area, surface and cache counts return to baseline after every close in
  every run.
- **These are honest FAILs on a software GL.** The budgets are unchanged.
  The judged Windows M11 row is the CPU fallback, which passes.

The shell's windows now share one GL context and one `DirectContext`, so only
the first window compiles the programs. The figures above predate that. On
Linux llvmpipe, a local run after the change opens a warm window in 18.1 ms
(median) with no memory growth and passes every M11 budget
([DEVICE-RESULTS.md](DEVICE-RESULTS.md)); the Windows figures wait for a CI
run.

## Hands-on (PENDING)

CI proves the GPU path only on a software GL. These rows need real hardware.
For the figures, run `stavro-graphics-demo --device-check`
([DEVICE-RESULTS.md](DEVICE-RESULTS.md)):

| Row | Windows | Linux |
|---|---|---|
| GPU renderer starts on a real driver (`--smoke --renderer=gpu`, check the `gpu` object) | PASS, 2026-12-26 ([below](#real-gpu-run-2026-12-26)) | PENDING (X11 and Wayland) |
| Frame time, latency and memory on that GPU against `--renderer=cpu` | Measured 2026-12-26; M10 peak memory 196.36 MB on one build, over the judged 192 MB budget, so it fails (129.50 to 141.84 MiB on a later build). First launches with a cold driver shader cache fail it in 8 of 9 ([figures](DEVICE-RESULTS.md#first-launch-driver-shader-cache-cold-against-warm)) | PENDING |
| Interactive feel with vsync: fade, zoom easing, fling, the M5 slide | PENDING | PENDING |
| Resize, and a move between monitors with different scale factors (the surface follows; text stays sharp) | PENDING | PENDING |
| A machine with no usable GL falls back to the CPU and is usable | PENDING | PENDING |
| **Devon's PC (real GPU):** `stavro-graphics-demo.exe --shell-smoke <dir> --renderer=gpu`, then `--renderer=cpu`. Record the `gpu` object, frame p95 and p99, warm and cold create, and memory growth against the M11 budgets; then use Ctrl+N and Ctrl+W with several windows open | Figures measured 2026-12-26: every M11 row passed on both on build `800e8c6`; on `9f27c0e` GPU cold create **missed** 500 ms in 2 of 4 runs (14 later runs passed; cause not known). Ctrl+N and Ctrl+W by hand: PENDING | — |
| M11 shell on a real GPU: several windows open, resize, close, and the fallback when GL is missing | PENDING | PENDING (winit shell) |

## Real GPU run, 2026-12-26

NVIDIA RTX A2000 12GB, driver 597.21 (32.0.15.9721), Intel i9-14900, Windows 11 Pro 10.0.26300. The demo is the Windows x64 build of CI run 51795928331 (commit `800e8c6`). The full rows and how the card was confirmed are in [DEVICE-RESULTS.md](DEVICE-RESULTS.md#windows-desktop-pc-2026-12-26).

- `--smoke --renderer=gpu` passes, with `gpu` = Skia Ganesh GL, WGL, OpenGL, 0 samples, 8 stencil bits, vsync off, and 0 interactive readbacks. GPU against CPU: page flat difference 0 and no edge pixel off; board flat difference 1 and 0.025 % of edge pixels off; cached against direct 0.65 % (limit 1 %).
- Its `recovery` line has `"pass": true` and `"failed": []`: 5 new contexts, the CPU fallback at the start and after a loss, and every negative control caught. `--smoke --renderer=cpu` passes and prints no such line.
- M0 window smoke, GPU against CPU: draw median 0.72 against 3.19 ms, steady latency median 0.68 against 3.21 ms, resident memory 153.5 against 64.5 MB, 0 idle frames requested on both.
- In the shell's fallback without a GPU, the document window differs from its GPU picture by up to 2 levels in a flat area (llvmpipe: 1). That comparison is not judged; the judged one, against a fresh CPU area, is exact.

A second run used CI run 51965403102 (commit `9f27c0e`): the reset check reports `glGetGraphicsResetStatus`, the GPU smoke and M10 checks pass, and M11 cold create missed its budget in 2 of 4 runs ([figures](DEVICE-RESULTS.md#windows-desktop-pc-2026-12-26-second-build)). 28 further runs of both builds passed (231 to 347 ms), so the miss is open and unexplained ([figures](DEVICE-RESULTS.md#cold-create-28-more-runs)). A later run missed again (560.3 ms), with a warm driver shader cache and every step slow ([figures](DEVICE-RESULTS.md#first-launch-driver-shader-cache-cold-against-warm)).

## Known limits

- **A first launch on a real NVIDIA card usually fails the judged 192 MB.** With
  a cold driver shader cache the M10 process peaked at 184.84 to 198.09 MB (8 of
  9 launches over); once the cache is filled it peaks near 130 MB
  ([DEVICE-RESULTS.md](DEVICE-RESULTS.md#first-launch-driver-shader-cache-cold-against-warm)).
  Why, and what could lower it: [FIRST-LAUNCH-MEMORY.md](FIRST-LAUNCH-MEMORY.md).
- **No test resets a real driver.** A real reset is detected where the driver
  supports robustness
  ([above](#the-m11-shell-several-windows)). CI injects the reset statuses
  and simulates the loss. An idle window notices a reset at its next frame.
- **The M10 suite on the GPU misses its memory budgets on llvmpipe** (peak
  about 420 MB against 192, growth about 55 MB against 8). The driver keeps
  textures in the process's memory, and glibc's heap fragments when a lost
  context is replaced. The live heap does not grow, and the use levels off
  over repeated runs. Skia's GPU cache is limited to 96 MiB; smaller limits
  saved no process memory on an RTX A2000
  ([figures](DEVICE-RESULTS.md#gpu-cache-size-on-this-pc)). The budget was
  set for the CPU renderer, and GPU reports are judged at the same 192 MB
  (`peak_rss`), so such a run fails. Measurements:
  [DEVICE-RESULTS.md](DEVICE-RESULTS.md#where-the-memory-growth-comes-from).
- The whole window is redrawn each frame, on both renderers. Damage regions
  are M10 work.
- The `version` field is the platform string (for example `GLX 1.4` or
  `EGL 1.5`). It is not `GL_RENDERER`, so it does not name the driver. Reading
  that string would need a raw GL call.
- Windows on ARM and Linux on ARM are not built in CI.
