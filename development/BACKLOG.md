## M11.66

Keep the six-target matrix and all independent physical checks in future work.

## M11.65 · Unified Developer diagnostics on integration

Verify the combined recording and GPU damage controls on physical devices. Retain the six-platform gates for future integration candidates.

## M11.64 · Six-platform Graphics validation

Review branch validation/m11-64. M11.64.07 human verification and parent integration are pending. Keep release pins unchanged.

WebAssembly excludes the native retained mesh implementation. Browser presentation can patch and draw rectangular layers. A retained browser batch implementation with texture reuse, device loss handling and pixel comparisons is separate work. Mobile overlays are outside this desktop diagnostic build. Geometry bounds can exceed changed pixels.

## M11.63 · macOS approved

Scott approved the macOS overlay. Other platforms remain pending.

## M11.61 · Private macOS preview

Retain the public effect regression when broadening validation. Keep application content, alignment and sequencing policy in the application core. Validate remaining targets before promotion.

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

W04 complete. Keep GPU panning optimization separate from diagnostic infrastructure.

## M11.55.W01 · Windows DX12 probe

Physical hardware verification is open. Extract the ZIP, run StavroDX12.exe and review Log.txt. The probe records public return values and available wgpu diagnostics. Raw driver HRESULTs may be unavailable. Check the selected adapter before interpreting a successful draw. Existing acceptance items remain open.

## M11.5 follow-up

Collect physical-device comparisons before M11.6 promotion. Review the web raster path, changing text and ink workloads, layer budgets and visible seams during zoom.

## M11.3.03–M11.45

