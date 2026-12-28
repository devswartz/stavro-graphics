# The first GPU window on Windows: where its time goes, and a driver thread that did not help

On a real card (NVIDIA RTX A2000) the first GPU window of the M11 shell usually opens in 200 to 430 ms, but it has missed its 500 ms budget in 5 of the 55 launches recorded so far, by up to 252 ms ([DEVICE-RESULTS.md](DEVICE-RESULTS.md#windows-desktop-pc-2026-12-28-b5601b1)). In the step timings most of it is one step, `gl_display_and_hidden_window`. The CPU renderer's first window takes 64 to 166 ms there.

**Tried, measured, and taken out again (2026-12-28).** A build that loads the graphics driver on a second thread was compared with `b5601b1` on that card: 24 rounds, 144 launches. The judged cold create was about 15 ms shorter, but the first frame came about 27 ms later in `warm` and 54 ms later in `fresh`. By the rule written beforehand that is `NOT ACCEPTED`, so the thread is gone. [The figures](#result-on-the-real-card).

- **What stays:** the finer steps `hidden_window`, `gl_display` and `pixel_format`, and the `launch` part of the report. The GL start-up makes the same calls in the same order as `b5601b1`.
- **The rare misses are not explained.** Neither build missed 500 ms in its 48 GPU launches. The finer steps are there to show which step is slow at the next miss.
- **Open:** [what holds the main thread up while the driver loads](#open-question-what-holds-the-main-thread-up).

**[source]** is read from the code of this repository and of winit 0.30.13, glutin 0.32.3 and glutin-winit 0.5.0. **[measured]** names its machine. **[inferred]** is a guess with a reason.

## What the step did

In this order, all on the main thread **[source]**:

1. winit makes the hidden 16 x 16 window that owns the context.
2. glutin loads `opengl32.dll`.
3. glutin makes a second, throwaway window and asks for a pixel format for it (`ChoosePixelFormat`, `SetPixelFormat`).
4. It makes an old-style context there and makes it current, only to be able to ask for the WGL extensions.
5. It reads the extension list and function pointers, then destroys that context and window.
6. It asks the driver for pixel formats again, now with `wglChoosePixelFormatARB`, and gets up to 256.
7. Our code reads the attributes of those and takes one.

The real context comes after, in its own step, and takes only 0.4 to 0.8 ms on that card **[measured]**.

- **Done twice:** choosing a pixel format, and making a context. Three windows are made before the first is shown: the hidden one, glutin's, and the document's. WGL needs the detour, because its better functions can only be asked for with a context.
- **Loading the driver** falls in this step: `opengl32.dll` loads the card's driver when it is first asked about pixel formats. **[inferred]** That is most of the step on the card; [CI's software driver](#what-was-built-and-taken-out-again) behaves differently. The hidden window and the later context are cheap, and the CPU path makes its whole window in 21.6 ms on that PC.
- **Why a launch is sometimes slow is not known.** In the 560.3 ms miss every step was slower than usual, with a warm shader cache. Paging in the driver's files, the virus scanner and other load are guesses. A cold shader cache adds to `first_present` (82.9 to 172.1 ms against 13.7 to 41.2), not to this step.

## Options

| | Option | Expected saving | Risk | Effort | |
| --- | --- | --- | --- | --- | --- |
| 1 | Load the driver on another thread while the program does its other start-up work | What it overlaps: tens of ms | Low: the first window waits for the thread, so the driver has one caller at a time | Small | **built, measured, taken out** |
| 2 | Split the step into its parts in the report | None | None | Small | **built, stays** |
| 3 | Prepare the drawing area (25 to 60 ms) while the driver loads | As much again | Medium: it changes how the shell opens every window | Medium | not before the [open question](#open-question-what-holds-the-main-thread-up) is answered |
| 4 | Ask for fewer pixel formats | Probably a few ms | Low | Needs a change in glutin | no |
| 5 | Our own WGL start-up, without glutin's detour | One context and window | High: much new `unsafe` code | Large | no |
| 6 | Show a CPU frame first, then change to the GPU | Most of the step, as the user sees it | High: two renderers per window, and a check that would no longer time the GPU | Large | no |

## What was built, and taken out again

This describes `3cf50f9`. Since the thread was taken out, none of `GlShare::preloading()`, `wait_for_driver` and `driver_thread` exists. The three finer steps stay, and so do the `launch` fields that say nothing about the thread.

`GlShare::preloading()` started a thread that opened a GL display without a window and asked for one pixel format. That made Windows load the card's driver. The shell called it as the first thing it did, before the fonts and the event loop; with `--renderer=cpu` it did not.

The first window then made its hidden window, waited for the thread (`wait_for_driver`) and went through steps 2 to 7 as before, now with the driver loaded. If the thread failed or panicked, the window did all the work itself. Linux was unchanged: no thread ran there.

**It could only hide what it overlapped.** If the driver needs 300 ms and the program's other work before the wait takes 60, about 240 ms of waiting are left. A very slow load could therefore still miss the budget.

**What the check covers has not changed.** The cold create starts and ends where it did, and the budget is still 500 ms. The thread did begin before that interval. So that this could not pass for a saving, the shell's report got a `launch` part (report only):

| Field | Meaning |
| --- | --- |
| `cold_create_ms` | the judged time |
| `main_to_window_ms`, `main_to_first_frame_ms` | from the start of `main` |
| `process_start_to_first_frame_ms` | from the moment Windows started the process, which Windows notes by its clock tick, so up to about 16 ms too long |
| `driver_thread.*` | what the thread did, and how much of it before the judged time began (taken out with the thread) |

**CI shows no saving.** Its Windows runners have no card; the GPU path runs there on Mesa's software driver, for information. Two launches of `7fadcfa` (M0 run 52208621023) **[measured]**:

| | `wait_for_driver` | `gl_display` | cold create |
| --- | --- | --- | --- |
| renderer comparison | 0.008 ms | 61.11 ms | 605.51 ms |
| device check | 3.33 ms | 61.06 ms | 603.78 ms |

- `b5601b1` took 468.19 and 467.94 ms, on a faster processor. The CPU renderer's cold create, whose path did not change, rose from 67.22 and 60.56 to 92.74 and 86.83 ms. So the processor probably explains the rise, but these runs cannot prove it.
- **The thread did not cover the expensive part there.** It was done, or nearly, and `gl_display` still took 61 ms. What is left in that step is mainly glutin's throwaway window and old-style context (steps 3 to 5). **[inferred]** So with Mesa the time goes into making that context, not into the first pixel-format question.
- **The same may be true of the card.** Then `gl_display` stays long there with a short `wait_for_driver`, and the thread saves little. The plan below decides that; these two steps say why.
- If so, the next thing to try is making that context on the thread too. glutin does it only when given a window, so the thread would need its own, or our own code for it with more `unsafe` in `skia/src/desktop_gl.rs`. Neither is built or tested, and the [open question](#open-question-what-holds-the-main-thread-up) comes first.

## Plan for the real card

This is the plan as it was written for the build with the thread. `scripts/cold-create.py` also compares builds without `wait_for_driver` or without a `launch` part.

**Builds.** `old` is the CI build of `b5601b1` (M0 run 52202247277). `new` is the CI build of the commit to be judged. Use `stavro-graphics-demo.exe` of both as downloaded. Only that file is copied, so no other GL library can be picked up.

**Before the quiet period**

```powershell
python -I scripts\cold-create.py self-test
new.exe --shell-smoke --renderer=gpu trial   # must write a report with a "launch" part; not used
```

**In each quiet period**, with the machine locked as screen, GPU and quiet, and no other watcher running:

```powershell
python -I scripts\cold-create.py run results --old old.exe --new new.exe
```

It stops by itself after 5.5 minutes, and the same command goes on where it stopped. At the end:

```powershell
python -I scripts\cold-create.py show results
python -I scripts\cold-create.py decide results
```

- **24 rounds, 144 launches.** Each round starts both builds in three states: `fresh` (the GPU, under a file name never used before, so with a cold shader cache), `warm` (the same file again) and `cpu` (`--renderer=cpu`). Every launch is a new process. The build that goes first changes every round.
- **Time:** about 20 minutes at 8 s a launch, so four or five periods. The 8 s come from seven launches in 58 s on that PC.
- **What is measured**, from outside and alike for both builds: the judged cold create, and process start to first frame. For the second the runner watches for the window to be visible (every 10 ms) and adds the program's own times from there to the first frame. It can miss up to the length of `show_window`, for either build. The new build's own `process_start_to_first_frame_ms` is printed beside it as a check, and does not decide.

### The outside timing was wrong, and is corrected

Added on 2026-12-28, after the first quiet period and before any launch that counts.

- **What was wrong.** The runner took the first window of the demo that has Windows' "visible" style. winit makes one of 0 x 0 when its event loop starts, and gives it that style only so that it receives messages **[source]**. So "process start to first frame" began to count at the event loop, not at the shown window, for both builds. In warm and CPU launches the window was "seen" sooner than the cold create could have shown it, which is how it was found.
- **What changed.** The runner now waits for a visible window of that process with a size and with the demo's title, the same way for both builds. The self-test has a control for each part.
- **What did not change:** the verdict's conditions, their limits, the reasons to leave a round out, the number of rounds and all other figures.
- **The nine rounds of the first period do not count.** They are a discarded pilot. All 24 rounds start again from zero, in a new folder.

**Proof before measuring** (`python -I scripts\cold-create.py prove proof --old old.exe --new new.exe`; its launches never count). It lists the demo's windows once for each build, then runs three rounds. Measuring starts only if:

1. in every launch, process start to first frame is at least as long as the cold create inside it, so the window was never seen before the cold create could have shown it;
2. for the new build, in each state, the median difference between that time and the build's own `process_start_to_first_frame_ms` is at most 15 ms. In `fresh` the runner's figure is first shortened by the time until Windows had created the process: Windows checks a file it has never seen before that, and only the runner can count it. `warm` and `cpu` must pass with and without that step.

The time before the process exists stays in the judged figure, as it was: the user waits for it too.

## Decision rule

Fixed on 2026-12-27, before any launch of the new build on a real card, and written into `scripts/cold-create.py`. Its self-test has a negative control for each condition.

**A round is left out, whole, only if** in one of its launches:

- another program used more than 0.5 cores, all others together more than 2, a compiler or renderer ran, or less than 4 GB of memory was free (the limits of [FIRST-LAUNCH-MEMORY.md](FIRST-LAUNCH-MEMORY.md#the-build-settings-once-more-undisturbed));
- the shader cache was in the wrong state: a `fresh` launch that added no file, or a `warm` one that did;
- the end of the period cut it off, or the runner did not see its window.

It is run again after all the others, at most twice. **No time that was measured is ever a reason.** A crash or a missing report is not one either: it is a failure of that build. All launches are kept in `results\launches.jsonl`, the ones left out too, and every miss of the 500 ms among them is counted.

**The verdict.** For each state and both times, the difference new less old is taken within each round. What counts is the 95 % interval of the median difference, from the order of the differences alone. There is no verdict unless all 24 rounds count.

| Verdict | Condition |
| --- | --- |
| `NOT ACCEPTED` | the new build failed any check other than the cold create, crashed or left the GPU; or one of the six differences is longer: its interval lies wholly above 0, or its median is above **+10 ms** |
| `FASTER` | none of that, and in `fresh` or in `warm` both intervals, the cold create's and the one from process start, lie wholly below 0 |
| `ONLY MOVED` | the cold create's interval lies wholly below 0, the one from process start does not |
| `NO GAIN SHOWN` | anything else |

**What follows.** `FASTER`: keep it. `NOT ACCEPTED` or `ONLY MOVED`: take the thread out; the finer steps may stay. `NO GAIN SHOWN`: take it out too, since then nothing speaks for the extra thread. The number of rounds is not raised afterwards.

**How small a gain it can see.** From the spread of the earlier launches there, about 20 to 25 ms in `warm` and about 50 ms in `fresh` **[inferred]**. A smaller gain may be real and still end as `NO GAIN SHOWN`.

**Reliably under 500 ms is a separate question.** Misses are too rare for 48 launches to compare the two builds: 5 of 55 so far. The script gives the count for each build. No miss in 48 launches would still allow a true rate of up to 6 %. If the new build misses at all, the goal is not reached, whatever the verdict, and `wait_for_driver` in that report says whether loading the driver was the cause. If it was, option 3 is the next to build; if `gl_display` was long instead, the context on the thread is.

**Memory** stays with its own checks: three times `new.exe --device-check`, which judges `peak_rss` and `peak_rss_os` at 192 MB.

**Not covered:** the first launch after Windows starts, when the driver's files are not in memory yet; other cards and drivers; laptops with two graphics chips, where the thread might ask another chip's driver than the window does.

## Result on the real card

2026-12-28, Windows desktop PC, NVIDIA RTX A2000, driver 597.21. `old` is `b5601b1`, `new` is `3cf50f9` (M0 run 52211537323). Three quiet periods from 12:00 to 12:14 UTC, then the three device checks until 12:16. **[measured]** unless marked.

**Verdict: `NOT ACCEPTED`.** The time from process start to the first frame is longer in `fresh` and in `warm`. By the rule above the thread is taken out and the finer steps may stay. Both were done in the commits after these results.

All 24 rounds count: 144 launches, none left out, none repeated.

| State | Time | old, median ms | new, median ms | new less old, median (95 % interval) |
| --- | --- | --- | --- | --- |
| `fresh` | cold create | 257.6 | 241.9 | -15.1 (-20.3 to -13.1) |
| `fresh` | process start to first frame | 684.8 | 716.2 | **+54.3 (+23.2 to +64.3)** |
| `warm` | cold create | 190.2 | 176.9 | -14.8 (-20.1 to -9.6) |
| `warm` | process start to first frame | 206.3 | 235.6 | **+26.8 (+23.5 to +31.4)** |
| `cpu` | cold create | 54.8 | 55.2 | -0.5 (-2.5 to +2.9) |
| `cpu` | process start to first frame | 73.9 | 72.3 | -0.6 (-4.9 to +4.5) |

| Condition | Met? |
| --- | --- |
| `NOT ACCEPTED`: another check failed, a crash, or the GPU left | no, none in 72 launches of `new` |
| `NOT ACCEPTED`: one of the six differences is longer | **yes**: process start to first frame, in `fresh` and in `warm`, by the interval and by the 10 ms limit |
| `FASTER`: both intervals below 0 in `fresh` or `warm` | no |
| `ONLY MOVED`: only the cold create's is below 0 | its figures fit, but `NOT ACCEPTED` comes first |

**Over 500 ms: none**, in 48 GPU launches of `old` and 48 of `new`. For `new` the true rate is below 6 % with 95 % confidence. `old` did not miss either, so these runs say nothing about whether the thread prevents the rare misses, or what causes them. The misses recorded before, 5 of 55 launches, remain unexplained. The finer steps stay in the report to show which step is slow at the next one.

### Where the time goes

Median of each step inside the cold create, ms. Steps that stay below 1.2 ms in every column are not listed.

| Step | `fresh` old | `fresh` new | `warm` old | `warm` new | `cpu` old | `cpu` new |
| --- | --- | --- | --- | --- | --- | --- |
| `gl_display_and_hidden_window` | 127.33 | — | 124.04 | — | — | — |
| `hidden_window` | — | 8.35 | — | 9.13 | — | — |
| `wait_for_driver` | — | **49.77** | — | **58.45** | — | — |
| `gl_display` | — | 34.68 | — | 23.64 | — | — |
| `pixel_format` | — | 16.16 | — | 15.87 | — | — |
| `window` | 2.79 | 2.70 | 2.63 | 2.59 | 8.93 | 8.31 |
| `accessibility_adapter` | 1.73 | 1.74 | 1.70 | 1.70 | 1.70 | 1.68 |
| `native_menu` | 3.90 | 3.87 | 3.64 | 3.65 | 3.87 | 3.78 |
| `drawing_area` | 14.86 | 14.84 | 14.37 | 14.29 | 14.97 | 15.44 |
| `show_window` | 14.69 | 14.71 | 21.27 | 22.04 | 19.01 | 20.20 |
| `first_paint` | 4.28 | 4.27 | 3.84 | 4.04 | 5.40 (with the present) | 5.40 (with the present) |
| `first_present` | 83.08 | 82.34 | 16.03 | 15.59 | — | — |

- **`wait_for_driver` is long, so loading the driver is the main cost.** The thread needs 117 ms (`fresh`) and 122 ms (`warm`) in all, nearly all of it in its one question for a pixel format, and the window still waits 50 to 58 ms for it.
- **`gl_display` is the smaller part, but not nothing:** 24 to 35 ms with the driver already loaded, and `pixel_format` 16 ms more. That is glutin's throwaway window and context, and the second choice of a format.
- **The overlap is paid for before the window.** In `new` the time from `main` to the window is 57.5 ms in `warm` and 61.3 in `fresh`; with `--renderer=cpu`, which starts no thread, it is 10.8. `old` does not report it. So the program's other start-up work seems to be held up while the driver loads, about as long as the thread works beside it. **[inferred]** A lock that Windows holds while it loads libraries would explain that; it was not examined.
- **For the next attempt:** see the [open question](#open-question-what-holds-the-main-thread-up).

The new build's own count from process start to first frame is 332.3 ms in `fresh`, 246.6 in `warm` and 82.3 in `cpu`. In `fresh` the runner's figure is about 390 ms longer because Windows checks a new file before the process exists. That part varies from launch to launch. Without it the difference in `fresh` is +33.1 ms (+25.5 to +37.0); this was looked at afterwards and does not decide.

### Open question: what holds the main thread up

While the thread loaded the driver, the program's own start-up work took about 50 ms longer than with `--renderer=cpu`, which started no thread (57.5 and 61.3 ms against 10.8). What held it up is **not known**. A lock that Windows holds while it loads libraries (the loader lock) is only a guess: nothing was traced.

This must be answered before either of the two next ideas is built:

- **Preparing the window meanwhile** (option 3) puts more work beside the loading. If that work is held up in the same way, it gains nothing.
- **Making the context on a thread** aims at the 24 to 35 ms of `gl_display`, not at the larger part, and would hold the main thread up in the same way if the cause is the same.

### How far the outside timing can be trusted

- **The proof passed** before the first counted launch: 18 launches, no window seen too early, and medians 4.6 to 11.7 ms below the build's own count. The list of windows shows winit's 0 x 0 window with the visible style, as supposed.
- **One counted launch breaks the first proof condition:** round 15, `old`, `cpu` (first frame at 73.6 ms, cold create 78.8, `show_window` 36.5). The window becomes visible during `show_window`, and the runner then misses the rest of that step, as the plan says it can. The proof's conditions were not a reason to leave a round out, so it counts. Without round 15 the differences are +55.5 ms (+29.2 to +64.3) in `fresh` and +26.7 (+23.5 to +31.2) in `warm`: the same verdict.
- **Over all counted launches** the runner's median is 13.0 ms (`warm`), 11.4 (`cpu`) and 5.7 (`fresh`) below the build's own count, after the time before the process existed is taken off. The step it can miss is about as long in both builds.

### Memory: three device checks of `new`

All three pass, exit code 0, no failed check: [DEVICE-RESULTS.md](DEVICE-RESULTS.md#windows-desktop-pc-2026-12-28-3cf50f9).

### The discarded pilot

Nine rounds, 54 launches, 11:51 to 11:56 UTC, with the [wrong outside timing](#the-outside-timing-was-wrong-and-is-corrected). They count for nothing above. Two of them would have been left out by the rule, because one other program used more than 0.5 cores: round 1 (0.61 and 0.93) and round 3 (0.51). The cold create was not affected by the mistake; in the other seven rounds it was, new less old:

- `fresh`: -12.3 ms (-25.9 to -4.0)
- `warm`: -8.4 ms (-24.4 to +12.8)
- `cpu`: +3.9 ms (-12.9 to +11.6)

No launch was over 500 ms and no check failed. The process-start figures of the pilot are not given, because they timed the wrong window.

For part of that quiet period another program was reading files on the PC, lightly. That changes nothing, because the pilot does not count.
