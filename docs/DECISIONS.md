## M11.66

Adopt [independent branch promotion](../BRANCHES.md) without changing runtime ownership or publishing new packages.

## M11.65 · Unified Developer diagnostics on integration

Keep diagnostics and the overlay in the same desktop Developer artifact. Link the private recorder at compile time in each participating library. Only the host reads the public diagnostic streams, combines them and exports a file. Keep the recorder, its timers, buffers and exports out of commercial packages.

## M11.64 · Six-platform Graphics validation

The public effects sampler is packaged for all six targets. The optional final overlay pass is shared by Metal, DX12 and Vulkan. Only the diagnostic build exports sg_overlay_v1. The host selects channels and Graphics owns all device work. Default SDK builds compile out overlay state, shaders and exports. Commercial and diagnostic packages have separate versions and checksums.

## M11.63 · macOS GPU diagnostics

The separate Apple Silicon diagnostic app uses the public sg_overlay_v1 interface. In Developer choose Automatic renderer and Performance statistics. Leave Frame boundary off. Show damage toggles all three channels. Choose individual colors to isolate them. The legacy CPU outline remains available when the native destination is detached.

Red shows CPU repaint regions or a rebuilt retained base. Orange shows the texture upload area or screen-space coverage of newly uploaded sources. Green outlines changed mesh triangles, including old and new positions, UVs and opacity. The overlay groups nearby bounds and pads small marks for visibility. It does not measure GPU fragments, elapsed GPU time or exact changed pixels. The first frame can show full bounds. A stationary mesh clears on the next frame. Changing channels resets comparison history.

The SDK adds a final Metal pass without changing application commands, source textures or cache keys. The host owns menu controls. The gpu-overlay feature and STAVRO_GPU_OVERLAY host define are opt-in. No production pin change. Other targets and physical Mac verification remain open.

## M11.61 · Host clock and independent spans

The compiled sampler shares the existing track easing functions. The optional C++ SDK header composes spans and returns positions, opacity and extents. Clients provide time, geometry and policy. Seeking across overlapping effects needs no thread, additional context, callback or recording facility.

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

## M11.55.W02–W03 · Windows diagnostics

## Commercial build invariant

Commercial builds must compile out all diagnostic recording, detailed stage timers, timestamp queries, formatting, storage, callbacks and diagnostic exports. No runtime checks, extra dependencies, diagnostic headers or recording UI may remain. Retain the production ABI and ordinary operational counters. Use an explicit opt-in feature for optimized diagnostic variants, disabled at runtime by default. Check commercial binaries and packages in CI. Never promote a diagnostic artifact to a commercial channel. Only the host writes diagnostic files. Preserve private package boundaries and exclude document text and personal input from traces.

## M11.55.W01 · Windows DX12 probe

The private diagnostic branch builds only on Windows. The optional dx12-trace feature writes to standard error. The standalone consumer owns the log, window, calls to present and teardown. It links only the public SDK import library. The diagnostic does not change ABI 1, adapter preferences, normal build defaults or application packages.

## M11.5 retained composition

The Presenter can opt in to a final clipped mesh through the public native header. A successful draw leaves one frame pending. Unsupported work uses the regional renderer. Retain opaque textures within the destination budget and compare against CPU output in CI. Keep the Lab mobile benchmark headless. The application host owns the visible mobile UI. Do not promote direct glyph or path drawing until measurements show a benefit.

## M11 mobile packaging

The SDK and both application providers build independent mobile binaries. The Lab validates the complete SDK manifest and exercises only its four existing targets. Only the native host adapter borrows a platform surface. Mobile runtime coverage belongs to StavroNative.

# Decisions

