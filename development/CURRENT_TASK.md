## M11.66

The SDK validates the commercial public surface and scans packaged binaries on six platforms. The private Developer package stays pinned separately. The desktop overlay and producer diagnostics remain opt-in.

## M11.65 · Unified Developer diagnostics on integration

Manual verification of the integration host remains open. Leave main unchanged.

## M11.64 · Six-platform Graphics validation

Review branch validation/m11-64. M11.64.07 human verification and parent integration are pending. Keep release pins unchanged.

## M11.63 · macOS diagnostics approved

Scott approved M11.63 on macOS. Keep commercial pins unchanged.

## M11.61 · Public animation spans

Scott approved M11.60 on macOS. The macOS-only M11.61 SDK candidate is available for consumer review. Keep manual verification open and release dependencies unchanged.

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

Physical hardware verification is open. Extract the ZIP, run StavroDX12.exe and review Log.txt. The probe records public return values and available wgpu diagnostics. Raw driver HRESULTs may be unavailable. Check the selected adapter before interpreting a successful draw. Existing acceptance items remain open.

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

# M10.97.02–07 · Combined automation passed, manual review open

[Preview 160](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1097-preview-160) · [SDK run](https://github.com/scott1717/stavro-graphics/actions/runs/50336395144) · [Lab run](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50338389729) · [Coverage and examples](https://github.com/scott1717/stavro-graphics-lab/tree/38ab0b2424a8606c55d8ebda36028689d73f282b/shared/host/examples)

SDK 0.1.0-dev.1.115, ABI 1, `3d0e12dcab802ab0970104215cff461a0d7416fe`. Lab `38ab0b2424a8606c55d8ebda36028689d73f282b`. All five SDK and eleven Lab jobs passed on Windows, macOS, Linux and Chromium/Wasm.

Keep manual acceptance and all prior device checks open. Scott will discuss M11 separately. No promotion.

# M10.97.01 · Painter contours passed automation, manual verification open

[Preview 157](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m109701-preview-157) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50331604622) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50333367312)

SDK 0.1.0-dev.1.114, ABI 1, `0b93b085926c28256de7f259aea66edd0e57366a`. Lab `36a18c5148614c963d2cdeb8219a792870b01a21`. All five SDK jobs and eleven Lab jobs passed.

Next is M10.97.02, scoped transforms and clipping, reusable paths, gradient brushes and pen styles. See development/BACKLOG.md. Preserve all earlier manual checks. Keep M11 queued.

# M10.96.01 · Regional rendering, physical verification open

[M10.96.01 preview 154](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m109601-preview-154) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50323982519) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50325514366) · [Controls](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/REGIONS.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/USAGE.md)

SDK 0.1.0-dev.1.113, ABI 1, `19b896e8ee5dadf1a2b033df5b7f323a7e7f7a5a`. Lab `4804c37e6cba33e862cd7d36661774f02e235110`. All five SDK and eleven Lab jobs passed on the final candidates. All four private application digests verified.

Use F8 on desktop or Open live editor on web. Select Views, drag the note and draw in Sketch. F shows statistics, F9 outlines texture updates, G switches presentation to CPU. See the [SDK regional contract](https://github.com/scott1717/stavro-graphics/blob/m0/architecture/docs/API.md). The public API gained additive operations. Scheduling and presentation remain host-owned.

Keep M10.8.05, M10.9.04–05, physical M10.95.03, M10.95.04 and M10.96.01 manual verification open. Verify on named devices, including the Windows PC with lag, before adopting defaults. Recheck private origins, both working trees, pins and runs on resume. M11 stays queued.

## M10.95.03 · Hosted profile complete, device comparison pending

[M10.95.03 preview 151](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1095-preview-151) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50320560166) · [Method](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE_RESULTS.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE_USAGE.md)

Lab `51395ebf33e9e7fb9848f27cb83b03635a55ca32` passed all eleven jobs. All four private application digests verified. SDK 0.1.0-dev.1.112 ABI 1 remains pinned at `f724cfeab3024aab6d67718bc24b3b68fdba4129`. The SDK interface, host scheduling and default editor are unchanged.

Prioritize a physical Windows comparison of back-to-back submissions and paced presentation. Evaluate SDK-side partial updates for localized ink and text first. Zoom changed most tiles, so measure retained transforms separately. Keep the reference path and opt-in behavior until hardware evidence justifies a change.

