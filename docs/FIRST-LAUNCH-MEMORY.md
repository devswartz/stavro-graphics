# First launch: where the memory goes, and what could lower it

On the RTX A2000 (Windows, driver 597.21) a launch with a cold driver shader cache peaks at 184.84 to 198.09 MB and fails the judged 192 MB in 8 of 9 launches; later launches peak near 130 MB ([figures](DEVICE-RESULTS.md#first-launch-driver-shader-cache-cold-against-warm)). The aim is to use less memory. The limit, what it measures and when it is measured stay as they are.

This page has what was found out without that PC, the candidates, and the plan to measure them on it. **No candidate has been measured on the RTX A2000 yet, and the shipped behaviour is unchanged.** Each statement is marked **[measured]**, **[source]** (read in this repository, or in `skia-safe` 0.159.0 and the Skia it pins) or **[inferred]**.

## What happens at a first launch

**When programs are compiled**

- **[source]** Skia makes a GL program the first time a draw needs it, one at a time, on the drawing thread, and asks at once whether it linked. Making the context compiles nothing. Ganesh never asks the driver for parallel compiling.
- **[measured]** The M10 suite links **26 different programs** in its first context: 10 before the first present, 4 in the first frame, the other 12 by frame 800. After each context loss the needed ones are linked again: 82 links in four contexts, no new program among them. Counted from outside by wrapping the GL calls of the Linux CI build of `f0a91a4` on Mesa llvmpipe. Another driver may get a few other programs, because Skia adapts to its extensions.
- **[source]** Skia turns its shaders into GLSL on every launch, whether the driver's cache is warm or cold. **[inferred]** So that work does not explain the difference.

**What the driver's compiler costs**

The 26 programs, compiled in the same order by a small EGL program on another NVIDIA card (T1000, Linux, driver 615.71.09). Private memory of the process in MB, **[measured]**:

| Moment | Cold cache | Warm cache |
| --- | --- | --- |
| Context made | 9.7 | 9.7 |
| First clear | 21.9 | 9.8 |
| After program 1 | **60.3** | 9.9 |
| After program 26 | 62.4 | 11.6 |
| Context destroyed | 59.0 | 10.9 |
| The same 26 in a second context | 59.6 | not run |
| Display closed | 59.0 | not run |

- **[measured]** Cold costs about 50 MB of private memory more than warm, and 6 to 8 MB more of mapped files. It is one fixed cost: 38.4 MB arrive with the first program, each later one adds about 0.08 MB.
- **[measured]** Destroying the context gives back 3.4 MB. A second context does not pay again.
- **[measured]** Nothing that a program may ask of the driver changed it: `glReleaseShaderCompiler`, `glMaxShaderCompilerThreadsKHR(0)`, both together, `__GL_THREADED_OPTIMIZATIONS=0`, or another order of programs. Limiting the C library's heap saved at most 0.5 MB.
- **[inferred]** The 48 MB outside any module and the 6 MB of driver DLLs on the RTX A2000 are the same thing: the driver starting its compiler. The sizes agree, but the card, system and driver differ. The probe below tests it there.

**A difference that matters.** The reports from the RTX A2000 show cold launches that peak at 195 to 198 MB and end at 176 to 177, while warm ones fall only about 2.5 MB. In the one report looked at closely, the peak is the sample at the end of run 1, just before the suite first loses its context, and runs 2 and 3 end near 179. **[inferred]** So on Windows about 20 MB of the extra may go with the first context, or with time. On Linux it did not.

**Skia's settings**

The library makes its context with Skia's default options and a resource cache of 96 MiB **[source]**.

| Setting | Can we use it? | Would it help? |
| --- | --- | --- |
| `reduced_shader_variations` | Yes, a public field | Fewer programs; small if the cost is fixed |
| `disable_tessellation_path_renderer`, `disable_coverage_counting_paths`, `internal_multisample_count` | Yes | The same |
| `runtime_program_cache_size` (256), `glyph_cache_texture_maximum_bytes` | Yes | Only after 256 programs; a texture on the card |
| `shader_cache_strategy` | Yes, but it only acts on a persistent cache | No |
| `persistent_cache` | **No:** a private raw pointer in `skia-safe`, so it needs new unsafe code | It avoids compiling only when already filled |
| `executor`, `shader_error_handler` | **No**, the same | No |
| `DirectContext::precompile_shader` | Exists, but takes data that only a persistent cache yields | No |
| Threads of the driver's compiler | Not in Skia; a GL extension, so new unsafe code | No effect on Linux |

All **[source]**, except the last column, which is **[inferred]** apart from the last row (**[measured]** on Linux).

## Candidates, most promising first

At least 6.1 MB must go, and 9.1 with the margin of the rule below.

| | Candidate | Expected on the peak | Risk | What would show it |
| --- | --- | --- | --- | --- |
| 1 | **`renew`**: draw a short tour of the kinds of drawing early, then replace the GL context before the real work | Up to -20 MB if the first context holds it; -3 MB or less if Windows is like Linux | Pictures: none expected. Cold create: the tour and a second context, to be timed; could move to the first idle moment | Peak against `stock`; the reading after "GL context destroyed" |
| 2 | **`early`**: the same tour, same context | Only what the compiler uses briefly while the process is large; at most 4 MB on Linux | Cold create, as above | Peak against `stock` |
| 3 | **Bundled fonts without a copy**: `FontBook` copies 4.5 MB of fonts that are already in the program; `Data::new_with_owner` can point at them instead **[source]** | Up to -4.5 MB, on every launch | None expected in pictures or speed. A private change, no new API | The reading after "fonts" (an upper bound), then a build with it |
| 4 | **`reduced`** and **`paths`**: 20 and 22 programs instead of 26, 16 together **[measured, llvmpipe]** | Under -1 MB at 0.08 MB per program | **They change the picture** (below), so they fail condition 5 as they are | Peak, `compare`, frame p95 |
| 5 | **Smaller program file**: about 11 MB of it is paged in at a first launch | A few MB; not worked out | Build settings only | The module snapshot of the earlier runs |
| 6 | **Shader cache on disk**, ours or shipped | None at a true first launch, unless shipped for each card and driver version | A behaviour change, new unsafe code, stale files | Not built: **needs the owner's decision** |
| 7 | Fewer compiler threads, releasing the compiler | None (Linux) | New unsafe code | The Linux probe already speaks against it |
| 8 | Another process that fills the cache first | The window's process would pass | It moves the memory instead of saving it, close to going round the limit | Not recommended |
| 9 | Another graphics API (Direct3D 12, ANGLE) | Not known; it has a compiler of its own | A large change of renderer | Only if the rest fails |

**What the options do on Linux** (CI build of `2a9c750`, Mesa llvmpipe, one run each, **[measured]**; its memory says nothing about NVIDIA's driver):

| Option | Different programs | Links, contexts | Colour values that differ from `stock`, of 28.3 million | Largest difference |
| --- | --- | --- | --- | --- |
| `stock`, `default`, `early` | 26 | 93 in 4 | 0 | 0 |
| `renew` | 26 | 114 in 5 | 0 | 0 |
| `reduced` | 20 | 75 in 4 | 18,342 | 33 of 255 |
| `paths` | 22 | 78 in 4 | 129,963 | 107 of 255 |
| `renew+reduced+paths` | 16 | 74 in 5 | 148,059 | 107 of 255 |

That `default` equals `stock` is the control for the method. The links include the tour for the captures, which the demo's 82 do not. The tour of `early` and `renew` took 1.4 s before the first frame here, drawn on the CPU with no shader cache. A real card is faster, how much is not known; **condition 4 of the rule (70 ms) is the one they are most likely to fail**, and then a shorter tour or a later moment is the next step.

**The null case.** If the probe shows one fixed step at the first program that neither a new context nor time gives back, the memory is the driver's. Then nothing on our side but using less ourselves (3 and 5) can help, and those two reach perhaps 5 to 8 MB. That is close to the 6.1 needed and may not hold in every launch.

## What was built

`demo/examples/first_launch.rs`, a report. The demo and the libraries are unchanged.

- `suite OPTIONS OUT.json [CAPTURES]` runs the judged M10 suite with its own budgets. `stock` is the library's own Skia context; `default`, `early`, `renew`, `reduced` and `paths` can be joined with `+`. `default` replaces the Skia context by an equal one, so it checks the method.
- Memory is read at each step of the start (fonts, window and GL context, Skia context, tour, context destroyed, new context), after every present, and round each context loss. The report lists the peak with its moment, and every present at which memory moved by 1 MB or more. On Windows it also gives the committed private memory.
- `probe COUNT OUT.json` compiles programs no cache has seen, one by one, then waits, renews the context, compiles as many again, and last repeats the first ones. This separates the fixed cost from the cost per program, and memory freed by the context from memory freed by time.
- `compare A B` counts the colour values that differ between the frames of two options.
- The files in the driver's cache folder are counted before and after, as evidence of a cold or warm launch.
- **There is no count of compiled programs inside the report.** Skia has no public counter for it, and reading it from GL needs new unsafe code. The count above came from outside, on Linux.

Every option but `stock` loads the GL functions again. On Windows Skia does this itself, from the system's own `opengl32.dll`, so CI, which uses Mesa's, cannot run them there. On Linux Skia's build has no such loader and the example uses glutin's, as the library does. **Nobody has run this example on Windows yet.** CI runs `stock`, a combination of all options, the comparison and the probe on Linux.

`scripts/first-launch.py` runs the plan and applies the rule. Its self-test has a negative control for each condition. It was also run for 3 minutes on Linux with real programs. Mesa's cache ignores the file name, so no copy of the example was cold after the first program: the runner left those launches out, and `decide` refused to decide.

## Plan for the RTX A2000

**Before any quiet period:** in PowerShell, in a checkout of this branch on the PC. The control build is the ordinary demo from the same commit.

```powershell
cargo build --release --locked -p stavro-graphics-demo --bin stavro-graphics-demo --example first_launch
$x = "target\release"
python -I scripts\first-launch.py self-test
& "$x\examples\first_launch.exe" suite default trial.json   # must end with a peak, not with an error
```

If the trial fails, stop and mend the example first. That launch is not used.

**Each quiet period** is at most 6 minutes. The runner stops by itself after 5.5 (a launch that hangs is ended by 5.75), and the same command goes on where it stopped. Do not build, copy or browse during one.

```powershell
# Screening: two periods expected
python -I scripts\first-launch.py run results --demo "$x\stavro-graphics-demo.exe" --example "$x\examples\first_launch.exe" --stage screen --arms early,renew
python -I scripts\first-launch.py show results

# Deciding: name the candidates that are left; three or four periods expected for two of them
python -I scripts\first-launch.py run results --demo "$x\stavro-graphics-demo.exe" --example "$x\examples\first_launch.exe" --stage confirm --arms renew,early
python -I scripts\first-launch.py decide results
```

| | Screening | Deciding |
| --- | --- | --- |
| Controls | `demo` (control build), `stock`, `default` | the same |
| Candidates | `early`, `renew` | those kept |
| Launches | 3 cold and 3 warm each, and 2 probes: 32 | 8 cold and 8 warm each: 80 with two candidates |
| Expected time | about 6.5 minutes | about 16 minutes with two candidates |

- **`reduced` and `paths` are left out** because they already fail condition 5 and can save little. Without `--arms` the screening runs them too: 50 launches, about 10 minutes.
- **Times** assume 12 s a launch: the suite's own 9.7 s in a Linux CI-build run, plus starting. They are not measured on this PC. If a launch takes longer, more periods are needed, not longer ones.
- **Cold:** each launch gets a copy of the program under a new random name. The runner lists NVIDIA's `GLCache` folder before and after: a cold launch must add files. The same copy then starts again: a warm launch must add none. A launch that breaks this is listed and left out, and its pair runs again after all the others, at most twice more. What it measured plays no part in that; a launch that crashed or failed a check is never run again. The cache is never cleared and no driver setting is changed; each cold launch leaves its small files there.
- **Order:** every arm once in each round; each round starts one arm further on and every second round runs backwards.
- **Kept for the record:** `results\launches.jsonl` with every report, the CPU use during each launch, how many cache files grew, the highest working set as Windows itself counted it, and `frames.json`.

**Reading the probes, before deciding:**

- One step of 30 MB or more at the first program, under 0.5 MB for each later one: a fixed cost, as on Linux.
- A drop at "GL context destroyed": the context held it. A drop at "3 s after the programs": time gives it back, and `renew` has no merit of its own.
- No step at the first program: the inference above is wrong. Look at the present where the `stock` trace jumps.

**Who goes on to the deciding stage:** the candidates whose median cold peak in the screening is more than 3 MB below that of `stock`. If there are none, stop: that is the null case.

## Decision rule

Fixed on 2026-12-26, before any of these launches, and written into `scripts/first-launch.py`. An independent reading that night, still before any launch, made two corrections. Condition 2 now covers the whole launch: the suite samples memory every 10 frames and only while it runs, so a peak in the tour of `early` or `renew` would have been missed. And a pair in the wrong cache state is run again, because one such launch would otherwise have made a decision impossible. The limits are the same. Only the deciding stage counts; the screening launches are not used again.

**First the controls.** There is no decision unless all of this holds:

- `demo`, `stock` and `default` each have at least 8 good cold and 8 good warm launches;
- the demo fails `peak_rss` in at least 5 of 8 cold launches, so the problem did occur;
- the median cold peaks of `stock` and `demo`, and of `default` and `stock`, are within 3 MB.

**A candidate is adopted only if all of this holds:**

1. All its cold and warm launches, at least 8 of each, pass every judged check of the suite.
2. No peak is over **189 MB**: the 192 limit less 3 MB, the spread of the full-size cold peaks so far (195.38 to 198.09). This looks at the whole launch, the tour included, not only at the suite's own figure.
3. Its median frame p95, cold and warm, is no more than 10 % or 0.5 ms (the larger) above that of `stock`.
4. It adds at most **70 ms** before the first frame in every cold launch. That is the 500 ms budget for a cold create less the slowest cold-cache one, 429.7.
5. No colour value of its frames differs from `stock` by more than 2 of 255.

One that saves more than 3 MB but fails a condition is reported as "helps, not enough" with the condition. If only the 70 ms stop it, a shorter tour, or one at the first idle moment, is the next thing to build and measure; it is not adopted on these figures. If none is adopted, candidate 3 comes next, in a build of its own under the same rule. If that fails too, report the null case to the owner. The limit is not raised.

Adopting a candidate means a change in the library, which must pass CI and a new measurement of the ordinary demo.