1. Use GitHub-hosted Actions for every build and automated runtime test. Run Windows x64, macOS arm64, Linux x64 and Chromium with Wasm concurrently. Turn matrix fail-fast off. Group coherent candidates to avoid duplicate runs. Never promote on a missing or cancelled result.
2. Prove the package boundary with a deterministic CPU drawing pass before choosing accelerated renderers. This permits byte-level comparison of the first picture. It does not establish GPU performance. Evaluate Skia and WebGL 2 as M0 expands.
3. Keep application policy in Lab Rust. Pass resource IDs, draw batches and events across the public interface and share one SDK instance per host. Platform glue only presents the output. Use pinned private assets and a trusted transfer step isolated from consumer jobs.
4. Require explicit approval for scope, access or billing changes. Local and remote branches must share the same commit IDs. No other implementation is part of the project.

5. Host the same archives on a private GitHub prerelease and in a private GitHub Packages npm bundle. Give Lab Actions package read access only. This adds a transfer copy but keeps SDK repository access out of Lab. Use pinned actions and publish only for owner pushes to the designated development branch. Other runs are diagnostic.

Scott authorized M1 development while M0.17 stays open. Preview 14 remains the manual M0 checkpoint. Every M1 candidate must rerun all four targets and retain the installed-package boundary. No acceptance or M2 authorization is implied.

M1. Keep round segments in the portable SDK using the existing batch and an additive command. Keep tool policy, pressure mapping, speed, smoothing and erasure in Lab Rust. Only the hosts know native events and controls. Preserve preview 14 independently of M1 and require both suites before private distribution.

M1 marker fix. Use additive operation 5 for an explicitly connected segment in a single paint. The SDK combines coverage, and the Lab chooses gesture boundaries. A fresh operation 4 retains independent alpha even when the pointer ID and color are reused. No host-specific rendering or ABI change.

Scott authorized M2 engineering on top of the tested M1 preview 23. No milestone was accepted. Keep M0.17 and M1.05 open, require both earlier suites in Actions and retain the package boundary.

M2. Context-owned SDK tracks accept a caller clock and expose completion counts without callbacks. The Lab selects the four animated properties and maps pointer input. Hosts own repaint scheduling. Keep the chart and ink in memory while Motion is selected. PDF continues to use the sheet.

Scott approved the preview 29 Windows, Linux and Wasm versions and reported a successful macOS visual review. Windows pixelation was previously observed. No claim of exhaustive physical testing. M3 authorized with all four targets and M0–M2 checks mandatory.

## M3 · Viewport

Keep ordered transforms in the SDK behind additive ABI 1 sg_view. Lab owns scale limits, gesture interpretation, inertia policy and the displayed sheet. Hosts translate events and schedule draws. Hit testing uses the visible transform. Export preserves page coordinates.

## M4 · Vector paths

Scott authorized M4 while leaving M3.04 open. Extend the public display list under ABI 1. The portable renderer builds contours before raster or PDF output. Defer the mesh interface to M7. Lab owns plate layout and glyph choice. Hosts only select the tool, present and export.

## M5 · Compositing

Scott authorized M5 while leaving M4.04 open. Extend the ABI 1 display list with context-owned, transactional image slots. The SDK owns sampling, masks, shadow falloff and pixel memory. Lab owns content, cache invalidation and counters. Hosts translate input and present the result.

## M5.5 · Frame pacing

Scott approved M0–M5 previews and authorized a separate pacing checkpoint. Keep timing and display callbacks in hosts, the optional meter and animation policy in Lab, and fractional pixel sampling in the SDK. No new ABI imports. Keep M6 queued.

Scott requires host-owned scheduling. The SDK must never start an application loop, wait for input, install a frame timer or own presentation. Support both a continuous game loop and a host that sleeps until input or a scheduled update. Keep SDK context operations on their owner thread.

## M6 · Nested views

Keep the public SDK tree independent of application content. The host supplies events and owns scheduling. Lab defines the page hierarchy, focus order, cancellation rollback, drawing resolution and cache slots. Translation reuses surfaces. Zoom rebuilds the chart for sharper text. Density changes rebuild all five surfaces.