Run --benchmark or select Run Book benchmark. Collect three independent results per named reference device. Include the affected Windows PC and agree budgets before physical comparison. M10.8.05, M10.9.04–05, the physical part of M10.95.03 and M10.95.04 remain open. Keep M11 queued. Verify both checkouts and Actions before resuming.

## M10.95 · Live editor preview, defaults unchanged

[M10.95 preview 148](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1095-preview-148) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50317173157) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROTOCOL.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/USAGE.md)

All eleven Lab jobs passed on `6b4093a087cf38d7710ff7a41e06afa1a5c9ea43`. Verified all four application digests. Reused the pinned binary interface from SDK 0.1.0-dev.1.112, ABI 1, `f724cfeab3024aab6d67718bc24b3b68fdba4129`. No SDK code or pin changes.

Press F8 on desktop or choose Open live editor on web. G switches to CPU. Check the title or browser link for presentation and use F for drawing statistics. Source rasterization is still hybrid. Keep M10.8.05, M10.9.04 and M10.9.05 open. Verify both private heads, Actions and the SDK pin on resume. M11 stays queued.

## M10.9 · Hosted benchmark complete, physical review open

[M10.9 preview 143](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m109-preview-143) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50314209585) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/PROTOCOL.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/USAGE.md)

All eleven Lab jobs passed on `00334893c3f4f0f603cd9098847a8e1ee8c7b735`. Verified all four application digests. Reused the pinned binary interface from SDK 0.1.0-dev.1.112, ABI 1, `f724cfeab3024aab6d67718bc24b3b68fdba4129`. No SDK code or pin changes.

Run desktop with --benchmark from a fresh writable directory or select Run Book benchmark on web. Collect the JSON for each named reference device, including the Windows PC with lag. Confirm physical budgets, visual results, idle, latency, memory and real recovery. Keep M10.8.05 open independently. Builds through M10.7 are approved. M10.95 and M11 remain queued. Recheck both private origins, working trees, pins and Actions on resume.

## M10.8 · Browser presentation

[M10.8 preview 138](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m108-preview-138) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50285455172) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50286976185) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.8/REPORT.md) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.8/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.8/USAGE.md)

SDK 0.1.0-dev.1.112, ABI 1, `f724cfeab3024aab6d67718bc24b3b68fdba4129`. Lab `1b5ffe7a24b8abe41bc716e036a064c9d86931c0`. Five SDK and eleven Lab jobs passed. Verified the four application digests against the private preview.

In the browser select Book, Inspect retained frame and Play. Read the backend and adapter in the dialog. Compare ?renderer=webgl2 and ?renderer=cpu. Ordinary editing stays on its earlier path. M10.8.05 awaits physical review. Builds through M10.7 remain approved.

M10.9 measures physical performance. M10.95 applies the results to full GPU integration before M11. Keep the compiled SDK boundary, host scheduling and four-target regressions. Check working trees, origins, pins, Actions and device feedback on resume.

## Builds approved through M10.7

Scott approved all outstanding builds through M10.7 on 2026-12-18, including [preview 128](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m107-preview-128). He visually confirmed GPU involvement in some drawing. This closes build acceptance for M10.04, M10.5.04, M10.6.04 and M10.7.04. No specific adapter, platform, display density or measured speedup was reported. Preserve the outstanding device checks and performance budgets for M10.9.

[M10.7 preview 128](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m107-preview-128) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50233909242) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50235269285) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.7/REPORT.md) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.7/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.7/USAGE.md)

SDK 0.1.0-dev.1.110, ABI 1, `bed4941f55b0f148d49c7ec8ae72c2b933aa81cb`. Lab `17057768f07afa8a80115560616e13e92259d1a2`. All five SDK and eleven consumer jobs passed. Verified four application digests against the private preview.

The hosted applications presented through Direct3D 12 on Microsoft Basic Render Driver, Metal on Apple Paravirtual device and Vulkan on llvmpipe. Vulkan matched CPU pixels at both densities. All three recovered to CPU after destination invalidation. WebGL2 passed. No physical GPU speedup established.

Press V in the desktop Lab. G cycles CPU, GL and platform preference. Check the title for the actual adapter. The core still uses its original seven entry points. The ordinary editing path is unchanged.

## Prior checkpoint · M10.6.03

[M10.6.03 preview 123](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m106-preview-123) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50231160865) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50231622050) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.03/REPORT.md) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.03/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.03/USAGE.md)