Automated checkpoint recorded. Keep M11.5 and M11.6 queued. Follow the [host roadmap](https://github.com/scott1717/stavro-native/blob/main/ROADMAP.md).

# M0 backlog

| Task | Depends on | Completion evidence | State |
|---|---|---|---|
| M0.01 | — | Verify owner, private visibility and independent repository IDs | done |
| M0.02 | 01 | Create checkpoint records and verify each root tree | done |
| M0.03 | 02 | Fix reference inputs, geometry and acceptance thresholds | done |
| M0.04 | 03 | Safe drawing contract and consumer isolation checks | done |
| M0.05 | 04 | Versioned ABI, painter lifetime and invalid inputs | done |
| M0.06 | 05 | Build four SDK packages from one revision | done |
| M0.07 | 06 | Pin and restore verified binary packages on clean runners | done |
| M0.08 | 07 | Build separate Lab core against the installed interface | done |
| M0.09 | 08 | Windows view and downloadable ZIP | done |
| M0.10 | 08 | macOS embedded view, XCFramework and app archive | done |
| M0.11 | 08 | Linux embedded view and tarball | done |
| M0.12 | 08 | Browser modules, interaction and static ZIP under a subpath | done |
| M0.13 | 09–12 | Bundled fonts, complete page and both zoom states | done |
| M0.14 | 13 | Fade, hit testing, density, cancellation and idle traces | done |
| M0.15 | 13 | Three one-page vector PDF comparison sheets | done |
| M0.16 | 14–15 | Cross-target comparison and negative dependency tests | done |
| M0.17 | 16 | Actual desktop launches, device checks and acceptance evidence | open |

## M1 · Authorized in parallel with M0.17

- [x] M1.01 Public continuous segments and tap dots on four packaged targets
- [x] M1.02 Shared ink state, capture lifecycle, pressure, velocity and filtering
- [x] M1.03 Desktop and web controls and input adapters
- [x] M1.04 Four-way replay, boundary checks, M0 regression and private preview
- [x] M1.04a Uniform marker coverage during one gesture, independent layering after lift
- [ ] M1.05 Physical pen, touch, palm and latency observations

## M2 · Authorized alongside M0.17 and M1.05

- [x] M2.01 Public animation timeline, compiled SDK and four-target release
- [x] M2.02 Concurrent motion, drag handoff and completion in the shared Lab
- [x] M2.03 Controlled schedules, overlap, burst and cleanup
- [x] M2.04 Host scheduling, idle, M0/M1 regressions and private packages
- [ ] M2.05 Live display and input observations

## M3 · Viewport

- [x] M3.01 Public ordered transforms and installed SDK
- [x] M3.02 Integrated navigation, selection and ink
- [x] M3.03 Four adapters, clock oracle, regressions and private preview
- [ ] M3.04 Device verification

## M4 · Vector paths

- [x] M4.01 Public contract, renderer and installed SDK
- [x] M4.02 Vector sheet with music comparison and plan
- [x] M4.03 Four hosts, regression checks and evidence
- [ ] M4.04 Physical verification

## M5 · Compositing

- [x] M5.01 Image and offscreen contracts, installed SDK
- [x] M5.02 Moving page, thumbnail, edits and counters
- [x] M5.03 Four hosts, parity, regressions and evidence
- [ ] M5.04 Physical verification

Scott approved M0–M5 previews. Unreported hardware-specific checks above remain unverified.

## M5.5 · Animation pacing

- [x] M5.5.01 Fractional sampling and SDK optimizations
- [x] M5.5.02 Display scheduling and optional live overlay
- [x] M5.5.03 Multi-rate tests and four-host comparison
- [x] M5.5.04 Physical smoothness and overlay review

## M6 · Nested views

- [x] M6.01 Public scene geometry and input contract
- [x] M6.02 Composed page, clipping, focus and cache policy
- [x] M6.03 All hosts, regressions and private preview
- [x] M6.04 Device verification

## M7 · Interactive page curl

- [x] M7.01 Public textured surface deformation and safety tests
- [x] M7.02 Three pages, persistent ink and interruptible curl
- [x] M7.03 Four hosts, regression checks and private preview
- [x] M7.04 Manual verification

## M8 · Advanced typography and text interaction

- [x] M8.01 Public text layout, shaping, fallback and affinity contract
- [x] M8.02 Selectable paragraph, visual navigation, zoom and chord anchors
- [x] M8.03 Four-host replay, boundary checks, regression suite and preview
- [x] M8.04 Manual review

## M9 · Printing and surface independence

- [x] M9.01 Public raster image and PNG output contract
- [x] M9.02 One annotated page for display, print preview, PNG and PDF
- [x] M9.03 Four-host export, reopen, compare and package
- [x] M9.04 Same-printer actual-size overlay and manual review

## Remaining milestones

M8 typography → M9 printing → [M9.5 public API refinement](../docs/DIRECTIVE.md#m95--public-api-refinement-and-compatibility) → M10 performance → M11 native integration. M9 and M9.5 approved on all four platforms. M10.04 pending. M11 queued.

### M9.5 · Public API refinement and compatibility

- [x] M9.5.01 Review M0–M9 usage and inventory public signatures, command formats and compatibility obligations.
- [x] M9.5.02 Provide typed drawing and text operations in the SDK bindings. Document lifetimes, errors, threading, host scheduling and migration policy.
- [x] M9.5.03 Verify clean Lab examples, prior consumers, teardown and M0–M9 regressions via GitHub Actions on Windows, macOS, Linux and WebAssembly using one SDK pin.
- [x] M9.5.04 Review the examples and API reference, record four-platform acceptance and carry the reviewed interface into M10 and M11.

### M10 · Performance and resource management

- [x] M10.01 Define workload, pre-test budgets, references and pass criteria.
- [x] M10.02 Implement the interactive 100-page workload and resource recovery.
- [x] M10.03 Compare repeated trials and M0–M9.5 regressions on four hosted targets.
- [x] M10.04a Optimize Windows rendering and verify regression checks on all four targets in [preview 99](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m10-preview-99).
- [x] M10.04 Windows performance build approved by Scott on 2026-12-18. See M10.9 for measurements.

## M10.5 · Hardware acceleration

- [x] M10.5.01 Demonstrate the missing public contract and publish compatible ABI 1 additions.
- [x] M10.5.02 Add SDK-owned desktop Skia and browser WebGL2 compositing with software fallback.
- [x] M10.5.03 Surface active renderer and adapter in the performance overlay and run four-platform comparisons.
- [x] M10.5.04 Hybrid renderer build approved by Scott on 2026-12-18. See M10.9 for measurements.

## GPU rendering milestones before M11

Scott approved all outstanding builds through M10.7 on 2026-12-18, including [preview 128](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m107-preview-128). He visually confirmed GPU involvement in some drawing.

- [x] **M10.6 · Resident surfaces and direct presentation**. Add an opt-in SDK target for drawing to a host-owned destination. Keep layer textures resident across frames. Verify reuse, eviction, invalidation, resize, device loss, CPU recovery and visual error. Count transfers and separate test captures from live frames. Compare real hosts at both densities. No implicit full-frame GPU readback on direct frames.
  - [x] M10.6.01 Public target, one retained opaque frame, draw and capture diagnostics, consumer verification at two densities and opt-in browser viewer.
  - [x] M10.6.02 Reuse multiple layers with bounded memory, eviction and targeted invalidation. Test scaling, clipping and partial changes.
  - [x] M10.6.03 Integrate interactive desktop destinations and dynamic frames. Measure transfer counts, CPU fallback, resize and loss under host scheduling.
  - [x] M10.6.04 Retained presentation build approved by Scott on 2026-12-18. See M10.9 for measurements.
- [x] **M10.7 · Native GPU backends**. Implement Direct3D 12 on Windows, Metal on macOS and Vulkan on Linux behind the SDK boundary. Exercise explicit backend selection, adapter identification, presentation, device loss, cleanup and fallback without exposing implementation types to portable consumers.
  - [x] M10.7.01 Keep native handles in a separate SDK header and enforce the compiled consumer boundary.
  - [x] M10.7.02 Implement Direct3D 12, Metal and Vulkan selection, adapter reporting and retained presentation.
  - [x] M10.7.03 Run the Actions matrix, resize, injected destination loss, CPU recovery and Vulkan diagnostic comparison.
  - [x] M10.7.04 Native backend build approved by Scott on 2026-12-18. See M10.9 for measurements.
- [ ] **M10.8 · Browser rendering**. Add WebGPU with WebGL2 and CPU fallback. Test capability negotiation, device loss, resizing, resource limits and visual parity. Repeat desktop checks.
  - [x] M10.8.01 Require the public browser presentation contract from a pinned package.
  - [x] M10.8.02 Add SDK-owned WebGPU textures and direct canvas presentation.
  - [x] M10.8.03 Negotiate WebGPU, WebGL2 and CPU fallback. Exercise loss and resize.
  - [x] M10.8.04 Check pixels, transfers, idle behavior and performance across the four-target matrix.
  - [ ] M10.8.05 Review on physical browsers and record approval.
- [ ] **M10.9 · Physical acceptance**. Benchmark the same scenes, viewport sizes, densities and inputs on named reference devices with agreed budgets. Record adapter, renderer, cold and steady frame times, percentiles, input latency, memory, transfers, idle and visual sign-off. Software drivers never substitute for hardware acceptance.
  - [x] M10.9.01 Define the paired retained Book workload and measurement boundaries.
  - [x] M10.9.02 Run the extracted apps at both densities on all four hosted targets.
  - [x] M10.9.03 Verify traces, renderer, transfer counts, existing gates and preview digests.
  - [ ] M10.9.04 Agree budgets and collect named device results, including the affected Windows PC.
  - [ ] M10.9.05 Document physical recovery, visual review and acceptance per target.

- [ ] **M10.95 · Full GPU integration**. After M10.9 and before M11, use the physical baselines to evaluate and integrate automatic acceleration for everyday drawing, ink, text, animation, zoom and page transitions. Keep CPU fallback and visual parity. Preserve the public API, SDK ownership of graphics resources and host control of scheduling and presentation. Repeat all four platform checks, compare input latency, memory and transfers, and obtain device sign-off before changing defaults.
  - [x] M10.95.01 Connect the interactive editor to SDK presentation with opt-in controls and CPU fallback.
  - [x] M10.95.02 Exercise normal drawing, ink, motion, zoom, text and page turns. Compare sources, web pixels, transfers, memory, latency and idle at two densities on all targets.
  - [ ] M10.95.03 Evaluate remaining CPU raster work and full-frame uploads against the physical baselines before adopting additional GPU operations.
    - [x] Hosted stage timings, changed-region estimates, offline reader and four-platform checks on preview 151.
    - [ ] Compare named physical devices and approved budgets before adopting further GPU work.
  - [ ] M10.95.04 Record device parity, recovery and approval before changing defaults.

- [ ] **M10.96.01 · Regional invalidation and retained composition**. One combined task before M11. Scott authorized the hosted work with prior device reviews still open.
  - [x] A–B. Accumulate damage and track old and new View coverage, visibility, focus, size, local edits and subtree removal.
  - [x] C–F. Regional CPU repaint, partial texture updates, cached View composition, transformations, merging and fallback.
  - [x] G. Live diagnostics and optional update outlines.
  - [x] H automated. Four-platform comparison, idle, transfer accounting and regression tests, preview 154.
  - [ ] H manual. Verify physical device performance, artifacts, clipping, transparency, recovery, scaling and input before acceptance.

M11 stays queued for native integration and cumulative acceptance after these checks.

### M10.9 · Evidence carried forward

- [ ] Retest the affected Windows PC against the M10 budgets. Record named devices and adapters, both display densities, backend selection, visual quality, idle behavior, latency, fallback and actual device recovery. Keep unreported earlier hardware checks separate from build approval.

### M10.97 · High-level Painter completeness and extensibility

- [x] .01 Automated checks passed in preview 157. Compound contours, close, winding and even-odd fills, rounded rectangles, arcs and ellipses. Compare packaged C, C++, Swift and TypeScript raster and PDF consumers.
- [x] .02 Automated in preview 160. Scoped transforms and clipping, reusable paths, gradient brushes and styled pens.
- [x] .03 Automated in preview 160. Images, offscreen surfaces, crop, opacity, masks, shadows and retained resources.
- [x] .04 Automated in preview 160. Typed textured meshes. Prove independent deformation using application geometry and a compiled package.
- [x] .05 Automated in preview 160. Continuous ink, text layout and hit testing.
- [x] .06 Automated in preview 160. Typed animation, viewport, nested views, damage and partial updates with host scheduling.
- [x] .07 Coverage audit, documentation and clean consumer parity passed automation in preview 160.
- [ ] .07 Manual verification of the combined release. All earlier open checks remain pending.

Run both private four-platform Actions matrices for each candidate. Keep ABI compatibility, resource validation, owner-thread access and strict import checks. Keep all outstanding physical checks open. M11 remains queued. Its independent developer must be able to reproduce every Lab visual effect using documented public interfaces, compiled SDK packages and independently authored application code alone.