## M7 · Page curl

Scott authorized M7 via Actions. Expose textured triangles with per-vertex light and opacity over cached surfaces. Keep cylindrical geometry, page order, ink, velocity thresholds and turn duration in Lab. Preserve the host clock, cancellation, frame scheduling and presentation boundary.

## M9.5 · Public API refinement before performance testing

Scott requested a dedicated public API milestone. M8 and M9 establish the text and output requirements. M9.5 reviews the complete developer workflow while preserving the public-only boundary required at every earlier milestone. M10 measures the interface applications will call, and M11 uses it for integration. SDK packages own the bindings and rendering. Lab owns acceptance scenarios and document policy. Hosts own the loop, input and presentation. Existing milestone numbers and release gates stay in place.

## M8 · Typography

Scott authorized M8 via Actions. Keep glyph IDs, fallback, shaping and affinity in the SDK. Lab owns text, selection and chord annotations. Hosts own scheduling and input. Preserve ABI 1 and M9.5 refinement.

## M9 · Printing

Scott approved M8 on all targets and authorized M9 via Actions. Keep rendering, image and encoding operations in the SDK, page composition and annotations in the Lab, and scheduling and saving in hosts. ABI 1 remains compatible. M9.5 follows acceptance.

## M9.5 · Public API

Scott explicitly authorized M9.5 while M9.04 stays open. Preserve ABI 1 and add typed passes alongside existing commands. SDK owns encoding and shaping. Hosts own input, scheduling, presentation and output files. M10 waits for review.

## M9 and M9.5 acceptance

Scott approved M9 (preview 80) and M9.5 (preview 86) on Windows, macOS, Linux and WebAssembly. M9.04 and M9.5.04 are closed. The accepted M9.5 public API is the baseline for M10 and M11. M10 remains queued.

## M10 · Performance and resources

Scott authorized M10 via Actions. Keep the approved SDK package and seven native core imports. Retain the document in the Lab and a single visible page surface in the SDK. Hosts decide when to paint. Establish hosted thresholds before runs. Confirm physical budgets separately.

## M10.04 · Windows follow-up

The SDK owns clipped layer filtering, shadow compositing and mesh sampling. The x64 Windows host owns BGRA conversion and GDI presentation. Keep input, frame scheduling and sleep in the host. No changes to the SDK public surface, cache policy or DPI. Preserve the preview 93 Curl replay and preview 91 Book digest, check the Windows conversion against RGBA and time both backing densities.

## M10.5 · Hybrid rendering

The SDK owns Skia through skia-safe 0.87 for desktop and an optional WebGL2 compositor for browsers. The Lab has no graphics source dependency. Its shared core retains the seven native or six browser imports. Only the host reads the three new public queries and supplies bounded text and numbers to the meter. Input, scheduling, idle sleep and presentation stay in the host. The portable drawing crate forbids unsafe code. The binding owns private driver state and restores the caller's current desktop GL context after use.

## M10.6 · Destination ownership

Use an opt-in surface target on the owner thread. Hosts supply and present the destination. SDK bindings own texture residency and graphics interop. Preserve ABI 1, standalone CPU behavior, export and the existing import limits of the shared application core. Compare direct and CPU paths using the same installed SDK and document missing driver coverage.

## M10.6.01 · Explicit destination

Keep ABI 1 additive. Expose only integer handles, dimensions and counters, with an optional host canvas at browser loader construction. Keep texture storage, Skia, WebGL2 and capture inside the SDK. Host owns the dedicated current context, window, input, scheduling and swap. Keep diagnostics explicit and the current renderer independent. Count logical stores separately from driver traffic. Do not infer acceleration from a passing pixel test.

## M10.6.02 · Bounded layered surfaces