SDK 0.1.0-dev.1.109, ABI 1, `96648f08ea66287a777deec01a0fdc19643b663a`. Lab `ab85b37d230000c21848c115019de733fd2b7e9f`. Five SDK jobs and eleven consumer jobs passed. Verified the four private application archive digests.

Press V in the desktop Lab to open an animated Book comparison window. Space pauses, G changes GL preference and Escape closes. On web choose Inspect retained frame and Play. These are opt-in demonstrations. Ordinary Lab rendering is unchanged. No hardware acceleration or speedup claims.

The next task at this checkpoint was M10.6.04 for physical verification at both densities. Leave scheduling and swap in the host. Keep the SDK and Lab separate. M10.04 and M10.5.04 are open. M10.7–M10.9 planned, M11 queued. Scott reported macOS CPU on preview 106. Resume with both remotes, working trees, pins, runs and any device feedback.

## Prior checkpoint · M10.6.02

[M10.6.02 preview 118](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m106-preview-118) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50227938264) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50228851508) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.02/REPORT.md) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.02/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6.02/USAGE.md)

SDK 0.1.0-dev.1.108, ABI 1, `512770680ee4468d419f4890b2735236c3bed53d`. Lab `9f9754aa181cb0c56a509dc7a7617b2410614623`. Five SDK jobs and eleven consumer jobs passed. Verified the four private application archive digests.

The browser viewer offers an optional corner marker. Layer replacement, eviction and selective removal passed at both densities. The desktop tests use GL on Linux and raster on Windows and macOS. Browser tests use WebGL2. No physical GPU or speedup claims.

The next task at this checkpoint was M10.6.03 for interactive desktop destinations, dynamic frames and transfer measurements. Leave scheduling and swap in the host. Keep the SDK and Lab separate. M10.04 and M10.5.04 are open. M10.7–M10.9 planned, M11 queued. Scott reported macOS CPU on preview 106. Resume with both remotes, working trees, pins, runs and any device feedback.

## Prior checkpoint · M10.6.01

[M10.6 preview 111](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m106-preview-111) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50226311303) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50226788659) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6/REPORT.md) · [Checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6/USAGE.md)

SDK 0.1.0-dev.1.107, ABI 1, `30d019e4bf7f091e951be6c6e560cd80a25b7ac9`. Lab `6dbb5302a16e69dae029259a2559d74d2f9e09b4`. All five SDK and eleven Lab jobs passed. Matched the private app archives to the release digests.

Use **Inspect retained frame** in the web Lab to zoom a snapshot. This tests one opaque source. Normal Lab rendering is unchanged. Linux and web used GL diagnostics. Windows and macOS used the raster control. No physical acceleration or speedup established.

At this checkpoint the plan was to continue M10.6 with resident layers, bounded eviction and invalidation, scaled pixel checks and interactive desktop destinations. Keep timing, window ownership and presentation in the host. M10.7–M10.9 remain planned. M11 queued. M0–M9.5 approved. M10.04 and M10.5.04 remain open. Scott observed CPU on macOS in preview 106. Resume by checking both working trees, private remotes, pins, runs and device feedback.

## Prior checkpoint

[Private M10.5 preview 106](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m105-preview-106) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50214202277) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50214691803) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/REPORT.md) · [Device checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/USAGE.md)

SDK 0.1.0-dev.1.106, ABI 1, `19dddde230e2defde7661926d6357b95cc57bdaf`. Lab `5e22cb7e1e132ecbc65f57a5907a7c6d2ad7996e`. All five SDK jobs and all eleven consumer jobs passed. Verified the four packaged application digests against the release. The SDK defaults to CPU. Interactive Lab launches request automatic selection. F shows timing, mode and adapter. G switches between CPU and automatic. H cycles the meter target.

Scott reported some improvement on Windows with M10 preview 99. M0–M9.5 approved. M10.04 and M10.5 physical checks remain open. Compare automatic with CPU during zoomed Book interactions and while dragging Curl on real hardware. Record OS, scale, input, adapter, timing, visual differences and any remaining stalls. iPad Safari and Pencil remain unverified. Keep M11 queued.

Resume on m0/architecture. Run `git status -sb && git log -1 --oneline` in both checkouts, verify private origins, SDK pin, Actions results and any device feedback.

## Previous checkpoint · M10

