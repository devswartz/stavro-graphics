## M11.66 · Independent repository promotion

Scott approved the M11.65 StavroNative preview on all six platforms in [run 50966967731](https://github.com/scott1717/stavro-native/actions/runs/50966967731). The SDK validates the commercial public surface and scans packaged binaries on six platforms. The private Developer package stays pinned separately. The desktop overlay and producer diagnostics remain opt-in.

See [branch policy](BRANCHES.md) and [current checks](https://github.com/scott1717/stavro-graphics/actions?query=branch%3Aintegration). Earlier entries below describe historical checkpoints.

## M11.65 · Unified Developer diagnostics on integration

The [six-platform build](https://github.com/scott1717/stavro-graphics/actions/runs/50965871148) passed after installing the Linux GLX development headers. Graphics links a checksum-pinned private static recorder only in the Developer build. Desktop builds enable the GPU overlay alongside the recorder. Web uses host timing. Commercial pins remain unchanged.

## M11.64 · Six-platform Graphics validation

[Actions 50825984836](https://github.com/scott1717/stavro-graphics/actions/runs/50825984836) passed at b52b136c3e5ecc884c5b541790757bbd2a88d1e7. The commercial SDK 0.1.0-m1164.50825984836 passed package exclusions on Windows, macOS, Linux, WebAssembly, iOS and Android. Desktop builds also passed the overlay geometry test. Private 0.1.0-m1164gpu.50825984836 contains only the three diagnostic desktop targets.

## M11.63 · Apple Silicon

[Graphics](https://github.com/scott1717/stavro-graphics/actions/runs/50821776404) passed commercial exclusion and diagnostic SDK checks. [StavroNative](https://github.com/scott1717/stavro-native/actions/runs/50822168275) verified the menu, seven Metal captures, 268 regional comparisons and both commercial and diagnostic app builds. All 62 overlay samples used retained Metal meshes. 60 needed no texture upload. The unchanged pose and disabled captures match byte for byte. Both application libraries match M11.62. [Diagnostic ZIP](https://github.com/scott1717/stavro-native/actions/runs/50822168275/artifacts/17447635598) · [Captures](https://github.com/scott1717/stavro-native/actions/runs/50822168275/artifacts/17446552420).

## M11.61 · macOS SDK review

[Apple Silicon SDK checks](https://github.com/scott1717/stavro-graphics/actions/runs/50755245877) passed at a1d2795. The private 0.1.0-m1161.50755245877 package passed workspace tests, public C++ effect assertions and commercial payload checks. ABI 1 gains sg_effect_v1 and two optional headers. See [animation spans](../docs/EFFECTS.md).

## M11.55.W04 · Windows verification approved and integrated

Scott approved W04.06 on Windows. W04.07 passed all 18 platform jobs. The parent merge retains the tested implementation and excludes the temporary validation workflows and review pins. Rally and production dependencies are unchanged.

## M11.55.W04.07 · Six-platform commercial validation passed

[Graphics](https://github.com/scott1717/stavro-graphics/actions/runs/50714104942) · [Verse Core](https://github.com/scott1717/stavro-verse-core/actions/runs/50714983544) · [StavroNative](https://github.com/scott1717/stavro-native/actions/runs/50715170500)

Windows, macOS, Linux, WebAssembly, iOS and Android passed in all three workflows. The review branch built the default configuration without fetching or linking the recorder. Scans checked packaged binaries for diagnostic readers, detailed trace strings and recording UI. The Windows-only diagnostic tool remains opt-in.

The private w0407 packages are for integration only. Verse uses the checked Graphics revision. The host first restored the original pinned dependencies, then checked public headers and web bindings against the review binaries before testing them with unchanged Rally 0.1.0-dev.6. Production pins and release channels remain unchanged.

Mobile checks used the iPad simulator and Android emulator. Physical device review and renderer optimization remain separate.

## M11.55.W04.01–05 · Windows x64

[Recorder](https://github.com/scott1717/stavro-diagnostics/actions/runs/50711201325) · [Graphics](https://github.com/scott1717/stavro-graphics/actions/runs/50711362599) · [Verse](https://github.com/scott1717/stavro-verse-core/actions/runs/50712131965) · [Host](https://github.com/scott1717/stavro-native/actions/runs/50712954368) · [Windows ZIP](https://github.com/scott1717/stavro-native/actions/runs/50712954368/artifacts/17400634022)

Graphics and Verse link the same pinned development archive inside independent DLLs. Commercial configurations build without it and retain 72 and 13 production exports respectively. Only development variants add a v1 reader. The host owns recording controls and file output. The app slot optionally supplies a reader. New producers must require no changes to the recorder, generic collector or diagnostics menu.

Windows Actions passed contract, commercial exclusion, synthetic app, switching and real recording checks. The host also passed with [prior v1 binaries](https://github.com/scott1717/stavro-native/actions/runs/50711588908). Verified ZIP sha256:dda1159b7352ebc4a585f9687805a1ecd3a8cceaa81670c7e3e984bb30de2024. Rally matched W03 byte for byte. No renderer optimization or commercial release.

## M11.55.W01–W04 · Windows approved

Scott approved Windows diagnostics and analysis. The Intel UHD Graphics trace captured 604 frames without dropped records. All 64 pan frames with repaint used full-surface CPU rasterization, averaging 48.95 ms total. The GPU mesh path ran on 154 turn frames. Performance optimization and other platform acceptance remain open.

## M11.55.W02–W03 · Windows diagnostics

[Graphics](https://github.com/scott1717/stavro-graphics/actions/runs/50705173056) · [Verse](https://github.com/scott1717/stavro-verse-core/actions/runs/50705237625) · [Native](https://github.com/scott1717/stavro-native/actions/runs/50706417666) · [Private Windows ZIP](https://github.com/scott1717/stavro-native/actions/runs/50706417666/artifacts/17397838718)

Windows x64 only. The optimized diagnostic libraries retained 72 Graphics and 13 Verse production exports and each added one versioned reader. The default commercial configurations exclude recording and diagnostic imports. The host validated both variants against the original production packages, correlated 29 frames and tested start, stop, clearing, filtering, export, regional painting and retained drawing. The downloaded ZIP matched sha256:e0e09b42c27b0acc3609f94508b6d3fd9cc5af58ff86e194ab2eb13d9d8ce7aa. Rally is byte-identical to Preview 24.

The earlier W01 user trace established DX12 mesh submission and presentation on Intel UHD Graphics. W03 used a software adapter in Actions. Scott approved W01 through W04 on Windows after reviewing the diagnostic builds and trace. This is a diagnostic branch with no commercial promotion. Prior open items remain open.

## M11.55.W01 · Windows DX12 probe

[Windows Actions run](https://github.com/scott1717/stavro-graphics/actions/runs/50699066129) · [Private ZIP](https://github.com/scott1717/stavro-graphics/actions/runs/50699066129/artifacts/17396140689) · Build 2750fe4cbf46d03aec07beb03f05e54a82d14ad5. Windows x64 only. Both SDK and isolated consumer jobs passed. The Microsoft Basic Render Driver (software) initialized DX12, submitted six mesh vertices, passed two interior and one background pixel checks and presented. ZIP SHA-256 406a549a50e3000011bfdd6a01fb0fc44087e07f79b6c88351a36efdc26bdf6b verified. No SDK publication or milestone promotion.

# M11.5 · Engineering preview 24

[Graphics](https://github.com/scott1717/stavro-graphics/actions/runs/50693519668) · [Lab](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50695367898) · [Rally](https://github.com/scott1717/stavro-rally-core/actions/runs/50694425951) · [Verse](https://github.com/scott1717/stavro-verse-core/actions/runs/50694431255) · [Host](https://github.com/scott1717/stavro-native/actions/runs/50694604674) · [Downloads](https://github.com/scott1717/stavro-native/releases/tag/m11-5-24)

Graphics 0.1.0-dev.1.117, Rally 0.1.0-dev.6 and Verse 0.1.0-dev.9 are pinned by checksum. Host 5592ece79f8dba2793b12de2bf7672af321f73c8 uses only separately compiled packages. The SDK owns rendering and the host owns scheduling, one surface and presentation. Application state and layout remain in their respective cores.

All six targets passed automated checks. [Profiling report](https://github.com/scott1717/stavro-native/blob/main/M11.5.md) · All 20 host release digests matched the Actions artifacts. The five native targets drew 12 sampled Verse meshes each with 11 frames free of new texture uploads. The Mac passed 117 regional versus full comparisons. Lab Vulkan checks covered transformed triangles, clipping, alpha, budget fallback and warm reuse at two sizes. The initial SDK run exposed a skipped validation on an empty damage list. The initial Lab Android job used inconsistent device homes. Both were corrected before the passing runs.

Retained host times improved on Linux, the iPad simulator and the Android emulator. The Mac and Windows CI runs were slower. Windows, Linux and Android used software adapters. Metal timestamps were unavailable. Browser raster, text, paths and ordinary regional work remain on CPU. Mobile Lab checks are headless. Check actual device timing, page seams, diagonal curls in both directions, CPU fallback and lifecycle recovery manually.

Manual acceptance and all prior open checks remain outstanding. No promotion.

# M11.3.03–M11.45 · Engineering preview 23

[Lifecycle checks](https://github.com/scott1717/stavro-native/actions/runs/50688501161) · [SDK](https://github.com/scott1717/stavro-graphics/actions/runs/50688432284) · [Lab](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50689446196) · [Rally](https://github.com/scott1717/stavro-rally-core/actions/runs/50689416423) · [Verse](https://github.com/scott1717/stavro-verse-core/actions/runs/50689417900) · [StavroNative](https://github.com/scott1717/stavro-native/actions/runs/50691885575) · [Downloads](https://github.com/scott1717/stavro-native/releases/tag/m11-45-23)

Graphics 0.1.0-dev.1.116, Rally 0.1.0-dev.5 and Verse 0.1.0-dev.8 passed six package targets. The existing four-target Lab consumed the expanded SDK pin. Host 62675d5a98130d93f68d638bd762c9bbed6a2216 passed Windows, macOS, Linux, WebAssembly, iOS and Android. The mobile jobs exercised the compiled packages in an iPad simulator and Android emulator. Manual verification and earlier acceptance items stay open. No promotion.

The host owns input, timing, one visible destination and lifecycle. The SDK owns graphics resources. The two closed cores own app state. CPU regional painting remains in use. Native presentation can fall back to CPU. Do not infer GPU performance from simulated devices.

All 20 release file digests matched CI. The iPad simulator reported Metal and the Android emulator reported Vulkan through SwiftShader. Both captures show Verse page 2 with extra space around the centered 16:9 surface. Android retained page 2 after backgrounding, rotation and Activity recreation. Verify split screen, pressure, stylus and touch input, device loss and real hardware performance manually. The iOS device build needs Apple signing and provisioning. Android uses a temporary debug key.

M11.5 retained rendering and GPU optimization remains queued. Keep physical testing separate from automated evidence.

## Previous checkpoint

# Verification log

| Revision | Check | Environment | Result |
|---|---|---|---|
| `22ae4fdba5e1052076a4feb734cdbdd8c4dc2c88` | Owner, private visibility, independent root, main | Authenticated GitHub metadata | Passed |
| `22ae4fdba5e1052076a4feb734cdbdd8c4dc2c88` | `git fsck --no-dangling` and root tree match | Isolated checkout | Passed |
| Pending | All four builds and clean consumption | Actions | Unrun |

These setup checks do not verify runtime behavior. No physical checks or runner costs recorded yet.

M0.04–05. Rustfmt parsed and formatted the portable renderer and ABI. SHA-256 verified both dependency archives against Cargo.lock. Compilation and runtime tests pending Actions.

[First Actions run](https://github.com/scott1717/stavro-graphics/actions/runs/49835474187) on `3eedeab25801e9944e2df482b6cf62672fabb29f` started all four build jobs concurrently. Results pending.

All five jobs passed. Times from the Actions jobs API and compressed artifact sizes follow.

| SDK job | Elapsed | Artifact bytes |
|---|---:|---:|
| macOS arm64 | 21 s | 1,306,744 |
| Windows x64 | 55 s | 617,114 |
| web cross-build on Linux | 23 s | 705,199 |
| Linux x64 | 25 s | 1,318,414 |
| Publication on Linux | 11 s | — |

Four tests exercised native lifetime, clipping, invalid inputs and Letter vector output. Web ran the native tests on Linux and compiled Wasm. Browser execution belongs to Lab. Five rounded runner minutes total, estimated $0.09 before plan allowance. No restored caches. All four SHA-256 values and the pin hash agreed with the private release asset metadata. Private package visibility and read permission for Lab Actions verified in GitHub.

Lab `bc93697f2f7b6e4789ca9d3d21cce61c9d8ae7f2` passed [all host and comparison jobs](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49838757368) against the four packages from SDK `3eedeab25801e9944e2df482b6cf62672fabb29f`. All six raw RGBA states and hit geometry agreed across targets. Desktop PDF hashes also agree. See the [private preview](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m0-preview-4). Physical validation remains open.

[Lab run 49886011499](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49886011499) passed all 11 jobs. Lab `3ee462ab57d9af812ce4a01f53e7c7c94883db88`, SDK `3eedeab25801e9944e2df482b6cf62672fabb29f`, ABI 1. [Preview 14](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m0-preview-14) and [measurements](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M0/REPORT.md). M0.17 remains unverified.

[Contract run](https://github.com/scott1717/stavro-graphics/actions/runs/49888186723) reproduced Invalid from the public round segment test against the M0 implementation. Added operation 4 to the safe Painter, preserving all existing commands and ABI 1.

[Lab run 49889771981](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49889771981) passed all eleven jobs. Lab [`77dada50c0d355993dcfe7d41007fe931d695fa5`](https://github.com/scott1717/stavro-graphics-lab/commit/77dada50c0d355993dcfe7d41007fe931d695fa5) used SDK 0.1.0-dev.0.2, ABI 1, `f2f8182891256ae51de711ee94e44d71cc8104ef`. [Private preview 20](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1-preview-20) · [M1 results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M1/REPORT.md)

Verified the four application archives, comparison sheets, ink PDF and reference images against private release digests. See the [M1 usage record](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M1/USAGE.md). No physical tests performed.

[Reproduction](https://github.com/scott1717/stavro-graphics/actions/runs/49893512466) failed the uniformity assertion on repeated segment fills. Retain the independent-fill behavior for legacy commands and test connected coverage, reversals, invalid continuations and a single PDF paint.

[SDK reproduction](https://github.com/scott1717/stavro-graphics/actions/runs/49893512466) showed a dark spot on reversal. [SDK 0.1.0-dev.0.3](https://github.com/scott1717/stavro-graphics/actions/runs/49893805719) passed. Verified all four package URLs and hashes before updating the Lab. [Lab run 49894113487](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49894113487) passed M0 and M1 on all targets. Verified release hashes against downloaded app and proof artifacts for [preview 23](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1-preview-23). Single-stroke and separate-crossing opacity checks passed for both zooms and densities and on all three desktop Letter sheets. M0.17 and M1.05 remain open.

[M2 contract](https://github.com/scott1717/stavro-graphics/actions/runs/49896648993) exposed the missing sg_animate entry point. Added scalar tracks and tests for overlap, completion, reverse, redirect, cancellation, invalid input and wrapping timestamps.

[SDK candidate](https://github.com/scott1717/stavro-graphics/actions/runs/49896903603) passed all five jobs. Checked the four archive URLs and hashes against the SDK release before pinning. [Lab run 49898699755](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49898699755) passed all eleven jobs. Lab [`c66f3838dca90af45951ba63fa2b29160d219eb7`](https://github.com/scott1717/stavro-graphics-lab/commit/c66f3838dca90af45951ba63fa2b29160d219eb7) consumed SDK 0.1.0-dev.1.0, ABI 1, `5c466eac44a035596e7b425164c3f918fea9c466`. [Private preview 29](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m2-preview-29) · [M2 results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M2/REPORT.md)

Verified all four app archives, comparison PDFs, ink exports, reference images, motion sample and animated replay against the private release digests. [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M2/USAGE.md). No physical acceptance.

Scott approved the preview 29 Windows, Linux and Wasm versions and reported a successful macOS visual review. Windows pixelation was previously observed. No claim of exhaustive physical testing. M3 authorized with all four targets and M0–M2 checks mandatory.

[Contract run](https://github.com/scott1717/stavro-graphics/actions/runs/49989305085) exposed the missing sg_view API. Added ordered transforms and tests for focal invariance, mixed durations and retargeting.

## M3 · Viewport

[SDK run 49989506624](https://github.com/scott1717/stavro-graphics/actions/runs/49989506624) passed five jobs on `d590d39960de6e931454c54806fa3c906806ac45` (0.1.0-dev.1.1, ABI 1). [Lab run 49990737566](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49990737566) passed eleven jobs on `a43a6103881a61f9b6e92af48a3668690e018666`. Windows, macOS, Linux and WebAssembly passed with the same package pin.

[Private preview 35](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m3-preview-35) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M3/REPORT.md) · [Device checklist](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M3/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M3/USAGE.md)

[Initial contract failure](https://github.com/scott1717/stavro-graphics/actions/runs/49989305085). [Lab run 33](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49990268836) blocked packaging after a browser wheel timeout. Chromium delivered 20 CSS pixels at 1× and 10 at 2×. The corrected test checks the exact delivered delta at both densities. All 16 viewport frames agreed. Earlier regression checks passed.

## M4 · Vector paths

[SDK run 49992389930](https://github.com/scott1717/stavro-graphics/actions/runs/49992389930) passed five jobs on `29ee6dc93b85e18cba4d3a9518279b4d4c352e95` (0.1.0-dev.1.2, ABI 1). [Lab run 49993495152](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49993495152) passed eleven jobs on `8dad1944c466eefe33382c37b43f6dcd1ddebe92`. Windows, macOS, Linux and WebAssembly used the same package pin.

[Private preview 43](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m4-preview-43) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M4/REPORT.md) · [Device checklist](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M4/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M4/USAGE.md)

[Initial protocol failure](https://github.com/scott1717/stavro-graphics/actions/runs/49992101991). [Lab run 39](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49992838747) caught a private method at 9ea6eb13. The fix grants access only to its parent module. [Run 41](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49993001662) at 14225ba7 sampled a dash instead of its gap. The revised test checks both. Capture inspection also found cropped ellipse tips. Restoring the clip immediately after painting the grid fixed both tips, now explicitly checked. To reproduce, run Clean consumer with all targets at those revisions. Four screen hashes and desktop PDFs agreed. M0–M3 passed.

## M5 · Compositing

[SDK run 49994682581](https://github.com/scott1717/stavro-graphics/actions/runs/49994682581) passed five jobs on `fcfeb07dd72f4c52e4912f3495cf8ff9858edd35` (0.1.0-dev.1.3, ABI 1). [Lab run 49995705886](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49995705886) passed eleven jobs on `5ec7f3c378de0a977af481f1bc62b2f676aaf470`. Windows, macOS, Linux and WebAssembly passed with the same package pin.

[Private preview 49](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m5-preview-49) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5/USAGE.md)

[Initial protocol failure](https://github.com/scott1717/stavro-graphics/actions/runs/49994475772). [Lab run 47](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49995272000) at bc77e29c caught the unhandled release after pressing Move. The shared core now retains the active button pointer through release or cancellation. The handwritten label also moved clear of the reflection. All 36 layer samples agreed. M0–M4 passed.

## M5.5 · Frame pacing

[SDK run 50063727665](https://github.com/scott1717/stavro-graphics/actions/runs/50063727665) passed five jobs on `639dee5b5710e6f273fa8ddc62c32a2a80ddd424` (0.1.0-dev.1.4, ABI 1). [Lab run 50065489895](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50065489895) passed eleven jobs on `c9941593e864d50938a53966c95d9a5e770b0ec7`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 55](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m5-5-preview-55) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5.5/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5.5/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5.5/USAGE.md)

[Initial contract failure](https://github.com/scott1717/stavro-graphics/actions/runs/50063590185). [Run 53](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50064451872) passed but Windows Motion averaged about 33–34 FPS. The 2× Layers overlay run averaged 22 FPS on Windows, 43 in Chromium and 48 on Linux. The next revision used Windows refresh deadlines and a cached card including its shadow. A moving frame now needs four compositing commands before the optional overlay. The refresh fallback uses the reported monitor rate or 60 Hz. macOS uses a display link from macOS 14 and a paint-time-adjusted fallback on older systems. Linux follows the GTK frame clock. Chromium uses requestAnimationFrame. The four simulated rates passed. See the report for actual hosted interval and cost measurements.

## M6 · Nested views

[SDK run 50067473709](https://github.com/scott1717/stavro-graphics/actions/runs/50067473709) passed five jobs on `d288d13f6525f9dd26553eae4e075f5e88f63ed6` (0.1.0-dev.1.5, ABI 1). [Lab run 50068621277](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50068621277) passed eleven jobs on `35cb1632ca1efbdc53d900a68f7ad81130035726`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 59](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m6-preview-59) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M6/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M6/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M6/USAGE.md)

[Initial red test](https://github.com/scott1717/stavro-graphics/actions/runs/50067308361). The first integrated Lab run passed all eleven jobs. Verified all four application hashes against private release 59, including the web ZIP. All four proof archives and the comparison artifact matched their workflow digests. Matched all 14 frames per target and verified both idle densities.

## December 17, 2026 · Manual acceptance

On December 17, 2026, Scott approved M5.5 and M6 on Windows, macOS, Linux and WebAssembly. M5.5.04 and M6.04 are closed. Separate iPad, Pencil and device-specific measurements remain unreported.

## M7 · Page curl

[SDK run 50072893388](https://github.com/scott1717/stavro-graphics/actions/runs/50072893388) passed five jobs on `8f3497ce1aaedad96cfa7411f5a74f374c796ea3` (0.1.0-dev.1.6, ABI 1). [Lab run 50074079054](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50074079054) passed eleven jobs on `58adf7c334d0dbcdfd7323d86cab54b51f982a22`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 66](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m7-preview-66) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M7/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M7/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M7/USAGE.md)

[Initial red test](https://github.com/scott1717/stavro-graphics/actions/runs/50072630602). [First Lab build](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50073850799) caught a duplicate export. Gesture cancellation now has its own name and preserves the animation contract. The successful run measures the projected material grip. All four application archives matched release digests. The four proof artifacts and comparison artifact matched their workflow digests. 44 replay frames per target, exact render and state parity at two densities and idle checks.

## M7.04 · Manual acceptance

Scott approved M7 preview 66 on Windows, macOS, Linux and WebAssembly. M7.04 is closed. Device-specific timing and separate iPad and Pencil results remain unreported.

## M8 · Typography

[SDK run 50130292220](https://github.com/scott1717/stavro-graphics/actions/runs/50130292220) passed five jobs on `eebe88f7a692dad7f43455bf6fdcbf6872699a15` (0.1.0-dev.1.8, ABI 1). [Lab run 50130643906](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50130643906) passed eleven jobs on `b70b64abce7d98cbc77e2eeeeac49529a31db1ea`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 74](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m8-preview-74) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M8/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M8/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M8/USAGE.md)

[Initial red test](https://github.com/scott1717/stavro-graphics/actions/runs/50126288519). [SDK run 55](https://github.com/scott1717/stavro-graphics/actions/runs/50126685069) and [Lab preview 72](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50129340842) passed the initial tests. Capture review showed hairline gaps between adjacent selection cells and thin fallback text. The Lab now merges contiguous cells and preserves gaps across bidirectional runs. [SDK run 57](https://github.com/scott1717/stavro-graphics/actions/runs/50130169432) caught an incorrect font lookup while adjusting weight. The corrected version uses weight 400 for both shaping and glyph-ID outlines while preserving the baseline scalar path. All four application packages matched the private release SHA-256 digests. Both the original failed SDK contract test and the later compile failure are included in the usage ledger. 19 replay frames per target, exact render and state parity at two densities and idle checks.

## M8.04 · Manual acceptance

Scott approved M8 preview 74 on Windows, macOS, Linux and WebAssembly. M8.04 is closed. Separate hardware measurements remain unreported.

## M9 · Printing

[SDK run 50134228616](https://github.com/scott1717/stavro-graphics/actions/runs/50134228616) passed five jobs on `68e6fd968e68bc61593fc822453e6a1c28a84257` (0.1.0-dev.1.9, ABI 1). [Lab run 50136208611](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50136208611) passed eleven jobs on `699d7eae3a16db7fe67aba599e3dec5b3abd8f3f`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 80](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m9-preview-80) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9/USAGE.md)

[Initial red test](https://github.com/scott1717/stavro-graphics/actions/runs/50133990135). [Lab run 78](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50135408112) passed all three desktop hosts. The browser harness redeclared a variable and could not start, blocking comparison and packaging. The next revision corrected the scope, added notehead, stem, chord and baseline checks and moved the crescendo clear of the lyric. All four application packages matched the private release SHA-256 digests. Each published print proof also matched its release digest. Original and annotated exports reopened and matched across all targets.

## M9.5 · Public API

[SDK run 50138742869](https://github.com/scott1717/stavro-graphics/actions/runs/50138742869) passed five jobs on `0e76d7f28d5fc0404fa5da88c3c4190fe9b811c5` (0.1.0-dev.1.95, ABI 1). [Lab run 50139952660](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50139952660) passed eleven jobs on `3ad9343d1e4b1b3833101ff39daf3e8e9e6b7b3c`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 86](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m95-preview-86) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9.5/REPORT.md) · [Examples](https://github.com/scott1717/stavro-graphics-lab/tree/3ad9343d1e4b1b3833101ff39daf3e8e9e6b7b3c/shared/host/examples) · [Public API](https://github.com/scott1717/stavro-graphics/blob/0e76d7f28d5fc0404fa5da88c3c4190fe9b811c5/docs/API.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9.5/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9.5/USAGE.md)

[Missing API test](https://github.com/scott1717/stavro-graphics/actions/runs/50138268201). [Lab run 84](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50139299506) passed Windows, Linux and WebAssembly. The macOS import audit rejected nine new public functions linked by the packaged Swift binding. The revised audit permits these named symbols for the Swift host and independent examples, rejects private imports and enforces the original seven core imports. All four application packages matched the private release SHA-256 digests. Each example download and published print proof also matched its release digest. All examples matched in both RGBA states and PDF.

## M9 and M9.5 acceptance

Scott approved M9 (preview 80) and M9.5 (preview 86) on Windows, macOS, Linux and WebAssembly. M9.04 and M9.5.04 are closed. No separate printer measurements or iPad and Pencil observations were supplied with this approval.

## M10 · Performance and resources

[SDK run 50138742869](https://github.com/scott1717/stavro-graphics/actions/runs/50138742869) produced the approved 0.1.0-dev.1.95 package on `0e76d7f28d5fc0404fa5da88c3c4190fe9b811c5` (ABI 1). [Lab run 50203512938](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50203512938) passed all eleven jobs on `899f7a797a3d6e5da78e3893c2d8a97817803d41`. Windows, macOS, Linux and WebAssembly used that same SDK pin.

[Private preview 93](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m10-preview-93) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/REPORT.md) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/PROTOCOL.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/USAGE.md)

Verified all four application archives and the Book capture against the release SHA-256 digests. See the protocol and report for all three traversals and two host densities.

Scott previewed M10 on all four platforms and reported lag specifically on Windows. M10.04 remains open. [Windows investigation](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/WINDOWS.md) Preview 93 passed the hosted gates. The 2× Book probe only times an unzoomed page turn. It does not establish smooth zoomed scrolling or Curl.

## M10.04 · Windows follow-up

[SDK run 50209692979](https://github.com/scott1717/stavro-graphics/actions/runs/50209692979) passed all five jobs at `1af69384198abaae3a342ebf4ba40d74f68ac8e6` (private 0.1.0-dev.1.101, ABI 1). [Lab run 50210035282](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50210035282) passed all eleven jobs at `c4f31f1a70f1981e672f6cda1c13c74e6b24ccd8`. Windows, macOS, Linux and WebAssembly used the same pinned SDK. Verified the four application archive digests against [preview 99](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m10-preview-99).

[Windows comparison](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/WINDOWS.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/USAGE.md)

M0–M9.5 approved. Scott reported Windows lag in preview 93. M10.04 remains open for the physical retest on the affected PC and confirmation of platform performance. No iPad or Pencil results supplied. Keep M11 queued. Next compare preview 99 with 93 at the same Windows display settings. Check Book Tour, zoomed scrolling, ink and Curl separately. Record the action, scale, refresh, input and F overlay if any lag remains.

## M10.5 · Hybrid rendering

[Private M10.5 preview 106](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m105-preview-106) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50214202277) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50214691803) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/REPORT.md) · [Device checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/USAGE.md)

SDK 0.1.0-dev.1.106, ABI 1, `19dddde230e2defde7661926d6357b95cc57bdaf`. Lab `5e22cb7e1e132ecbc65f57a5907a7c6d2ad7996e`. All five SDK jobs and all eleven consumer jobs passed. Verified the four packaged application digests against the release. The SDK defaults to CPU. Interactive Lab launches request automatic selection. F shows timing, mode and adapter. G switches between CPU and automatic. H cycles the meter target.

## M10.6.01

[M10.6 preview 111](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m106-preview-111) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50226311303) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50226788659) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6/REPORT.md) · [Checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6/USAGE.md)

[Red consumer](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50225898282) rejected the old contract. [Initial SDK](https://github.com/scott1717/stavro-graphics/actions/runs/50226177047) failed on a test import. Corrected the parent module path.  All final jobs passed including the negative dependency, identity and digest tests. See the report for per-platform limits.

## M10.6.02

[M10.6.02 preview 118](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m106-preview-118) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50227938264) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50228851508) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.02/REPORT.md) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.02/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.02/USAGE.md)

[Expected consumer failure](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50227755463) rejected the old SDK at sg_surface_budget. [First host run](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50228488210) exposed incorrect bottom row offsets in the test. Corrected the harnesses and reran the same package with unchanged tolerances. All final jobs passed including package checks, unchanged import limits, public cache tests, clipping, scaling and partial replacement.

## M10.6.03

[M10.6.03 preview 123](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m106-preview-123) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50231160865) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50231622050) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.03/REPORT.md) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.03/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.03/USAGE.md)

[Expected consumer failure](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50231069568) rejected the old SDK at sg_surface_pixels. All final jobs passed including package checks, seven unchanged core imports, five required native surface calls, resize, loss injection and recovery.

## M10.7

[M10.7 preview 128](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m107-preview-128) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50233909242) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50235269285) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.7/REPORT.md) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.7/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.7/USAGE.md)

[Expected failure](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50233526786) rejected the previous package.  The hosted applications presented through Direct3D 12 on Microsoft Basic Render Driver, Metal on Apple Paravirtual device and Vulkan on llvmpipe. Vulkan matched CPU pixels at both densities. All three recovered to CPU after destination invalidation. WebGL2 passed. No physical GPU speedup established.

## 2026-12-18 · Build acceptance through M10.7

Scott approved all outstanding builds through M10.7 on 2026-12-18, including [preview 128](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m107-preview-128). He visually confirmed GPU involvement in some drawing. This closes build acceptance for M10.04, M10.5.04, M10.6.04 and M10.7.04. No specific adapter, platform, display density or measured speedup was reported. Preserve the outstanding device checks and performance budgets for M10.9.

The approval applies to the existing builds. No new automated run or benchmark was performed for this entry.

## M10.8.01–04

[M10.8 preview 138](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m108-preview-138) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50285455172) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50286976185) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.8/REPORT.md) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.8/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.8/USAGE.md)

[Expected failure](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50282849883) rejected the M10.7 package at loadPresentation. [Initial run](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50284178694) lost the expected WebGL2 context during recovery. [Instrumented rerun](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50284823793) exposed a blit feedback loop and early CPU fallback. The revised SDK draws a sampled quad on the recovery path. The final run exercised browser selection, startup fallback, device and context loss, clipped zoom, pixel parity, transfer counters and pause. All four consumer targets passed. See the linked report for conditions.


## M10.9 · Preview 143

[M10.9 preview 143](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m109-preview-143) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50314209585) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/PROTOCOL.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/USAGE.md)

Run 141 stopped on Windows and macOS when the benchmark could not obtain the required drawing size. Linux and web host checks passed. Adjusted only benchmark sizing on the two affected systems and preserved the exact-size gate. Run 143 passed all eleven jobs and all existing M10 limits. At 2×, automatic frame-start spacing p95 reached 31.77 ms on Windows and 149.74 ms on macOS despite sub-2 ms p95 submissions. Both CPU controls also showed long intervals. These gaps include the benchmark sleep, event processing and runner scheduling. Check pacing on physical devices before drawing conclusions about the ordinary editor or acceleration. The runners used software or virtual adapters.


## M10.95 · Preview 148

[M10.95 preview 148](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1095-preview-148) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50317173157) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROTOCOL.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/USAGE.md)

Run 146 passed the web host and stopped on all desktops when the linked-symbol check rejected two convenience calls. Switched to the existing allowed put and blit calls. No import exceptions. Run 148 passed all 11 jobs and every existing M10 gate. The desktop Book dispatch samples were lower with live presentation, while web rose from 14.4 to 18.3 ms at 1× and 20.3 to 22.3 ms at 2×. Windows and Linux sampled RSS increased at both densities. The web workloads differ before the Book turn, so Wasm allocations cannot establish a memory saving. The adapters were virtual or software. Keep the live editor opt-in until device evidence is available.


## M10.95.03 · Preview 151

[M10.95.03 preview 151](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1095-preview-151) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50320560166) · [Method](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE_RESULTS.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE_USAGE.md)

Run 151 passed all eleven jobs. At 2× the changed tiles accounted for 1.09% of the full image bytes for pen input, 2.72% for text selection, 5.45% for motion, 56.44% for page turns and 93.68% for zoom. Repeated still frames changed no pixels. Each actual store still used 3.21 MiB. On the Windows software DX12 driver, 2× pen medians were 4.58 ms drawing, 0.58 ms storing and 131.65 ms for the blit and present call. The CPU control took 2.38 ms for the last stage. The desktop profile submits back-to-back and can include driver waits. This is a throughput stress result, separate from the paced Book test and the live editor dispatch sample. It does not identify the cause of lag on a physical PC. The browser instead showed 6.5 ms median CPU pen drawing and 0.2 ms synchronous submission, which excludes asynchronous execution.


## M10.96.01 · Preview 154

[M10.96.01 preview 154](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m109601-preview-154) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50323982519) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50325514366) · [Controls](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/REGIONS.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/USAGE.md)

The complete Views comparison matched every pixel across 15 poses at both densities on four targets. Placing the note used two rectangles, 10,816 of 210,600 pixels at 1× and 43,264 of 842,400 at 2×. Its cached content was rasterized once. Idle recomposition touched zero pixels. Whole-group movement triggered full fallback. The mixed live replays avoided 60.9–67.8% of logical full-image bytes. Latency was mixed, including 30.057 ms live versus 7.49 ms standard for one 2× Book turn on virtual Metal. Retest on hardware before drawing conclusions or changing defaults.

## M10.97.01 · Painter contours passed automation, manual verification open

[Preview 157](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m109701-preview-157) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50331604622) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50333367312)

SDK 0.1.0-dev.1.114, ABI 1, `0b93b085926c28256de7f259aea66edd0e57366a`. Lab `36a18c5148614c963d2cdeb8219a792870b01a21`. All five SDK jobs and eleven Lab jobs passed.

On 2026-12-18 Windows and Linux ran C and C++, macOS also ran Swift and Chromium/Wasm ran TypeScript. Identical before and after RGBA hashes across implementations for each state. Matching vector PDF SHA-256 79bdf8233eb48dd506e217b830aae49e585178f54531b5b986c60c6c857581d4. Pixel probes, PDF comparison, boundary audit and native symbol checks passed. Verified release digests for all four apps, example PNG and source ZIP against Actions artifacts and the PDF against the comparison report. No device approval inferred.

## M10.97.02–07 · Combined automation passed, manual review open

[Preview 160](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1097-preview-160) · [SDK run](https://github.com/scott1717/stavro-graphics/actions/runs/50336395144) · [Lab run](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50338389729) · [Coverage and examples](https://github.com/scott1717/stavro-graphics-lab/tree/38ab0b2424a8606c55d8ebda36028689d73f282b/shared/host/examples)

SDK 0.1.0-dev.1.115, ABI 1, `3d0e12dcab802ab0970104215cff461a0d7416fe`. Lab `38ab0b2424a8606c55d8ebda36028689d73f282b`. All five SDK and eleven Lab jobs passed on Windows, macOS, Linux and Chromium/Wasm.

The packaged C++ (three native hosts), Swift (macOS) and TypeScript (web) fold frame matched SHA-256 e62084c968d74eb2cb57dd6479acc0e3d3df2594752dc74448bf9d87b73e632d. The test exercises two distinct animation samples, a cached layer, paths and clips, images, ink, text and a moved child with partial vs full output equality and smaller damage. Browser interaction exercised a scheduled fold. Existing before/after and PDF hashes matched preview 157. Rejection tests, package checks and native import checks passed. Verified four application release digests, fold and sheet PNGs and examples ZIP against private Actions artifacts, plus the PDF digest against the comparison report. The original Lab core remains a low-level regression consumer.
