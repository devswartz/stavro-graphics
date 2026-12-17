# M11 budgets

Written and committed **before any M11 measuring code exists**. These numbers
are the pass/fail line for M11 (native application integration: an embeddable
drawing area in GTK4, Windows, macOS AppKit and the web). They are never
loosened after a measurement: a target that misses one is reported as a
**fail** with its cause and the work needed, and a later revision of this file
may only tighten a budget or add a new row. Results quote the commit of this
file they were judged against.

## What is measured

The unit is one **drawing area**: the demo's embeddable chart view
(`DrawingArea` in the demo crate), created inside a native host window or
page, shown, used and disposed while the host keeps running. The shared core
check (`--integration-check`) drives the same area headless on a controlled
clock with Skia's CPU raster; each host repeats the lifecycle rows with its
own widget, surface and presentation.

| Quantity | Definition |
| --- | --- |
| **Create → first frame** | Wall time from the host asking for a new area (fonts already loaded by the process) to the first frame of that area presented: area construction, surface allocation, cache refresh, `render`, and presentation (headless check: the pixels read back, no present). |
| **Dispose** | Wall time from the host asking to remove an area to the call returning with the area's surfaces, offscreens and caches released. |
| **Live resources** | Process-wide counts of live areas, raster surfaces and offscreen surfaces (and cache entries and bytes held by areas), read through the core's `live()` call (and the host's own widget or layer count where it has one). |
| **Growth** | Process memory at the end of the loop minus at the end of the warm-up: RSS on Windows and Linux (`memory-stats`), physical footprint on macOS (departure 13 of M10), the wasm heap on the web. |
| **Frame time, input latency** | As defined in [M10-BUDGETS.md](M10-BUDGETS.md), measured on an area embedded in a host window. |
| **Idle** | Frames the area requests in the 2 s after it has come to rest. |

### The create/dispose loop

**5 warm-up cycles, then 50 measured cycles.** Each cycle creates an area,
presents its first frame, delivers one click and one key (so input, caches
and an offscreen are exercised), renders the reply, and disposes the area.
Live resources are read after **every** dispose; memory is sampled after the
warm-up and after the last cycle.

## Reference hardware

The hosted GitHub runners the CI already uses (see M10): `windows-2025`,
`ubuntu-24.04` (GTK4 under Xvfb; the headless core check needs no display),
`macos-15`, and headless Chromium on `ubuntu-24.04` for web GL (SwiftShader)
and web CPU (`?renderer=cpu`). Hands-on rows on Devon's devices are
**pending** with the same budgets as the nearest CI target.

## Budgets

### Lifecycle time (ms)

Cold is the first create of the process (first use of the fonts and the
images); warm is over the 50 measured cycles.

| Target | Create → first frame, cold | Create → first frame, warm (median / p95) | Dispose (median / p95) |
| --- | --- | --- | --- |
| Windows | ≤ 500 | ≤ 150 / ≤ 250 | ≤ 20 / ≤ 50 |
| Linux (GTK4 and headless core) | ≤ 500 | ≤ 150 / ≤ 250 | ≤ 20 / ≤ 50 |
| macOS (AppKit through the FFI) | ≤ 600 | ≤ 200 / ≤ 300 | ≤ 20 / ≤ 50 |
| Web GL | ≤ 1000 | ≤ 300 / ≤ 500 | ≤ 50 / ≤ 100 |
| Web CPU | ≤ 1000 | ≤ 400 / ≤ 600 | ≤ 50 / ≤ 100 |

The max over the loop is reported but not budgeted.

### Live resources after dispose (every target)

After **every** dispose of the loop, and after the loop: **exactly 0** areas,
raster surfaces and offscreen surfaces beyond the baseline read before the
first create, and **0** cache entries and **0** cache bytes held by areas. A
host that keeps its own count (GTK widgets, AppKit views or layers, DOM
canvases, GL contexts or textures) is judged the same way: back to its
baseline after each dispose. A missing reading **fails**.

### Memory growth (every target)

Over the 50 measured cycles: **≤ 8 MB** (end of the loop minus end of the
warm-up), on RSS (Windows, Linux), physical footprint (macOS, with the M10
Core Animation leak guard) or the wasm heap (web).

### Frame time and input latency

An embedded area is judged against the **M10 per-target budgets unchanged**
(never looser): frame median / p95 / p99 ≤ 25 / 50 / 100 ms on Windows and
Linux, ≤ 33 / 66 / 120 on macOS, ≤ 16 / 50 / 100 on web GL, ≤ 120 / 200 / 300
on web CPU; input latency first / steady ≤ 100 / 33 ms on Windows and Linux,
≤ 120 / 50 on macOS, ≤ 150 / 33 on web GL, ≤ 300 / 150 on web CPU.

### Idle (every target)

**0** frames requested by the area in the 2 s after it has come to rest, with
the host's menus, toolbar and accessibility tree attached.

## Correctness (every target, pass/fail)

These have no number but are judged in the same report:

- **Embedding parity**: the area's draw ops for the M0 chart are identical to
  the M0 chart path at 100 % and 125 % zoom and device scales 1, 1.25 and 2.
- **Commands**: every catalog command runs; a command and its shortcut give
  identical state and identical draw ops.
- **Focus routing**: the documented table holds (accelerators go to the host
  menu unless the focused text card takes them; focus loss cancels captures).
- **Accessibility**: the area's tree has the documented roles, labels,
  actions and bounds, and bounds follow zoom, pan and rewrap.
- **Display change**: a scale change or resize and back gives ops identical to
  a fresh area.
- **Earlier milestones**: every earlier `--*-check` still passes; M0 parity
  max 0; reference ops byte-identical.