[SDK run 50209692979](https://github.com/scott1717/stavro-graphics/actions/runs/50209692979) passed all five jobs at `1af69384198abaae3a342ebf4ba40d74f68ac8e6` (private 0.1.0-dev.1.101, ABI 1). [Lab run 50210035282](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50210035282) passed all eleven jobs at `c4f31f1a70f1981e672f6cda1c13c74e6b24ccd8`. Windows, macOS, Linux and WebAssembly used the same pinned SDK. Verified the four application archive digests against [preview 99](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m10-preview-99).

[Windows comparison](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/WINDOWS.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/USAGE.md)

M0–M9.5 approved. Scott reported Windows lag in preview 93. M10.04 remains open for the physical retest on the affected PC and confirmation of platform performance. No iPad or Pencil results supplied. Keep M11 queued. Next compare preview 99 with 93 at the same Windows display settings. Check Book Tour, zoomed scrolling, ink and Curl separately. Record the action, scale, refresh, input and F overlay if any lag remains.

Resume on m0/architecture. Verify private origins, both working trees, candidate pin and pending runs before edits.

## Prior baseline · preview 93

[SDK run 50138742869](https://github.com/scott1717/stavro-graphics/actions/runs/50138742869) produced the approved 0.1.0-dev.1.95 package on `0e76d7f28d5fc0404fa5da88c3c4190fe9b811c5` (ABI 1). [Lab run 50203512938](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50203512938) passed all eleven jobs on `899f7a797a3d6e5da78e3893c2d8a97817803d41`. Windows, macOS, Linux and WebAssembly used that same SDK pin.

[Private preview 93](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m10-preview-93) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/REPORT.md) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/PROTOCOL.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/USAGE.md)

M0–M9.5 approved. M10.01–03 passed hosted checks. Scott previewed M10 on all four platforms and reported lag specifically on Windows. M10.04 remains open. [Windows investigation](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/WINDOWS.md) Physical timing and iPad/Pencil measurements remain unreported. M11 stays queued. Next run `git status -sb && git log -1 --oneline` on m0/architecture in both repositories. Check the private origins and pin, isolate the affected Windows interaction and display scale, then compare frame gaps, draw and presentation times before retesting on the affected machine.

Starting points were 9f07728 SDK and 984f3d7 Lab. See the Lab folio module, host tools, replay and evidence/M10. Working directory at checkpoint was `/Users/scottschampers/Documents/Codex/2026-12-16/i-am/work/stavro-graphics`.

## Previous checkpoint

