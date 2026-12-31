# First launch: where the memory goes, and what could lower it

On the RTX A2000 (Windows, driver 597.21) a launch with a cold driver shader cache peaks at 184.84 to 198.09 MB and fails the judged 192 MB in 8 of 9 launches; later launches peak near 130 MB ([figures](DEVICE-RESULTS.md#first-launch-driver-shader-cache-cold-against-warm)). The aim is to use less memory. The limit, what it measures and when it is measured stay as they are.

This page has the [results on that PC](#results-on-the-rtx-a2000-2026-12-27), what was found out without it before, the candidates, and the plan as it was carried out. **`early` and `renew` were measured there and do not lower the peak enough. A demo without duplicated assets and without a copy of its fonts peaks 11 MB lower ([results](#results-of-the-first-comparison-2026-12-27)): a cold launch then passes the judged 192 MB, but not the stricter aim of 189 MB for the whole process. Built for size as well it peaks at up to 182.84 MB as Windows counts it, in 9 of 9 cold launches, and meets that too ([results](#results-of-the-third-comparison-2026-12-27)).** Each statement is marked **[measured]**, **[source]** (read in this repository, or in `skia-safe` 0.159.0 and the Skia it pins) or **[inferred]**.

## Results on the RTX A2000, 2026-12-27

**The null case: no candidate goes on, and nothing changes in the demo or the libraries.** Neither `early` nor `renew` has a median cold peak more than 3 MB below that of `stock`, so there was no deciding stage. Release build of `8f8c244`, 32 launches in two quiet periods; [every launch, with the ones left out](DEVICE-RESULTS.md#first-launch-options-compared). MB, medians of three, **[measured]**:

| Option | Cold peak | Against `stock` | Warm peak | Added before the first frame, cold / warm | Goes on? |
| --- | --- | --- | --- | --- | --- |
| `demo` (control) | 196.07 | +6.21 | 130.29 | - | |
| `stock` (control) | 189.86 | | 128.88 | 0 | |
| `default` (control) | 188.89 | -0.97 | 129.36 | 0 | |
| `early` | 190.48 | +0.62 | 130.90 | 304 / 168 ms | **No** |
| `renew` | 189.50 | -0.36 | 130.15 | 324 / 215 ms | **No** |

Both would also fail two conditions of the decision rule: the 70 ms before the first frame, and 189 MB for the whole launch (at least 192.16). In the frames compared, no colour value differs from `stock`.

**The probe: a fixed cost of the driver, in two parts.** Three cold runs, alike within 0.4 MB (one of them left out of the count), **[measured]**:

| Moment | Resident MB |
| --- | --- |
| Skia context made | 64 |
| 3 s later, nothing drawn | 75.5 |
| After 20 programs no cache has seen | 135.8 |
| 3 s later | 135.8 |
| GL context destroyed | 115 |
| New context | 117.2 |
| After 20 more unseen programs | 136.7 |
| That context destroyed, a third one made | 117.5 |
| After programs seen before | 118.2 |

- **[measured]** About 59.5 MB arrive with the first program and about 0.04 MB with each later one. Waiting gives nothing back.
- **[measured]** Destroying the context gives back 21 MB, unlike on Linux (3.4). The next context pays about 19 MB again as soon as it compiles something new, and only about 0.6 MB if every program is in the cache.
- **[inferred]** So about 40 MB belong to the process once the compiler has started, and about 20 MB to each context that compiles anything new.

**Why `renew` saves nothing.** **[measured]** In the first of its launches the tour ended at 156.1 MB and destroying the context brought 134.1, but the suite then rose by about 19 MB between presents 215 and 219. The other two did the same. **[inferred]** The tour does not cover every program of the suite, so the first new one in the second context pays the 20 MB again. A tour that covers them all might keep the later peak near the 175 MB of runs 2 and 3. That was not tested, and at over 300 ms it would have to run at an idle moment.

**The controls would have stopped a decision.** **[measured]** The demo peaks 6.2 MB higher than `stock` when cold (1.4 warm), and the rule allows 3. The judged suite is the same, but the demo's program file is 41.3 MiB and the example's 21.5. **[inferred]** The difference is the larger file being paged in. So `stock` passes 192 (189.50 to 189.94) while the demo fails it in 3 of 3 cold launches (195.01 to 196.71). A next comparison should build its options into the demo itself.

**What candidates 3 and 5 could save: an estimate, nothing was built or measured.**

| Candidate | Estimated saving | Demo's cold peak then |
| --- | --- | --- |
| Bundled fonts without a copy | up to 4.5 MB (the bytes copied; the reading after "fonts" is 10.6 resident, 5.0 private) | 190.5 to 192.2: not reliably under 192, not under 189 |
| Program file as small as the example's | up to about 6 MB, if its size is the cause | 189 to 190.5: under 192, not under 189 |
| Both, if they add up | up to about 10.7 MB | 184 to 186: under 189 |

So the two belong together, in a build of their own, under the same rule.

## Cold launches again, 2026-12-31

On the same PC, with the limit and the method unchanged, cold launches are again over 192 MB:

- **Not from newer code. [measured]** `485057f` and `f273c7b1`, measured the same day, have medians of 192.20 and 192.11. The highest peak was 192.76 MiB, in a run with the display off, and 192.50 with it on; the limit is 192.
- **The first start of a new program file costs extra. [measured]** About 0.5 s after the start the first 16 MiB of the program file become resident, while the demo uses no CPU time, so something outside the process does it. When the same copy was started once with the CPU renderer first, the cold GPU launch peaked at 180.80 (180.67 to 181.03), under the limit in 6 of 6.
- **The likely cause is an antivirus scan of the new file. [inferred]** This is not proven. Why the launches measured on 27 and 28 December read lower is not known.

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
- **[inferred]** The 48 MB outside any module and the 6 MB of driver DLLs on the RTX A2000 are the same thing: the driver starting its compiler. The sizes agree, but the card, system and driver differ. The probe has since shown a fixed step there too ([results](#results-on-the-rtx-a2000-2026-12-27)).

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

Written before the measurement on the RTX A2000, and kept as it was. **1 and 2 have been measured there since and do not help; 3 and 5 are next.**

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

Every option but `stock` loads the GL functions again. On Windows Skia does this itself, from the system's own `opengl32.dll`, so CI, which uses Mesa's, cannot run them there. On Linux Skia's build has no such loader and the example uses glutin's, as the library does. The first runs on Windows never ended: the suite finished, but the example dropped its GL context before its own Skia context, and NVIDIA's driver then kept one core busy. It now drops them the other way round, as the library does; this was mended before the screening. CI runs `stock`, a combination of all options, the comparison and the probe on Linux.

`scripts/first-launch.py` runs the plan and applies the rule. Its self-test has a negative control for each condition. It was also run for 3 minutes on Linux with real programs. Mesa's cache ignores the file name, so no copy of the example was cold after the first program: the runner left those launches out, and `decide` refused to decide.

## Plan for the RTX A2000

The screening was done on 2026-12-27 and ended in the null case, so the deciding stage was not run.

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
- **Times** assume 12 s a launch: the suite's own 9.7 s in a Linux CI-build run, plus starting. They were not measured on this PC beforehand; there a launch took about 5 s and a probe about 10. If a launch takes longer, more periods are needed, not longer ones.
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

## A smaller demo: plan and decision rule

Fixed on 2026-12-27, before any changed build of the demo was launched on that PC, and written into `scripts/first-launch.py` (`judge_builds`). It follows the rule above and is stricter in three places: the whole launch is what Windows counted, frames must be identical, and 9 launches are needed instead of 8. Only the baseline had been looked at, for its resident pages.

**Four builds of the demo itself**, with the same tools and build settings:

| Build | What it is |
| --- | --- |
| `base` | `fa5aecb` |
| `fonts` | `base`, and the bundled fonts are read where they lie, without a copy |
| `exe` | `base`, and each large asset is in the program once, and Bravura's metadata is not parsed for six known numbers |
| `both` | all of it |

**Launches.** 9 rounds; in each round every build once cold and then warm, in the order of `schedule`. A launch in the wrong cache state is left out and its pair run again, as before. What a launch measured plays no part in that. If another team's work ran during the hold, the whole round is left out by its start times and the process log, and run again. All in one quiet period if possible.

**The figure** is the highest working set of the whole process as Windows counted it, which no sample can miss. It has been about 6 MB above the suite's own `peak_rss`, so this is the stricter reading. The judged `peak_rss` and its 192 MB stay as they are and are reported too.

**First the control.** No decision unless each build has at least 9 good cold and 9 good warm launches, and `base` fails `peak_rss` in at least 5 of 8 cold launches (6 of 9).

**A change (`fonts`, `exe`) is kept only if all of this holds against `base`:**

1. Its median cold peak is lower by more than 3 MB, and by more than the spread between launches: the larger of the two builds' quartile ranges.
2. No judged check fails in a larger share of its launches, cold or warm.
3. Its median frame p95, cold and warm, is no more than 10 % or 0.5 ms (the larger) above.
4. Its frames are identical: no colour value differs. Each build's own `first_launch` example draws them.

**The problem is called solved only if** the build with what is kept also meets 2 to 4, passes every judged check in every launch, and has **no launch over 189 MB**, cold or warm. A change that is not kept is taken out again. If nothing is kept or the peak stays above, that is the result.

**Other build settings are not part of the decision.** Two more builds of `both` run 3 cold and 3 warm launches each after the four, for the record: `lto` (fat LTO, one codegen unit) and `small` (`opt-level = "s"`). The baseline showed that the first 16 MB of the program are resident on a cold launch whatever they contain, so less code is expected to save little **[inferred]**. Neither is adopted on these figures.

### Results of the first comparison, 2026-12-27

**Both changes are kept. The problem is not solved.** One quiet period, 72 deciding launches, none left out; [every launch](DEVICE-RESULTS.md#first-launch-a-smaller-demo). Median cold peaks, **[measured]**:

| Build | As Windows counts it (the rule) | Against `base` | Highest | As the suite judges it | Highest | By the rule |
| --- | --- | --- | --- | --- | --- | --- |
| `base` | 203.54 | | 203.82 | 197.51 | 197.80 | |
| `fonts` | 194.41 | -9.13 | 195.22 | 188.39 | 189.20 | **Kept** |
| `exe` | 197.75 | -5.79 | 199.65 | 191.73 | 193.64 | **Kept** |
| `both` | 192.54 | -11.00 | 193.05 | 186.52 | 187.04 | **Over 189: not solved** |

Two figures, two answers, and both stand:

- **The rule's figure misses the aim.** It was fixed beforehand as what Windows counted, 189 MB for every launch. `both` has cold launches up to 193.05.
- **The judged check passes.** `peak_rss` was at most 187.04 against 192 in 9 of 9 cold launches; `base` failed it in 9 of 9.

**Why the two differ by 6 MB.** **[measured]** The difference is 6.01 to 6.03 MB in every deciding cold launch. **[source]** The suite reads the memory every 10 frames and at the end of each run. Right after the last reading of run 1 it takes a screenshot to compare the picture after a context loss, 1024 × 768 × 4 bytes = 3 MB. **[inferred]** The 6 MB are that picture and the driver's copy of it. An ordinary launch takes no screenshot. So the check misses a real peak of the process: [KNOWN-GAPS.md](KNOWN-GAPS.md) has the gap. (Later on 2026-12-27 the suite got a second check for it, `peak_rss_os`, which judges Windows' own figure at the same 192 MB. None of the launches here had it.)

**What was in the program file.** `base` is 41.3 MiB, **[measured]** in the file:

| Part | MiB |
| --- | --- |
| Bravura's metadata (JSON), 14 copies of 1.20 | 16.8 |
| Code | 12.75 |
| Bundled fonts | 4.4 |
| Skia's Unicode data | 3.14 |

- **Why 14 copies:** a `pub const` that holds `include_str!` is written into every codegen unit that uses it. The constants now point to one private `static`; names and types are the same. The test `embedded_once` counts the copies.
- **The fonts** were in the file and again on the heap, because Skia was given a copy. It now reads them where they lie (`Data::new_with_owner`, safe).
- **The metadata** was parsed for six numbers. They are constants now, and a test compares them with the metadata.
- **Resident at the peak of `base`**, page snapshots of two cold and two warm launches: 23.94 MB of the program cold, 13.03 warm. Of the metadata, 5.5 MB in 5 copies were resident when cold, though the demo needs one at most. The other large parts are the driver: `nvoglv64` 9.56 and `nvgpucomp64` 8.38, and 132 MB of private memory, 83 when warm.

**The build settings** (at that time `Cargo.toml` had no profile section, and CI and the Windows, Linux and macOS downloads were all built with Cargo's default `release`; since the second comparison the demo has [a profile of its own](#results-of-the-second-comparison-2026-12-27), `[profile.demo]`):

| Setting | Build time here | File, MB | Code, MiB |
| --- | --- | --- | --- |
| as it is | 29 s | 26.70 | 12.75 |
| one codegen unit | 91 s | 26.21 | 12.44 |
| `opt-level = "s"` | 65 s | 25.65 | 11.73 |
| fat LTO, one codegen unit | 144 s | 26.08 | 12.51 |
| both of these | 127 s | 24.77 | 11.35 |

The dependencies were partly built already; a whole build of `base` took 1 min 46 s. `strip` does nothing here, as the Windows file carries no symbols, and no large unused dependency feature was found. Of these, `lto` and `small` ran three cold launches each for the record and were about 11 MB lower. That was not expected, so a second comparison follows.

### The build settings: a second comparison

Written on 2026-12-27 after the four builds had been compared and before any launch of this comparison. Of the four, `fonts` and `exe` are kept, and `both` misses the 189 MB: its highest cold peak is 193.05 as Windows counts it (187.04 as the suite judges it). The two builds for the record were about 11 MB lower. That decides nothing: 3 launches each, run after the others instead of among them, and no known cause. Such a step could also come from the order or the state of the PC. This comparison is to tell, and it uses none of those launches.

**What runs.** `first-launch.py run` with the stage `settings`, in one quiet period: 9 rounds of `both`, `small` (`opt-level = "s"`) and `lto` (fat LTO, one codegen unit), each once cold and then warm, in rotated order. `base` runs a cold and warm pair at the start, in the middle and at the end, to show whether the PC itself has changed. The three builds have the same source and differ in the settings only. What is left out and run again follows the rule for the four builds.

**The figure** is again the highest working set as Windows counted it. The judged `peak_rss` and its 192 MB are reported beside it.

**No decision unless**

- each of the three has 9 good cold and 9 good warm launches;
- `both` goes over 189 MB in at least 5 of 8 cold launches (6 of 9), so there is something to solve;
- all three cold launches of `base` peak within 3 MB of 203.54, their median in the first comparison.

**A setting passes only if all of this holds against `both`:**

1. Its cold peak is lower by more than 3 MB **in every single round**, and its median by more than the larger quartile range.
2. No launch, cold or warm, is over **189 MB**, and every judged check passes in every launch.
3. Its median frame p95, cold and warm, is no more than 10 % or 0.5 ms (the larger) above.
4. Its frames are identical.

**What then happens**

| Outcome | What is done |
| --- | --- |
| Both pass | `small` is adopted, because it takes less time to build (65 s against 144 s on this PC; 29 s without a setting; the dependencies were partly built already) |
| One passes | That one is adopted |
| None passes, or no decision | Nothing is adopted. `fonts` and `exe` stay, the result is recorded as the final null case, and there is no further comparison |

**Speed.** This comparison sees only the GPU window. Smaller code may be slower on the CPU, so adopting also needs CI to pass with the setting: the existing M10 and M11 suites on Windows, Linux and macOS, with their frame, cold create and memory budgets as they are. If one fails because of the setting, it is not adopted. The build time in CI before and after is reported.

**Scope.** The setting would go into a Cargo profile of its own, used for the demo only. The web build, the Apple framework, the GTK host and the published crates keep the ordinary `release` profile. A profile of this workspace never reaches those who use the crates.

If time is left in the quiet period, page snapshots of `both` and of a setting are taken to look for the cause. They decide nothing.

### Results of the second comparison, 2026-12-27

**This comparison was disturbed under the letter of its rule, so it does not decide; [the third one](#results-of-the-third-comparison-2026-12-27) does, and agrees.** The rule leaves out every round during which another team's work ran and names no smallest size. Short steps of another project, seconds each and too small for the process log to show for certain, ran during rounds 1, 3, 5, 7 and 8, and one look at the state of a lock every 15 s during all of them. [Which launches](DEVICE-RESULTS.md#first-launch-the-demos-build-settings). The figures were known when this was noticed. They stay here in full, and "passes" below means: had all rounds counted.

Both settings would have passed. 60 launches were counted, and one round of 8 was left out and repeated; [every launch](DEVICE-RESULTS.md#first-launch-the-demos-build-settings). **[measured]**:

| Build | Cold peak, median / highest, as Windows counts it | As the suite judges it | Saved in every round | By the rule |
| --- | --- | --- | --- | --- |
| `both` | 191.73 / 193.18 | 185.71 / 187.17 | | over 189 in 9 of 9 |
| `small` | 181.91 / **182.68** | 175.84 / 176.61 | 8.84 to 11.32 | Passes |
| `lto` | 180.93 / **182.16** | 174.86 / 176.10 | 8.53 to 13.46 | Passes, but takes longer to build |

- **The controls held.** The three cold launches of `base` peaked at 201.64 to 201.94, within 3 MB of 203.54. So neither the order nor the state of the PC explains the lower peak.
- **The aim is met on the stricter figure:** 189 MB for the whole process, with 6 MB to spare. From `base` to `small` a cold launch peaks 20 MB lower. The judged 192 MB is met too.
- **Warm launches** gain nothing from the setting: 126.17 against 126.12.
- **The cause is not known.** **[measured]** The program file is 1.0 MB smaller, far less than what is saved, and only cold launches gain. The page snapshots meant to show it failed to start. The figures hold for this PC and this driver; another build could lose the effect, so the peak has to be measured again when the demo changes a lot.
- **What changed:** `[profile.demo]` in `Cargo.toml`, used by the three scripts for the desktop demo on Windows, Linux and macOS, and so for the downloads. A plain `cargo build --release` still gives the faster-compiled `both`.
- **`lto` is the tested fallback** ([the third comparison](#results-of-the-third-comparison-2026-12-27) confirms both), for the case that a speed budget fails in CI with `small`. Here it peaked at 182.16 MB at most, as Windows counts it, saved 11.05 MB (median of the rounds) against `both`, drew the same pixels and showed no loss of speed here. It took 144 s to build against 65 s. To switch, replace `opt-level = "s"` in `[profile.demo]` with `lto = "fat"` and `codegen-units = 1`, and have CI judge it again.
- **Speed on this PC's GPU**, from the same launches and not part of the rule **[measured]**: frame p95 with `small` is 5.57 ms cold against 5.45 for `both`, and 5.34 against 5.35 warm. Opening the 100-page document takes 9 to 11 % longer, 1.3 ms warm and 2.5 ms cold. **The time from launch to the first frame was not recorded**, so nothing is known about it.

### The build settings once more, undisturbed

Written on 2026-12-27, after the second comparison and before any launch of this one. It decides, whichever way it goes, and no launch made before counts.

**The same as in the second comparison:** the figure (the highest working set as Windows counts it), 189 MB in every launch, more than 3 MB saved in every round, all other conditions, the rotation, and the program files. SHA-256 of these: `base` `d6c956087dab`, `both` `90a32f1dc681`, `small` `9523ee31361e`, `lto` `15480e49a4b5` (first 12 digits). As the files are the same, their frames are not compared again; the result from the second comparison (identical) stands. The stage is called `repeat`.

**What is new: a limit for other programs.** During the hold nobody runs commands: no other project, and we ourselves only the one command that measures. What runs all the same is judged by this limit. For each launch, the runner looks four times a second at every program of every account and adds up the processor time it used while the launch ran. A launch is disturbed if

| During the launch | Limit | Why |
| --- | --- | --- |
| Any one other program, on average | more than 0.5 of a core | A program that works without a break uses a whole core; one that only waits, or a command of a second or two, stays below |
| All other programs together, on average | more than 2 of the 32 cores | The demo and the driver's compiler use several threads and must always find free cores |
| `cargo`, `rustc`, `link`, `cl`, `msbuild`, `dotnet`, `ffmpeg`, `blender`, `godot` | any run | These are jobs that grow quickly |
| Free memory | less than 4 GB at any look | Only when memory is short does Windows take pages from programs, which would lower the figure |

- **Windows' background services** (`svchost`, the search index, updates) come under the second limit but not the first: they start by themselves and one of them may use a core for a long time. The kernel, the screen's compositor and the virus scanner are recorded and not judged, because they work for the launch itself. Our own runner is not judged either, as it is the same for every build.
- **The GPU** must be at 20 percent or less just before the first and just after the last launch, else the result is "not shown". During a launch the load of others cannot be told from the demo's. A program that draws a lot is seen by its processor time only.
- **What can be missed:** a program that starts and ends between two looks, a quarter of a second apart.

**A whole round is left out if one of its launches is disturbed, cut off or in the wrong cache state.** It stops there and runs again after all the others, at most twice. The runner decides this by itself, from the table above; what a launch measured plays no part, and one that failed a check counts and is not run again.

**Known background, the same for every build:** 33 idle `tail.exe` processes left over from other work have been running on this PC since 15 to 23 December, so also during both earlier comparisons. Measured over 60 s on 2026-12-27, before this comparison: 0.019 cores together, at most 0.003 for one, and 45 MB of working set (201 MB private). They get no exemption: the runner counts each process by itself against the limit for one program, and all of them in the limit for all together. No rule goes by their name.

**Where the limits come from.** From what could change the figure, not from earlier results. **But they were set after the figures of the second comparison were known, and before any figure of this one.** Its process log was known too, and so was one look at the PC between launches, in which a service of Windows used 0.6 to 1.0 of a core; the exception for services was made because of that look.

**Time.** One quiet period, at most 10 minutes of waiting, 6 of measuring memory and then 4 of measuring speed. Repeated rounds count inside the 6 minutes. The script starts no round that it cannot finish in that time, going by the longest pair so far, and stops a launch at the end of it, so it never overruns the period.

**Outcome**

| At the end | What is done |
| --- | --- |
| Fewer than 9 undisturbed rounds, or the GPU was busy, `base` is off by more than 3 MB, or `both` is seldom over 189 MB | "Not shown": `small` is taken out again. This is not left open for anyone to decide afterwards |
| `small` passes, on memory and on [speed](#speed-on-the-cpu-the-second-condition) | It stays, if CI passes with it |
| `small` does not, but `lto` passes on both | `lto` is adopted, if CI passes with it |
| Neither passes on both | `small` is taken out again: the demo is built like `both` |

There is no further comparison by default.

#### Speed on the CPU: the second condition

**Added after CI had shown `small` to be slower on the Windows CPU renderer, and before any figure of this comparison.** CI's frame p95 there was 20.82 ms, against 14.12 to 18.11 in the four runs before ([figures](DEVICE-RESULTS.md#first-launch-the-demos-build-settings)). Every budget passed, but CI has no control on Windows that would show whether the machine or the setting was slow. The condition on memory is unchanged. Two later CI runs with `small`, also before this comparison, did not repeat it (14.59 and 18.03 ms); the condition stays all the same.

**A build that passes on memory is adopted only if its frame p95 on the CPU renderer is at most 10 % above that of `both`,** medians of the timing rounds, measured in the same quiet period.

- **What runs:** `--renderer=cpu --perf-check`, the suite that CI judges, unchanged: 2,467 timed frames per build and round, presented in a window. It uses the same program files as the memory rounds.
- **3 rounds, with the three builds side by side.** One suite takes too long for three builds one after another to give enough rounds in 4 minutes. So all three start at the same moment, and whatever else happens on the PC meets all of them. Each has two of the eight fast cores to itself, and they change places from round to round, so that each build runs exactly once on each pair of cores. A repeated round keeps its places. All three places must be valid.
- **The figures only compare the builds with each other.** The three share the processor's L3 cache, the memory bandwidth and the power limit, so they are not the frame times of a build that runs alone.
- **Normal speed:** the runner gives the three normal priority and switches Windows' power throttling off for them. Otherwise programs started from a background task run slower than a user's would.
- **The limits for other programs apply to every timing round.** A disturbed round, or one that was cut off, lacks a report or did not get full speed, runs again as long as there is time. What it measured plays no part. The script starts no round that cannot end within the 4 minutes, going by the longest so far, and stops a round that would run over.
- **Fewer than 3 valid rounds, or no timing at all, is "not shown":** no setting is adopted.
- **Controls:** in the self-test a build 10.4 % slower fails and one 10 % slower passes. Before the quiet period the method itself is tried on the PC in use, 3 rounds each: three copies of `both` must have medians within 5 % of each other, and a copy of `both` built to spend 25 % more time on drawing must fail beside two unchanged ones. `small` and `lto` are not timed outside the quiet period.
- **Both tries passed on 2026-12-27** (16:41 to 16:48 UTC, no `small` or `lto`), although other programs used 7 to 11 cores meanwhile, far over the limits that apply in the quiet period. Medians of 3 rounds: three copies of `both` 36.74, 36.89 and 38.34 ms, 4.4 % apart, so close to the limit of 5 %. The slowed copy took 45.69 ms beside 36.19 and 36.02 ms, 26.3 % more: too slow, as it should be.
- **The end is fixed:** if the wait leaves too little time before the agreed end of the quiet period, the timing does not start, and the result is "not shown".

**For the record only:** the time from starting the program to its window being visible, seen from outside by a look about every 10 ms. That is not the first frame: the demo does not report when that is shown. **This time is unreliable** (found on 2026-12-28): the runner took winit's 0 x 0 helper window, which has Windows' "visible" style, for the demo's window. `scripts/first-launch.py` now waits for the demo's own window; the published figures were not measured again. No condition of the rule uses this time.

### Results of the third comparison, 2026-12-27

**`small` passes both conditions and stays: the problem is solved by this rule.** Nothing disturbed the 60 launches and 3 timing rounds, so none was left out or repeated; [every launch](DEVICE-RESULTS.md#first-launch-the-build-settings-undisturbed). **[measured]**, MB:

| Build | Cold peak, median / highest, as Windows counts it | As the suite judges it | Saved in every round | Frame p95 on the CPU, against `both` | By the rule |
| --- | --- | --- | --- | --- | --- |
| `both` | 191.96 / 193.40 | 185.95 / 187.39 | | 11.11 ms | Over 189 in 9 of 9 |
| `small` | 181.61 / **182.84** | 175.54 / 176.77 | 8.98 to 13.05 | 11.16 ms, +0.5 % | **Stays** |
| `lto` | 180.82 / **182.27** | 174.76 / 176.20 | 9.69 to 13.62 | 11.14 ms, +0.3 % | Passes; the fallback |

- **The controls held.** `base` peaked at 201.23 to 203.58 MB cold, within 3 MB of 203.54, and `both` was over 189 MB in every cold launch.
- **It agrees with the second comparison**, whose medians were 191.73, 181.91 and 180.93 MB.
- **The slowdown in the first CI run is not seen here:** 0.5 % against the 10 % allowed.
- **The judged 192 MB** is met by `small` in every launch. On the figure Windows counts, which nothing judged then, `small` and `lto` stay under 192 MB in 9 of 9 cold launches, `both` in 5 of 9 and `base` in none of 3.
- **Still not known:** why the build for size helps, and how other cards and drivers behave.

**The commits were made again after the measurement.** The commit that added this rule also carried a generated file (Python's compiled copy of `scripts/first-launch.py`, with a local folder path in it). To take it out of the history, that commit and the four after it were recreated without it, with their messages and author dates; their committer dates are therefore later than the measurement. The text of the rule and the script are unchanged, byte for byte. The original commits were pushed, the last one with the rule about 6 hours before the first launch; they are kept privately with GitHub's record of the pushes and the CI runs. The check for local paths before a push had skipped binary files. It now reads every file of every new commit, binaries included.
