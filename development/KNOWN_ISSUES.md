## M11.66

GitHub cannot enforce private branch protection on the current plan. Use the documented promotion checks.

## M11.65 · Unified Developer diagnostics on integration

Hosted runners do not establish hardware frame rates. The three-channel overlay is desktop-only. Browser and mobile hosts retain application damage outlines.

## M11.64 · Six-platform Graphics validation

WebAssembly excludes the native retained mesh implementation. Browser presentation can patch and draw rectangular layers. A retained browser batch implementation with texture reuse, device loss handling and pixel comparisons is separate work. Mobile overlays are outside this desktop diagnostic build. Geometry bounds can exceed changed pixels.

## M11.63 · Diagnostic limitations

Only macOS is enabled. Mesh bounds describe changed triangles, not exact fragment coverage. Initial and reconfigured overlays may cover the full destination.

## M11.61 · Coverage

Only the macOS arm64 candidate was built. C and C++ have new entry points. Other language bindings and targets remain unverified.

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

Physical W03 pan and turn capture completed. Software CI and prior hardware initialization evidence do not establish hardware frame cost.

## M11.55.W01 · Windows DX12 probe

Physical hardware verification is open. Extract the ZIP, run StavroDX12.exe and review Log.txt. The probe records public return values and available wgpu diagnostics. Raw driver HRESULTs may be unavailable. Check the selected adapter before interpreting a successful draw. Existing acceptance items remain open.

## M11.5 manual checks open

Retained host times improved on Linux, the iPad simulator and the Android emulator. The Mac and Windows CI runs were slower. Windows, Linux and Android used software adapters. Metal timestamps were unavailable. Browser raster, text, paths and ordinary regional work remain on CPU. Mobile Lab checks are headless. Check actual device timing, page seams, diagonal curls in both directions, CPU fallback and lifecycle recovery manually.

## Mobile acceptance remains open

All 20 release file digests matched CI. The iPad simulator reported Metal and the Android emulator reported Vulkan through SwiftShader. Both captures show Verse page 2 with extra space around the centered 16:9 surface. Android retained page 2 after backgrounding, rotation and Activity recreation. Verify split screen, pressure, stylus and touch input, device loss and real hardware performance manually. The iOS device build needs Apple signing and provisioning. Android uses a temporary debug key.

# Outstanding verification

Scott approved all outstanding builds through M10.7 on 2026-12-18, including [preview 128](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m107-preview-128). He visually confirmed GPU involvement in some drawing. This closes build acceptance for M10.04, M10.5.04, M10.6.04 and M10.7.04. No specific adapter, platform, display density or measured speedup was reported. Preserve the outstanding device checks and performance budgets for M10.9. Earlier entries reflect the status at their checkpoints.

- The local Git client lacks an HTTPS login. Use the authenticated connector for object transfer and check exact tree and commit IDs. No credential belongs in this checkout.
- Workflow writes succeeded. Private package read has been granted to Lab Actions. A clean four-platform consumer run passed. The personal connector sees both repositories. A clean downstream job must have no SDK credentials or source cache.
- GitHub Free was observed. No server-side private branch protection is configured. The account Actions budget is set. Stop enforcement remains unverified. Leave billing untouched. Report any controls that cannot be enforced.
- No live desktop, physical input or printer results. Record device, OS, scale, refresh rate and renderer for every applicable physical check. Hardware access is required before acceptance.

## M1 preview

M0.17 and M1.05 require device access. Ink is transient, limited to 3,800 samples per sheet, with whole-stroke erasure. Preview 20 darkened highlighter joins. The continuous-coverage fix passed in Actions. Verify the original gesture on hardware. The host reports capacity. Timing probes exclude hardware and compositor latency.

## M2 preview

M2.05 awaits real displays and physical input. The motion demonstrator uses horizontal constrained dragging with an eased release. Timing probes exclude OS compositing and hardware latency. M0.17 and M1.05 are still open.

## M3 · Viewport

Physical M3 wheel, trackpad, pinch, inertia and visual quality remain unverified. Hosted results do not certify hardware. [Device checklist](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M3/MANUAL.md)

## M4 · Vector paths

Physical M4 displays and print remain unverified. The vector scopes support rotation and uniform scale. Apply rectangular clips before rotating. Curve output uses line segments. [Checklist](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M4/MANUAL.md)

## M5 · Compositing

Physical M5 motion and input remain unverified. CPU rendering only. Image export is deferred to M9. The sample uses gold ink with a 1,200 point limit. [Checklist](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5/MANUAL.md)

## M5.5 · Frame pacing

Scott observed slight stutter in earlier builds. Scott approved M5.5 on all four platforms on December 17, 2026. The overlay estimates missed intervals from host paint starts. The software renderer can exceed the display budget. [Checklist](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M5.5/MANUAL.md)

## M6 · Nested views

Scott approved M6 on all four platforms. The CPU demo supports one active pointer in Views and stores up to 2,400 sketch samples. Hosted results cannot establish device smoothness or pen behavior.

## M7 · Page curl

Scott approved M7 preview 66 on Windows, macOS, Linux and WebAssembly. M7.04 is closed. The software demo accepts one active pointer and up to 1,800 annotation points per page in memory. Hosted paint samples cannot verify physical presentation. Review edge tracking, reversal and re-grab on hardware.

At 2× the hosted median paint reached 47.82 ms on Windows and 44.70 ms in Chromium. Check frame pacing on physical devices. The mesh uses pixel-center coverage and the diagonal silhouette shows some stair-stepping at 1×.

## M8 · Typography