[SDK run 50138742869](https://github.com/scott1717/stavro-graphics/actions/runs/50138742869) passed five jobs on `0e76d7f28d5fc0404fa5da88c3c4190fe9b811c5` (0.1.0-dev.1.95, ABI 1). [Lab run 50139952660](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50139952660) passed eleven jobs on `3ad9343d1e4b1b3833101ff39daf3e8e9e6b7b3c`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 86](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m95-preview-86) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9.5/REPORT.md) · [Examples](https://github.com/scott1717/stavro-graphics-lab/tree/3ad9343d1e4b1b3833101ff39daf3e8e9e6b7b3c/shared/host/examples) · [Public API](https://github.com/scott1717/stavro-graphics/blob/0e76d7f28d5fc0404fa5da88c3c4190fe9b811c5/docs/API.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9.5/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9.5/USAGE.md)

Scott approved M9 (preview 80) and M9.5 (preview 86) on Windows, macOS, Linux and WebAssembly. M9.04 and M9.5.04 are closed. No separate printer measurements or iPad and Pencil observations were supplied with this approval.

Scott authorized M10. The plan was to run the four-target Clean consumer workflow using the approved M9.5 package and the [predeclared protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/PROTOCOL.md). Physical verification remains separate. M11 queued.

## Previous M9 checkpoint

[SDK run 50134228616](https://github.com/scott1717/stavro-graphics/actions/runs/50134228616) passed five jobs on `68e6fd968e68bc61593fc822453e6a1c28a84257` (0.1.0-dev.1.9, ABI 1). [Lab run 50136208611](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50136208611) passed eleven jobs on `699d7eae3a16db7fe67aba599e3dec5b3abd8f3f`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 80](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m9-preview-80) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M9/USAGE.md)

M9.01–03 passed automation. M9.04 awaits Scott’s review. Scott approved M0 through M8 on all four platforms. Individual iPad, Pencil and device measurements remain unreported. Keep M9.5 and M10 queued.

Next run `git status -sb && git log -1 --oneline` in both repositories. Check private origins, the package pin and run results. Record actual-size print results using the manual checklist.

## M8 · Previous checkpoint

[SDK run 50130292220](https://github.com/scott1717/stavro-graphics/actions/runs/50130292220) passed five jobs on `eebe88f7a692dad7f43455bf6fdcbf6872699a15` (0.1.0-dev.1.8, ABI 1). [Lab run 50130643906](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50130643906) passed eleven jobs on `b70b64abce7d98cbc77e2eeeeac49529a31db1ea`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 74](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m8-preview-74) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M8/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M8/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M8/USAGE.md)

M8.01–03 passed automation. Scott approved M8 preview 74 on Windows, macOS, Linux and WebAssembly. M8.04 is closed. Scott approved M0 through M7 on all four platforms. Individual iPad, Pencil and device measurements remain unreported. M9 authorized via Actions at this checkpoint. M9.5 stays queued.

Next run `git status -sb && git log -1 --oneline` in both repositories. Check private origins, the package pin and run results. Verify four-target page exports before requesting a physical overlay.

## M7 · Previous checkpoint

[SDK run 50072893388](https://github.com/scott1717/stavro-graphics/actions/runs/50072893388) passed five jobs on `8f3497ce1aaedad96cfa7411f5a74f374c796ea3` (0.1.0-dev.1.6, ABI 1). [Lab run 50074079054](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50074079054) passed eleven jobs on `58adf7c334d0dbcdfd7323d86cab54b51f982a22`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 66](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m7-preview-66) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M7/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M7/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M7/USAGE.md)

M7.01–03 passed automation. Scott approved M7 preview 66 on Windows, macOS, Linux and WebAssembly. M7.04 is closed. Individual iPad, Pencil and device measurements remain unreported. M8 authorized via Actions at this checkpoint.

Next run `git status -sb && git log -1 --oneline` in both repositories. Check private origins, the package pin and run results. After authorization, review M8 text measurement and caret requirements before implementation.

## M6 · Previous checkpoint

[SDK run 50067473709](https://github.com/scott1717/stavro-graphics/actions/runs/50067473709) passed five jobs on `d288d13f6525f9dd26553eae4e075f5e88f63ed6` (0.1.0-dev.1.5, ABI 1). [Lab run 50068621277](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50068621277) passed eleven jobs on `35cb1632ca1efbdc53d900a68f7ad81130035726`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 59](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m6-preview-59) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M6/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M6/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M6/USAGE.md)

On December 17, 2026, Scott approved M5.5 and M6 on Windows, macOS, Linux and WebAssembly. M5.5.04 and M6.04 are closed. Separate iPad, Pencil and device-specific measurements remain unreported. M7 authorized via Actions at this checkpoint.

Next run `git status -sb && git log -1 --oneline` in both repositories. Verify private origins, Lab pin and Actions results, then review the M7 requirements before implementation.

## Previous checkpoints

# M5.5.04 · Review frame pacing on devices

[SDK run 50063727665](https://github.com/scott1717/stavro-graphics/actions/runs/50063727665) passed five jobs on `639dee5b5710e6f273fa8ddc62c32a2a80ddd424` (0.1.0-dev.1.4, ABI 1). [Lab run 50065489895](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50065489895) passed eleven jobs on `c9941593e864d50938a53966c95d9a5e770b0ec7`. Windows, macOS, Linux and WebAssembly used the same private SDK pin.

[Private preview 55](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m5-5-preview-55) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5.5/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5.5/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5.5/USAGE.md)

Scott approved the M0–M5 previews and reported slight stutter. Individual device measurements remain unverified. Next run `git status -sb && git log -1 --oneline` in both repositories, verify private origins, pin and runs, then collect results with F off and on. M6 engineering authorized.

## Historical checkpoints

# M5.04 · Review layer compositing on devices

[SDK run 49994682581](https://github.com/scott1717/stavro-graphics/actions/runs/49994682581) passed five jobs on `fcfeb07dd72f4c52e4912f3495cf8ff9858edd35` (0.1.0-dev.1.3, ABI 1). [Lab run 49995705886](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49995705886) passed eleven jobs on `5ec7f3c378de0a977af481f1bc62b2f676aaf470`. Windows, macOS, Linux and WebAssembly passed with the same package pin.

[Private preview 49](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m5-preview-49) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5/REPORT.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5/USAGE.md)

Next run `git status -sb && git log -1 --oneline` in both repositories, verify origins, pin and runs, then collect physical observations. M0.17, M1.05, M2.05, M3.04, M4.04 and M5.04 remain open. M6 is queued.

# M4.04 · Review vector studies on devices

[SDK run 49992389930](https://github.com/scott1717/stavro-graphics/actions/runs/49992389930) passed five jobs on `29ee6dc93b85e18cba4d3a9518279b4d4c352e95` (0.1.0-dev.1.2, ABI 1). [Lab run 49993495152](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49993495152) passed eleven jobs on `8dad1944c466eefe33382c37b43f6dcd1ddebe92`. Windows, macOS, Linux and WebAssembly used the same package pin.

[Private preview 43](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m4-preview-43) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M4/REPORT.md) · [Device checklist](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M4/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M4/USAGE.md)

Next run `git status -sb && git log -1 --oneline` in both repositories, verify private origins, pin and runs, then collect physical results. M0.17, M1.05, M2.05, M3.04 and M4.04 remain open. M5 authorized.

# M3.04 · Review viewport on devices

[SDK run 49989506624](https://github.com/scott1717/stavro-graphics/actions/runs/49989506624) passed five jobs on `d590d39960de6e931454c54806fa3c906806ac45` (0.1.0-dev.1.1, ABI 1). [Lab run 49990737566](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49990737566) passed eleven jobs on `a43a6103881a61f9b6e92af48a3668690e018666`. Windows, macOS, Linux and WebAssembly passed with the same package pin.

[Private preview 35](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m3-preview-35) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M3/REPORT.md) · [Device checklist](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M3/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M3/USAGE.md)

Next run `git status -sb && git log -1 --oneline` in both repositories, verify origins, pin and Actions results, then record physical observations. M0.17, M1.05, M2.05 and M3.04 remain open. M4 authorized.

Scott approved Windows, Linux and WebAssembly on preview 29 and reported a successful macOS visual review. No additional hardware results inferred. Preserve the earlier device checklists.

# M2.05 · Verify physical playback and drag handoff

[Lab run 49898699755](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49898699755) passed all eleven jobs. Lab [`c66f3838dca90af45951ba63fa2b29160d219eb7`](https://github.com/scott1717/stavro-graphics-lab/commit/c66f3838dca90af45951ba63fa2b29160d219eb7) consumed SDK 0.1.0-dev.1.0, ABI 1, `5c466eac44a035596e7b425164c3f918fea9c466`. [Private preview 29](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m2-preview-29) · [M2 results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M2/REPORT.md)

Start by verifying both private origins, the working trees and pending runs. Collect [device observations](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M2/MANUAL.md). Resolve any discrepancies through public tests and rerun all three suites across all four targets. Keep M0.17, M1.05 and M2.05 pending. No milestone has been accepted. M3 engineering authorized.

## M1.05 · Physical pen and touch review

[Lab run 49894113487](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49894113487) passed all eleven jobs. Lab [`8f9956c50bd50c6edaa251ea161ce1ea02e5bd4c`](https://github.com/scott1717/stavro-graphics-lab/commit/8f9956c50bd50c6edaa251ea161ce1ea02e5bd4c) used SDK 0.1.0-dev.0.3, ABI 1, `4a47659a9aac6a0fe6854df155a1382466b952b3`. [Private preview 23](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1-preview-23) · [M1 results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M1/REPORT.md)

Verify the tested revisions, private origins and runs before resuming. Collect [device observations](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M1/MANUAL.md) including pen feel, touch, pressure, palm rejection and capture loss. Review the 3,800-sample in-memory limit and highlighter overlap on real devices. Route any rendering gaps through a failing public test. Rerun both suites across all targets after changes. Keep both manual gates open and M4 queued.

## M0.17 · Verify the tested preview on devices

Branch `m0/architecture`. Tested Lab `3ee462ab57d9af812ce4a01f53e7c7c94883db88`. SDK `3eedeab25801e9944e2df482b6cf62672fabb29f`. Later documentation commits do not change this pair.

Check both private branches and outstanding runs. Use [preview 14](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m0-preview-14) and the [manual checklist](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M0/MANUAL.md). Collect IDE launch, display, input and desktop PDF observations. Record any gaps or failures. Reproduce a missing public capability with a failing contract test before editing the SDK. Any changed candidate needs a fresh four-target run. Retain the previous reference pending explicit acceptance.
