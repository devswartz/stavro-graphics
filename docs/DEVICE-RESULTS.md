# Device results

What each machine measured against the budgets of [M10-BUDGETS.md](M10-BUDGETS.md) and [M11-BUDGETS.md](M11-BUDGETS.md). The budgets are the same on every device: a row that misses one says **FAIL**.

The hosted CI runners have no graphics card. Their GPU rows are Skia's GPU code running on a software driver (Mesa llvmpipe, SwiftShader), so they show that the path works, not how fast a card is. The four devices under [To measure](#to-measure) are the ones that answer that.

## Results

Times are in ms. "Frame" is median / p95 / p99. "Latency" is the first input's p95 / the steady median for M10, and the first / the steady median for M11. "Create" is a new window or area to its first frame, cold / warm median / warm p95. Memory is in MB.

### CI runners

Desktop run 51458804737, web run 51458804782 and Apple run 51458804784, all on commit `afa65e6`. They predate the shared desktop GL context, which changes the two GPU shell rows.

**M10, the 100-page document**

| Machine | Renderer | Frame | Latency | Peak memory | Growth | Result |
| --- | --- | --- | --- | --- | --- | --- |
| Windows Server 2025, Xeon Platinum 8573C, 4 cores, 16 GB | CPU | 12.97 / 19.59 / 22.92 | 23.75 / 10.44 | 144.43 | 0.0 | pass |
| Ubuntu 24.04, Xeon 6975P-C, 4 cores, 15.33 GB | CPU | 9.09 / 12.68 / 14.30 | 14.64 / 7.52 | 153.01 | 0.47 | pass |
| macOS 15, Apple M1 (virtual), 3 cores, 7 GB, the app | CPU | 10.97 / 14.51 / 16.78 | 16.32 / 9.99 | 263.63 | 0.4 | pass |
| the same, the winit demo | CPU | 9.04 / 13.42 / 16.26 | 19.38 / 7.87 | 263.92 | 0.51 | pass |
| Headless Chrome 159 on Ubuntu, Xeon Platinum 8573C | WebGL 2 on SwiftShader | 11.3 / 23.1 / 29.6 | 33.4 / 8.7 | heap 160.06, GPU 95.97 | 0 | pass |
| the same | CPU (wasm) | 90.6 / 124.9 / 153.6 | 143.5 / 83 | heap 160.06 | 0 | pass |

**M11, windows and areas opened and closed**

| Machine | Renderer | Frame | Create | Dispose median / p95 | Growth | Result |
| --- | --- | --- | --- | --- | --- | --- |
| Windows shell | CPU (`auto`: no usable GL) | 1.93 / 6.39 / 7.61 | 117.1 / 44.3 / 48.3 | 1.1 / 4.1 | 2.9 | pass |
| Windows shell | GL on llvmpipe | 4.97 / 355.8 / 361.9 | 608.1 / 431.9 / 439.8 | 6.6 / 7.7 | 4.5 | **FAIL**: frame p95 and p99, create cold and warm (not a judged CI step) |
| Linux winit shell | CPU | 1.11 / 2.87 / 3.18 | 26.6 / 12.9 / 13.3 | — | 0.0 | pass |
| Linux winit shell | GL on llvmpipe | 2.79 / 21.17 / 21.79 | 82.6 / 40.5 / 41.8 | 0.4 / 0.5 | 9.34 | **FAIL**: growth (not a judged CI step) |
| Linux GTK, scale 1 | CPU raster, shown by GSK on llvmpipe | 5.37 / 10.72 / 49.03 | — / 83.7 / 86.0 | 3.1 / 3.4 | 0.01 | pass |
| Linux GTK, scale 2 | the same | 16.56 / 30.89 / 54.05 | — / 106.1 / 111.0 | 4.0 / 4.3 | 0.0 | pass |
| macOS app | CPU | 14.29 / 18.62 / 25.08 | 210.7 / 77.9 / 104.0 | 15.1 / 18.6 | −0.19 | pass |
| Web | WebGL 2 on SwiftShader | median 5.9 | warm median 83 | 57 / — (max 85) | 0 | pass, but see below |
| Web | CPU (wasm) | median 7.1 | warm median 58 | 20 / — (max 40) | 0 | pass |

- A dash is a figure not copied here; the run's reports have it.
- **The web dispose median on WebGL, 57 ms, is over its 50 ms budget, and the web test did not say so.** `web/parity/run.mjs` records the dispose and create times without judging them. Its clock also includes the test driver's round trips to the browser. The device check measures inside the page and does judge them.

### With the shared GL context

One local run of `--device-check` on the development machine (Debian 13, Core i9-13900T limited to 8 threads, 24 GB, Xvfb, Mesa llvmpipe). Other work can share this machine, so read the pattern and not the exact times.

| Suite | Renderer | Frame | Latency | Create | Memory | Result |
| --- | --- | --- | --- | --- | --- | --- |
| M10 | GL on llvmpipe | 2.64 / 11.18 / 16.15 | 19.41 / 2.31 | — | peak 433.13 (GPU cache 191.39), growth 58.92 | **FAIL**: peak memory (budget 192) and growth (budget 8) |
| M11 shell | GL on llvmpipe | 2.30 / 5.55 / 7.78 | 5.60 / 2.26 | 93.0 / 18.1 / 23.4 | growth 0.0 | pass |
| M10 | CPU | 9.45 / 14.35 / 17.98 | 16.18 / 8.46 | — | peak 152.42 | pass |
| M11 shell | CPU | 0.83 / 2.84 / 5.06 | 1.30 / 0.34 | 25.9 / 12.0 / 19.3 | growth 0.0 | pass |