Scott approved M8 preview 74 on Windows, macOS, Linux and WebAssembly. M8.04 is closed. Initial scope is one paragraph with positive advances, whitespace wrapping and equal divisions within ligatures. Review caret affinity and pen or touch input on hardware.

## M9 · Printing

M9.04 closed by approval. No separate printer measurements or iPad and Pencil observations were supplied with this approval. PDF glyphs use outlines. Inline images are opaque RGB. The preview is a scaled page, not an OS printer dialog.

## M9.5 · Public API

M9.5.04 closed by approval. Painter supports solid brushes, single stroked paths and individually shaped text runs. For complex paragraphs or advanced effects use the existing ABI.

## M10 · Performance and resources

M10.04 remains open. Hosted software rendering, explicit surface eviction and viewport resizing do not establish physical input-to-display latency, GPU device recovery or native window resize performance. Use the hardware checklist.

Scott previewed M10 on all four platforms and reported lag specifically on Windows. M10.04 remains open. [Windows investigation](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/WINDOWS.md) Preview 93 passed the hosted gates. The 2× Book probe only times an unzoomed page turn. It does not establish smooth zoomed scrolling or Curl.

## M10.04 · Windows follow-up

M0–M9.5 approved. Scott reported Windows lag in preview 93. M10.04 remains open for the physical retest on the affected PC and confirmation of platform performance. No iPad or Pencil results supplied. Keep M11 queued. Next compare preview 99 with 93 at the same Windows display settings. Check Book Tour, zoomed scrolling, ink and Curl separately. Record the action, scale, refresh, input and F overlay if any lag remains.

## M10.5 · Hybrid rendering

Scott reported some improvement on Windows with M10 preview 99. M0–M9.5 approved. M10.04 and M10.5 physical checks remain open. Compare automatic with CPU during zoomed Book interactions and while dragging Curl on real hardware. Record OS, scale, input, adapter, timing, visual differences and any remaining stalls. iPad Safari and Pencil remain unverified. Keep M11 queued. A frame uses synchronous readback for hybrid batches. Driver name classification is conservative. Check sustained timing and GPU memory on physical systems before assuming an improvement.

## M10.6.01

Single opaque frame only. GL availability does not imply hardware. Normal interactive desktop rendering and M10.5 hybrid transfers remain unchanged. The snapshot uses a dedicated context. Detach before changing the native drawable. No real device timing or visual approval for this checkpoint.

## M10.6.02

Multiple opaque images now work. This supersedes the single-image limit in M10.6.01. Logical bytes exclude device allocation overhead and temporary buffers. Desktop integration and physical device comparisons are pending. Keep M10.6 open.

## M10.6.03

The moving Book views use two pre-rendered images. Live editing and ordinary Book rendering still use the prior path. Logical stores and explicit captures exclude driver work and OS presentation copies. Hardware, latency, high-DPI behavior and real driver resets remain unverified.

## M10.7

The hosted applications presented through Direct3D 12 on Microsoft Basic Render Driver, Metal on Apple Paravirtual device and Vulkan on llvmpipe. Vulkan matched CPU pixels at both densities. All three recovered to CPU after destination invalidation. WebGL2 passed. No physical GPU speedup established. Simulated detach exercises reconstruction. Actual driver resets and physical performance remain unmeasured. The comparison window animates pre-rendered Book views only. Linux needs X11 or XWayland.

## M10.8

Chromium automation does not establish performance or visual quality on physical devices. Check Safari, mobile browsers, real adapters and both display densities separately. Browser timings cover submission and exclude completion and display latency. The retained viewer is opt-in. M10.95 follows physical benchmarking.


## M10.9 · Preview 143

[M10.9 preview 143](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m109-preview-143) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50314209585) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/PROTOCOL.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/USAGE.md)

M10.8.05 and M10.9 physical review remain open. Submission times exclude scanout. See the protocol for carried checks.


## M10.95 · Preview 148

[M10.95 preview 148](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1095-preview-148) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50317173157) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROTOCOL.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/USAGE.md)

M10.8.05, M10.9.04–05 and M10.95 physical acceptance remain open. Live presentation still uploads each source frame. Submission times exclude scanout. See the protocol for carried checks.


## M10.95.03 · Preview 151

[M10.95.03 preview 151](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1095-preview-151) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50320560166) · [Method](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE_RESULTS.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE_USAGE.md)

Full-frame stores remain active in the opt-in path. Tile estimates exclude processing costs. Named hardware results and physical sign-off remain open.


## M10.96.01 · Preview 154

[M10.96.01 preview 154](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m109601-preview-154) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50323982519) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50325514366) · [Controls](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/REGIONS.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/USAGE.md)

Physical acceptance open. Regional CPU composition is currently enabled for live Views. Full CPU sources remain in other scenes. A full presentation blit may still be needed. Compare memory and pacing on physical devices.

## M10.97.01 · Manual review pending

Compare Stavro-Example.png and Stavro-Example.pdf in preview 157. Inspect the rounded badge, circular hole, lower arc and white triangle at high zoom. Toggle selection in the standalone interactive example to check both colors. Earlier M10.8.05, M10.9.04–05, physical M10.95.03, M10.95.04 and M10.96.01 checks remain open.

## M10.97.02–07 · Manual review open

In preview 160 use Open the Painter API example on web, then click the striped panel. Check seam continuity, clipping, the gradient, ink and the stationary end frame. Compare with Stavro-Fold.png at mid-motion. Native examples exercise sample times headlessly. No new main Lab tab. Hosted results do not confirm physical GPU performance. M10.8.05, M10.9.04–05, physical M10.95.03, M10.95.04, M10.96.01 and M10.97.01 remain open.