Use up to eight opaque images per target and a configurable logical source budget capped at 64 MiB. Key zero preserves single-frame calls. Successful stores and draws refresh recency. Invalid oversized updates preserve existing entries. Only the SDK manages image objects and eviction. The host chooses keys, order and presentation using public calls. A changed layer can be replaced independently while the host redraws the composition from resident sources.

## M10.6.03 · Host-owned destination and clock

Keep the interactive tour in a separate instance of the packaged host so it cannot change an open document. The host controls GL binding, swaps and CPU presentation. The SDK owns all compositing resources. Borrow native raster pixels only until the next context call and never expose a GPU pointer. Preserve the core import set and forbid diagnostic capture in the desktop executables.

## M10.7 · Native presentation

Use pinned wgpu inside the SDK for explicit Direct3D 12, Metal and Vulkan. Keep Skia GL and raster available. Only the platform-specific UI adapter supplies a dedicated live window through stavro_native.h. It must detach before destroying that object. Native window references are trusted host input and must never come from documents. The binary owns all graphics objects and the host initiates each presentation. Keep texture and swap chain types out of the public ABI. Leave source preparation, demo imports, ordinary editing and WebAssembly unchanged. Account for software adapters and CPU fallback separately.

## M10.8 · Browser presentation and roadmap

Use one ABI 1 instance and retain the Wasm layer limits. Keep browser graphics resources, shader code and backend selection in the packaged SDK. The host supplies separate canvases, mounts the selected destination and controls animation, source replay and teardown. Run dedicated WebGPU checks alongside legacy WebGL2 coverage. Software results do not establish hardware acceleration.

Scott added M10.95 after M10.9 and before M11 to extend acceleration to ordinary drawing, animation, ink, text, zoom and page transitions. Compare against the physical baselines and preserve the public API and CPU fallback.


## M10.9 · Preview 143

[M10.9 preview 143](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m109-preview-143) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50314209585) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/PROTOCOL.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.9/USAGE.md)

Keep measurement in the hosts. Use public calls for retained composition and preserve SDK ownership of resources. Measure regular host input and idle separately. Extend dependency checks to C++ headers and Objective-C++.


## M10.95 · Preview 148

[M10.95 preview 148](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1095-preview-148) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50317173157) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROTOCOL.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/USAGE.md)

The host selects a destination, schedules draws and requests presentation. Only the SDK owns GPU resources. The Lab rejects direct native device creation and keeps the default editor unchanged while previous device checks are pending.


## M10.95.03 · Preview 151

[M10.95.03 preview 151](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1095-preview-151) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50320560166) · [Method](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE_RESULTS.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.95/PROFILE_USAGE.md)

Prioritize a physical Windows comparison of back-to-back submissions and paced presentation. Evaluate SDK-side partial updates for localized ink and text first. Zoom changed most tiles, so measure retained transforms separately. Keep the reference path and opt-in behavior until hardware evidence justifies a change.


## M10.96.01 · Preview 154

[M10.96.01 preview 154](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m109601-preview-154) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50323982519) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50325514366) · [Controls](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/REGIONS.md) · [Results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/REPORT.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.96.01/USAGE.md)

Keep damage, cached layers, region merging and device writes in the SDK. Preserve host control of input, scheduling and presentation. Only the presentation host gains the public sg_surface_update import. Keep diagnostic readback out of application code.

### M10.97 · Painter before M11

Expose general graphics operations through typed bindings and companion objects. Keep effects, content, input, timing and scheduling in applications. No injected callbacks, backend handles or private headers in Painter. Verify new examples against the pinned binary package without raw command submission. M11 planning and implementation remain deferred.

### M10.97.02–07 · One candidate

Keep separate coverage entries and ship one private preview. Painter validates bounded drawing operations in the compiled engine. Scene in C++ and web and GraphicsContext in Swift expose named controls over shared context state. The application owns geometry, event scheduling and presentation. The fold is an independent consumer demonstration. Reproducing every individual Lab scene with only high-level APIs remains an M11 requirement.