A software driver keeps its textures in the process's own memory, which is why the M10 memory rows miss. A graphics card may keep them elsewhere; the rows below will show it. The memory budget was set for the CPU renderer, and there is no separate one for GL on the desktop.

### Named devices

Empty until someone runs them.

| Device | Identity (GPU, CPU, OS) | Suite and renderer | Frame | Latency | Create | Peak memory / growth | Result | Date, commit |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Intel laptop | | M10, GPU | | | | | | |
| | | M11 shell, GPU | | | | | | |
| | | M10, CPU | | | | | | |
| | | M11 shell, CPU | | | | | | |
| Mac | | M10, CPU | | | | | | |
| | | M11 app, CPU | | | | | | |
| iPad | | M10, CPU | | | | | | |
| | | M11 areas, CPU | | | | | | |
| Browser with a real GPU | | M10, WebGL 2 | | | | | | |
| | | M11 areas, WebGL 2 | | | | | | |
| | | M10, CPU | | | | | | |
| | | M11 areas, CPU | | | | | | |

The Mac and the iPad have CPU rows only: the Apple hosts have no Metal renderer yet ([METAL-PROPOSAL.md](METAL-PROPOSAL.md)).

## To measure

For every device:

1. Plug it in, turn battery saver off and close other programs.
2. Use a build of the commit being measured. Open the run under the repository's **Actions** tab, then its **Summary**, and download the app from there. [README.md](../README.md#trying-the-builds) says how to get past the unsigned-app warnings.
3. Leave the window in front until the result appears. It opens and closes many windows or areas; that is the test.
4. Keep the JSON file. It holds the whole result and what the machine is: OS, CPU, memory and GPU names. It has no user, computer or network name and no serial number.
5. Send the file, or copy its figures into the table above. **A miss is a result too.**

### Intel laptop, Windows

1. From the **Stavro Graphics M0** run, download `stavro-graphics-demo-windows-x86_64-…zip` and extract it.
2. Open PowerShell in the extracted `stavro-graphics-demo` folder and run:

   ```powershell
   .\stavro-graphics-demo.exe --device-check
   ```

3. The last lines printed are the rows for the table. The file is `stavro-device-check\device-check-windows.json`.

If a GPU row says `unavailable`, the driver has no OpenGL that Skia can use. That is the answer for that laptop: the app itself then runs on the CPU.

### Intel laptop, Linux

1. From the same run, download `stavro-graphics-demo-linux-x86_64-…tar.gz` and extract it.
2. Install `pciutils` and `mesa-utils`, so that the check can name the graphics card and the GL driver.
3. In a desktop session, in the extracted folder:

   ```sh
   ./stavro-graphics-demo --device-check
   ```

4. The file is `stavro-device-check/device-check-linux.json`. If `gl_renderer_is_software` is `true`, GL did not use the graphics card.

### Mac (Apple silicon)

1. From the **Stavro Graphics Apple** run, download `Stavro-Graphics-M0-macos-arm64-…tar.gz` and double-click it.
2. In Terminal, in the folder with the app:

   ```sh
   xattr -dr com.apple.quarantine "Stavro Graphics M0.app"
   "Stavro Graphics M0.app/Contents/MacOS/Stavro Graphics M0" --device-check
   ```

3. The report is printed and saved as `stavro-device-check/device-check-macos.json`.

### iPad

This needs a TestFlight build made from a commit that has the check. Build 149 does not have it.

1. Open the app. In the toolbar's overflow menu (**…**), choose **Device Check**, then **Start**.
2. Do not touch the iPad while it runs. The app does not answer for a minute or more.
3. In the results, choose **Save Report** and save `device-check-ipados.json` to Files, or share it.

### Browser with a real GPU

1. From the **Stavro Graphics M0 · web** run, download `stavro-graphics-web-…zip` and extract it.
2. In the extracted folder, start a web server, for example `python3 -m http.server 8000`.
3. Open <http://localhost:8000/index.html?device-check> and keep the tab in front. After the results appear, choose **Save report**.
4. Open <http://localhost:8000/index.html?renderer=cpu&device-check> and save that report too, under another name.

If the results say that WebGL runs in software, turn on hardware acceleration in the browser's settings and run it again.

## How the check works

| Platform | Command | What runs |
| --- | --- | --- |
| Windows, Linux | `stavro-graphics-demo --device-check [dir]` | `--perf-check` and `--shell-smoke`, each on the GPU and then the CPU renderer, each in its own process |
| macOS app | `--device-check [dir]` | the app's `--perf-check` and `--integration-check`, each in its own process |
| iPad app | **Device Check** in the toolbar | the M10 suite on a layer, then 5 + 50 chart views |
| Web | `?device-check` | the M10 suite on the page's canvas, then 5 + 50 drawing areas |

- The figures come from the same code as the CI suites. The exit status is 0 only when every suite that this build has a renderer for passes.
- The iPad is judged by the macOS app's budgets, the nearest CI target's, as the budget documents say. Its memory growth is read from resident memory, because `vmmap` does not exist there.
- A fact about the machine that cannot be read is `null`.
- CI runs the desktop and macOS checks as informational steps and uploads them as `device-check-…`. The web test runs the page's check and requires it to finish and report; it does not judge its figures.
