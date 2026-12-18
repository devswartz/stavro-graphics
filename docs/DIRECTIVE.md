# Stavro Graphics · Codex implementation directive · M0–M11

## Assignment

Build a small, reusable Rust graphics SDK and a separate cumulative application called Stavro Graphics Lab. Begin with repository setup and a working M0. Continue in numerical order through M11 as each milestone passes. Deliver working code, private downloads and reproducible evidence. This is an independent implementation for Scott Schampers.

Use the Vision and Milestone Roadmap reproduced here from Notivelo, Stavro Graphics › App Development, December 16, 2026. These numbers define this project’s milestones. Keep the experiment independent of any other implementation or milestone numbering. The SDK must also be useful for a drawing area occupying only a small part of a native application.

**First response.** Inspect the available tools, current directory, Git remotes and authenticated account. Give a short plan and start work in the same session. Follow applicable repository instructions. Use judgment on private types, crate boundaries and tools. Document material decisions and their tradeoffs. Resolve routine build failures yourself. Ask Scott about changes to product scope, access or agreed boundaries.

## 1. Establish two private repositories

1. Verify the authenticated GitHub login is Scott’s personal account `scott1717`. Use owner-qualified names on every operation. Check whether each destination exists, including private repositories. Resolve ambiguous access or ownership before writing remotely.
2. Create **scott1717/stavro-graphics** and **scott1717/stavro-graphics-lab** as independent private repositories, each with its own Git history and default branch `main`. For example, with authenticated GitHub CLI use `gh repo create scott1717/stavro-graphics --private` and the corresponding command for the Lab. Verify the owner, private visibility and independent repository status before pushing. If a destination already exists, inspect its purpose and current work. Reuse only a verified private project belonging to this effort. Preserve existing changes.
3. Work in separate sibling checkouts. Verify each origin before its first push. Start from this document and independently written code. Keep Devon’s repository, source, workflows and collaborators outside this project. Avoid forks, imports, upstream links, cross-repository mentions to outside parties, invitations, public releases, and Pages deployment. Keep builds, logs, comparisons and packages private.
4. If repository creation or workflow permissions are unavailable, initialize isolated local Git projects and continue all possible implementation and verification. Report the precise missing permission and the next operation. Keep credentials in approved credential stores. Use the least access needed for each operation.
5. Give both repos a README, a root `AGENTS.md`, the applicable architectural rules, and the milestone definitions. Keep the canonical specification in the SDK repo and record its revision in the Lab. Document build and test commands. Use reviewable branches and pull requests. Configure required checks and branch protections where available without blocking a solo maintainer. Record any unenforced controls.

## 2. Organize by ownership

Apply the Salami Method. Implement each capability once in shared code, with thin platform adapters. Carry each increment through the public contract, binary package, Lab scenario and four hosts. Prefer a small number of crates initially. The following directories describe intended ownership as the project grows.

```text
stavro-graphics/
  AGENTS.md  README.md  Cargo.toml  Cargo.lock
  docs/                     vision, boundaries, milestones, public API, decisions
  crates/                   shared geometry, drawing, input, animation, viewport
  backends/                 recording, Skia, browser rendering
  platforms/                windows, macos, linux, web surface adapters
  bindings/                 C ABI, C++, Swift, TypeScript
  tests/                    contracts, rendering, compatibility, performance
  scripts/                  build, package, verify per target
  .github/workflows/        independent platform jobs and package promotion

stavro-graphics-lab/
  AGENTS.md  README.md  graphics-version.json
  shared/demo-core/         independent compiled Rust consumer
  shared/fixtures/          fonts, charts, images, input recordings
  shared/scenarios/         common interactions and expected results
  windows/                  Visual Studio solution and C++ host
  macos/                    Xcode project and Swift host
  linux/                    CMake project and C++ host
  web/                      TypeScript host, HTML canvas and browser tests
  scripts/                  restore binaries, build, run, debug and test
  evidence/                 milestone reports and durable comparison evidence
  .github/workflows/        clean consumer builds and acceptance
```

Keep portable Rust safe with `#![forbid(unsafe_code)]`. Confine necessary foreign-function and platform interop to small audited modules. Document safety invariants and test invalid inputs, cancellation, object lifetime and teardown. Prefer Skia via `skia-safe` for desktop. Select a compatible Wasm toolchain or a browser backend behind the same contract. Record renderer choices early.

## 3. Enforce the compiled SDK boundary

**Every consumer, including the Lab demo core, uses a compiled, versioned SDK exclusively through its documented public API.** The SDK owns portable rendering semantics, resource lifetime and platform graphics adapters. The Lab owns chart layout policy, demonstration state and acceptance scenarios. Native hosts own controls, window lifetimes, device translation and repaint scheduling.

| Target | Private SDK package | Lab entry point |
| --- | --- | --- |
| Windows x86-64 | DLL, import library, C header, C++ wrapper and runtime dependencies | Open `windows/StavroGraphicsLab.sln` in Visual Studio and press F5 |
| macOS Apple silicon | XCFramework with Swift bindings and symbols | Open `macos/StavroGraphicsLab.xcodeproj` in Xcode and press Command+R |
| Linux x86-64 | Shared object, headers, C++ wrapper and dependency manifest | Open `linux/CMakeLists.txt` in Qt Creator or CLion, build and debug |
| Browser | Compiled Wasm SDK, JavaScript loader and TypeScript declarations | Open `web/` in VS Code and start the local server |

- Define a small versioned native C ABI with opaque handles, explicit creation and destruction, buffer ownership, error reporting, callback lifetimes, thread affinity and version checks. Keep Rust layout, backend types and native handles out of portable APIs. Offer idiomatic wrappers. Bindings may translate values and manage lifetimes. Keep shared behavior in the binary.
- Use one rendering path. The host provides the destination. A View borrows a Painter for a draw pass on a Surface. End that borrow before presenting or finalizing. Use a single SDK instance for resources shared by the host and demo core. Keep input dispatch and frame requests independent of rendering.
- Build the shared Lab core in its own CI job against the installed SDK via its public ABI. Package the core and matching SDK for IDE users. Provide an explicit source-development path for editing the Lab core with Rust that still links only to the published graphics binary. A native host developer needs the IDE and restored dependencies, with no Rust or Skia build.
- For the browser, compile the shared Lab logic to Wasm and connect it to the packaged graphics module through documented imports or a narrow JavaScript bridge. Prove the modules can exchange draw commands, resource IDs and events in M0. Batch glyphs and drawing operations. Keep buffers valid across Wasm memory growth. Avoid duplicating the chart or animation logic in JavaScript.
- Keep graphics source dependencies, relative paths into the SDK checkout, Git source dependencies on the SDK, submodules, copied internals, private symbols and per-platform substitutes out of the Lab. Enforce this with dependency and link checks in CI. Native enhancements belong behind documented extension points.
- Give consumer agents a Lab-only workspace and SDK package read access. Give library agents the SDK workspace. Use separate credentials and job permissions where possible. Record actual access limits. Agent instructions alone cannot enforce repository isolation.
- **When a capability is missing**, reproduce it through the public API, document the gap and add a failing contract case. Make the shared change in the SDK workspace, verify all targets, publish a candidate, then update the Lab pin and resume the scenario. Keep the API minimal. Report breaking changes explicitly.

## 4. Make consumption reproducible

Use the same locked dependencies and shared contract tests across supported platforms. Publish immutable private SDK candidates for all four targets from one SDK commit. Use semantic versions and prereleases such as `0.1.0-dev.2.1`, displayed as `0.1.0 dev 002.01`. A milestone is an acceptance decision. Track package versions independently.

- Pin the version, ABI version, SDK commit, target architectures, package locations and SHA-256 digests in `graphics-version.json`. Verify each download, reject mismatches and fail clearly on unsupported combinations. Resolve the exact pin, with an explicit update operation. Cache by version and target. Preserve prior versions for rollback.
- Prefer private GitHub release assets for durable SDK packages. Configure narrowly scoped read access from Lab CI to the SDK repository. Verify cross-repository access with a clean job. Keep write credentials out of consumer builds. Use short-lived Actions artifacts for individual test runs and preserve accepted evidence privately.
- Provide a first-run restore action through each IDE or a documented one-time bootstrap. Include host debugging symbols, source mapping where available, launch instructions and a breakpoint example. Document full checkout and sparse checkout of one platform plus `shared`, `scripts` and required root files. Verify a platform-only checkout actually opens.
- Run the four platform jobs independently so a failure leaves other results available. Apply the trigger policy in section 5.3 to pushes, pull requests and manual dispatch. Publish trusted packages only from authorized revisions. Record both repository SHAs and the exact SDK pin. Test the same candidate on all four targets before promotion.
- Supply Windows ZIP, macOS app archive, Linux tarball and a self-contained static web ZIP with relative URLs, local resources and licenses. Extract outside the checkout. Launch from an unrelated directory. Serve the extracted web ZIP over loopback HTTP under a subpath and exercise it in Chromium. Check Wasm startup, visible output, interaction, console errors and missing resources. Include direct private download links in job summaries.

## 5. Execute one milestone at a time

For each milestone, read the corresponding demonstration and pass criteria below. Define repeatable scenarios, expected results and tolerances before implementation. Build a small working slice, then complete the remaining requirements. Run all earlier scenarios. Fix failures and rerun affected checks. Keep references under version control and explain any change to an accepted baseline.

**Clean Consumer Test, mandatory from M0 onward.** On each fresh runner, give the Lab only its checkout and the published binaries. Ensure the graphics checkout and source caches are absent. Restore the pinned dependencies, open or build the host through its normal project entry point, run the demonstration, exercise its public API and verify the installed library identity. Separately verify the shared Lab core builds from source against that same packaged SDK. Log the resolved version and target. Smoke-test the native IDE launch on actual desktops.

**M0 reference interaction.** Use redistributable fonts with recorded hashes, including a SMuFL music face. Place G over W and C over v in “We lift our voices together”. Click “voices” for a 200 ms fade in, press Z to toggle 100% and 125%, then click the word at its new position to fade out. Verify a miss at an outside point. Include both zoom states on one US Letter PDF from each desktop, using the same View and preserving vector detail. Save each verified file under `evidence/M0/<platform>/`. Web PDF export becomes mandatory at M9.

**Progression rule.** Track each criterion as passed, failed, blocked or unrun. Attach real evidence. Finish all accessible work on the current milestone. If physical testing, printing or a missing permission blocks acceptance, provide a concise checklist and a resumable checkpoint. Keep the milestone open until all required results are in. Advance automatically after acceptance. Stop after M11. Never count a simulated input replay as a physical test.

### 5.1. Make every task resumable

Expect work to span sessions and weeks. Before implementation, add the following small, version-controlled records to each repository. Reference them from its root `AGENTS.md`. Keep each fact in one place and link to the corresponding record in the other repository by revision when relevant.

| File | What to keep current |
| --- | --- |
| `STATUS.md` | Current milestone, active task ID, last passing SDK and Lab revision pair, dependency pin, open gates and next command |
| `development/BACKLOG.md` | Ordered tasks with stable IDs, dependencies, completion criteria and status |
| `development/CURRENT_TASK.md` | Branch, starting commit, goal, files touched, completed steps, work in progress, next action, exact working directory and command |
| `development/TEST_RESULTS.md` | Commands, revision tested, environment, outcome and links to evidence or CI runs |
| `development/KNOWN_ISSUES.md` | Reproduction steps, impact, blocker and condition for resuming |
| `docs/DECISIONS.md` | Significant decisions, alternatives considered, rationale and compatibility consequences |

**Size tasks for interruption.** Break each milestone into independently verifiable increments. For example, M1.01 defines the sample contract and a replay test, M1.02 verifies ordered timestamps, and M1.03 connects the first host. Give each subsequent adapter and the four-target comparison their own tasks. Split an increment again if it repeatedly exceeds a session. The milestone gate applies to the whole set.

**Checkpoint as you go.** Record the next task before starting it. Save edits incrementally. After each coherent change, run the smallest relevant check, update the records and commit the intended files together. Push the working branch to its verified private origin at meaningful checkpoints and before lengthy builds or planned pauses. Keep incomplete work on a development branch clearly marked as work in progress, with known failures recorded. Preserve unrelated edits. Keep secrets, caches and generated build directories out of Git.

**Before waiting on CI**, record the revision and run URL. On a planned pause, record the last successful check, any incomplete operation and the next safe action. State whether the checkpoint is local or pushed. A usage cutoff can occur before a final save, so make earlier checkpoints useful on their own.

**At every restart**, read `AGENTS.md`, `STATUS.md` and the active task. Inspect the actual branch, remotes, Git status, staged and unstaged changes, recent commits and any pending runs. Reconcile differences with the written records. Preserve uncommitted work. Check whether a previous push, release or workflow dispatch succeeded before repeating it. Verify the SDK pin and last relevant check, then continue at the first unfinished step. Use the recorded evidence to avoid repeating completed work. Revalidate anything affected by changed inputs.

**Resume prompt for Scott**

> Resume Stavro Graphics from the latest checkpoint. Read the workspace instructions and progress records, inspect Git and existing CI runs, and continue the first unfinished task. Maintain the compiled SDK boundary and the four-platform acceptance requirements.

### 5.2. Use included Codex capacity first

- Assume Scott is willing to wait for allowance resets. Use existing ChatGPT plan capacity at standard speed. Seek explicit authorization before purchasing credits, enabling automatic top-ups, upgrading a plan, or switching to separately billed API usage.
- Use one coding session by default. Choose an economical capable model for routine edits, adapters, tests and documentation when model selection is available. Reserve higher reasoning effort for architecture, difficult ownership issues, rendering discrepancies and deformation mathematics. Follow the selected model when switching is unavailable. Avoid parallel agents unless Scott requests them.
- Read the current task, relevant contracts and the files involved. Inspect focused diffs and the first useful error in a failed log. Keep concise records of outcomes and paths. Reuse prior results when their inputs match. Run builds and test suites through scripts so they are repeatable outside the chat.
- When an allowance warning is visible, finish a small checkpoint and report the next command. If a reset interrupts work, apply the restart procedure on the next session. Never depend on chat history, an automatic restart or a particular reset time.

### 5.3. Control build and storage costs

Start with GitHub Free and a target of zero additional spend across both repositories. Read available usage and billing information when accessible. Record unknowns. Keep paid overages, larger paid runners, account-wide billing changes and installation of self-hosted runners subject to Scott’s explicit approval.

| Trigger | Work to run |
| --- | --- |
| Routine edit | Use the local Mac or current workstation for compilation, formatting, linting, focused Rust tests, local visual checks and browser checks where available. |
| Development push or pull request | Run inexpensive shared checks and affected jobs. Skip compilation for progress-only edits. Deduplicate push and pull-request runs for the same revision. |
| Shared API, ABI, renderer, build-system or dependency change | Validate affected contracts early. Group related edits into a coherent candidate before running the four-target matrix. |
| Manual dispatch | Allow one target for diagnosis and a full matrix for verification. Make the selected revision and SDK pin visible. |
| Milestone acceptance or package promotion | Require all four independent jobs for the same candidate and the matching Lab revision. Retain the clean consumer test, live checks and cumulative regression suite. |

Cache toolchains, Cargo dependencies, Skia and browser dependencies using keys that include target, architecture, toolchain, features and lockfile hashes. Keep the clean consumer job isolated from graphics sources and local build outputs. Cancel obsolete development runs on the same branch. Preserve active release and acceptance runs. Use bounded timeouts, independent jobs and targeted retries. Investigate recurring failures before spending more compute.

Use seven days as the default retention for temporary CI artifacts, subject to repository limits. Keep accepted packages, test reports, reference images and print proofs in durable private storage. Link shared evidence instead of uploading duplicate copies. Verify downloads before expiring intermediate files.

After the first full run, report actual runner minutes by platform for both repos, cache effectiveness, storage and estimated cost using current rates. Review totals at milestone boundaries. If the included allowance is exhausted, continue local work and queue the remaining checks for the next available allowance. Record pending targets explicitly. A cost-saving skip never counts as a pass.

## 6. Vision

Stavro Graphics is a small shared drawing library for applications that need to present elements of visually similar content consistently across devices and operating systems. An application should be able to draw a page once and use that drawing code to show it in a native window, export it to PDF, or render it to another surface.

### **A page should look like the same page wherever you see it**

A chord chart viewed on an iPad, opened on Windows, or printed on paper should preserve its intended layout, proportions, and alignment. On screen, we aim for near-pixel visual consistency at equivalent sizes and scales. On paper, the same layout should hold at the intended physical dimensions. Small differences in how devices render edges are acceptable. A chord shifting away from its syllable or a line breaking in a different place is a meaningful difference.

### **Keep the shared drawing library focused**

Stavro Graphics bridges platform differences for common operations such as drawing lines, shapes, and text, applying transforms, and clipping to a region.

- A **View** describes what to draw
- A **Painter** carries out those operations
- A **Surface** is where the result goes.

Window management and UI controls stay with the host application. Platform-specific rendering and input can take advantage of native capabilities while preserving the intended appearance of the content.

We should reach for Stavro Graphics when **the appearance of the content is part of what the application promises**. A printed song chart, a page preview, and a drawing that needs to look the same across devices are good examples. The goal is to share the work that makes those experiences consistent while giving each application the freedom to feel at home on its platform.

## 7. Milestone requirements

## What each milestone must prove

Build one cumulative demonstration app. Start with a sheet of paper that looks the same across devices. Write on it, navigate it, turn it under a finger, and print it. Each milestone adds a demonstration we can repeat in every later build.

**A milestone is complete only when the same acceptance tests pass on Windows, macOS, Linux, and the web.** The web target runs the shared Rust code through WebAssembly in a browser, with WebGL 2 preferred. Include hands-on iPad testing for Apple Pencil and touch interactions alongside the four required targets.

### How we verify each milestone

- Use the same source revision, bundled fonts, sample content, logical dimensions, and recorded input sequences. Run all earlier tests again. Compare layout at matching widths and zoom levels. Test intentional reflow separately.
- Compare geometry, line breaks, glyph positions, and interaction results. Allow small rasterization differences at edges. Keep reference captures and document any tolerances.
- Replay input on every target. Test pen and touch on compatible physical hardware for each target. Record device, browser where applicable, display scale, refresh rate, and renderer. Mark missing hardware checks as pending.
- Prefer GPU acceleration and retain a software path where practical. Measure frame times, input latency, and memory from the start. Verify that the app requests no frames during two idle seconds after the final repaint.
- Use GitHub Actions to build, test, and publish downloadable desktop apps, a runnable web ZIP, and comparison files. Record the commit, run links, results, and outstanding checks for each target. A green build alone covers only the checks it ran.

### Architectural boundaries

Share drawing and interaction behavior in Rust. Keep windows, native controls, device integration, and frame scheduling with the host. Preserve richer platform capabilities through focused extensions. Add public APIs when a demonstration establishes a need.

A **View** describes what to draw and handles interaction. A **Painter** performs drawing operations. A **Surface** receives the result. Any View should be able to render to a compatible offscreen Surface. Another drawing operation can then reuse, composite, transform, or deform that content. Allow it to stay in GPU memory where supported.

The demo owns document pages, stored strokes, tool selection, eraser behavior, undo, and navigation policy. The library supplies reusable graphics and input capabilities. These milestone numbers describe the proposed capability roadmap.

## M0 — Visual and typographic parity

**Demonstrate** one page with a title, subtitle, styled paragraphs, accented Spanish and Korean text, chords above syllables, and a five-line staff with a filled quarter note and hollow half note. Include lines of different widths, rectangles, transparency, and clipping. Embed the drawing area in a host and produce a basic PDF comparison sheet on each desktop.

**Pass when** the same fonts, content, and page width produce matching line breaks, baselines, chord anchors, notehead positions, stem joins, and clip boundaries at 100% and 125%. Changing display density preserves the logical layout. Compare the screen and PDF samples at equivalent scales. Keep the simple selection fade as a baseline interaction.

## M1 — Stylus, freehand drawing, and pointer capture

**Demonstrate** writing on the M0 sheet with a pen, mouse, or touch. Provide native controls for color, thickness, highlighter, and eraser. Preserve pointer identity, device type, timestamps, pressure when available, and the order of samples received between frames. Use capture to track a stroke beyond the drawing area. Record velocity from timestamped samples for later gestures.

**Pass when** fast curves remain continuous, a tap leaves a dot, pressure varies line width on supported devices, and a lifted or cancelled pointer stops drawing. Test focus loss, a second contact, palm rejection where supported, and moving outside and back. Compare raw and smoothed strokes for lag. Verify ink stays attached to the same page points at both zoom levels. Record the hands-on pen experience and measured latency separately.

## M2 — Animation, easing, and frame scheduling

**Demonstrate** movement, scaling, opacity, and color changes with configurable durations and easing. Run animations concurrently. Support cancellation, reversal, redirection, and completion notification. Let a user drag an object, pause, release it into eased or velocity-driven motion, and grab it again without a jump.

**Required overlap test.** Apply five relative movements of 100 logical units at 0, 50, 100, 150, and 200 ms. Give each a 200 ms duration. At every sample time, sum the eased displacement contributed by each movement. At 400 ms the result is exactly 500 units. Show the settled state on the next available repaint.

**Pass when** a controlled clock confirms the intermediate positions and finish time across different frame rates and late frames. Repeat with reversed input and a continuous burst lasting several seconds. Incorporate finished contributions into settled state and release their storage. A paused drag stays still. Completion fires once and frame requests stop.

## M3 — Viewport navigation and animated helpers

**Demonstrate** an optional viewport with immediate and eased scrolling, panning, and zooming. Provide helpers such as scroll_easy, pan_easy, and zoom_easy with a duration and easing function. Support keyboard, wheel, trackpad, and touch input, including focal-point pinch zoom and inertial panning.

**Composition rules.** Relative scrolling and panning add displacement. Relative zoom multiplies scale factors. Apply each zoom around its own anchor in input order. Absolute destinations retarget from the current displayed state. Preserve fractional input and timestamps even when the host combines repaint requests.

**Pass when** five 10% zoom-in requests at the same cursor position finish at 161.051% from 100%, with the same document point under the cursor. With 200 ms easing, continuous input settles 200 ms after the last sample. Test changing anchors, reversing direction, scrolling while zoomed, and selecting text through the displayed transform. Ink, text, and hit regions must agree throughout.

## M4 — Vector paths and transformations

**Demonstrate** circles, ellipses, rounded rectangles, polygons, arcs, Bézier curves, compound paths, rotation, gradients, stroke joins, caps, dashes, and fill rules. Draw a tilted ellipse, a musical slur, a crescendo, and a simple architectural plan. Keep the M0 music glyphs as a comparison.

**Pass when** paths scale cleanly, joins meet, holes remain open, and nested transforms and clips restore correctly. Keep the renderer able to accept a later deformation operation. Decide the public mesh interface when M7 establishes what the effect needs.

## M5 — Images, offscreen surfaces, and compositing

**Demonstrate** an image behind translucent text, vector shapes, and handwritten annotations. Crop, scale, mask, and fade layers independently. Render a View once to an offscreen Surface and reuse it as a thumbnail and as a moving layer. Exercise gradients and shadows.

**Pass when** cached and directly rendered content agree at the intended resolution. Instrument the demo to show that moving a cached page avoids repeated text layout and painting. Editing an annotation refreshes the affected content. Verify resource reuse and check for avoidable GPU-to-CPU copies on accelerated backends.

## M6 — Nested views and composition

**Demonstrate** a page containing an independently zoomable chart, a drawing area, a second page preview, and a floating annotation. Give each its own coordinates and clip. Route input through the active transforms and support focus, pointer capture, and independent redraw requests.

**Pass when** moving a parent carries its children with it, child drawing respects the parent clip, and the intended child receives each interaction. A captured drag continues across view boundaries and ends cleanly on cancellation. Updating one child allows unrelated cached content to be reused.

## M7 — Interactive page curl and surface deformation

**Demonstrate** turning a three-page document forward and backward with a finger, stylus, or mouse. Grab a corner or another point along the edge. Bend the page beneath the pointer, reveal the reverse side and underlying page, and move the shading and cast shadow with the curl. Preserve handwritten annotations on their page.

Use the offscreen content from M5. A textured mesh is one possible implementation. Keep reusable deformation and compositing operations in the graphics library. Keep curl mathematics in the demo or a reusable effects module. The application chooses the next page and decides whether the turn completes.

**Pass when** the grabbed point follows the pointer, holds still during a pause, and reverses without jumping. Release at different positions and velocities to complete or cancel a turn. Grab the page again during automatic motion. Verify front and back orientation, page order, shadows, and ink at several display scales. Confirm that static page content is reused throughout the turn and the app returns to idle.

## M8 — Advanced typography and text interaction

**Demonstrate** a selectable paragraph with mixed fonts, sizes, colors, ligatures, combining marks, bidirectional text, and font fallback. Click between characters, move the caret, and select across wrapped lines. Use the same text measurements for rendering, selection, and chord placement.

**Pass when** valid caret positions map consistently between text and screen coordinates, including ambiguous boundaries with a defined caret affinity. Selection follows visible glyphs at different zoom levels. Test complex characters and right-to-left runs. The consuming application owns text storage, editing, and undo.

## M9 — Printing and surface independence

**Demonstrate** the same annotated page on screen, in print preview, as a PNG, and as a PDF on every target. Include formatted text, musical notation, images, paths, transparency, and ink. Verify physical units, embedded fonts or equivalent outlines, and vector quality.

**Pass when** exported files reopen successfully, preserve page dimensions, and match the reference layout. Print the PDFs at actual size on the same printer and overlay the sheets. Measure a known line and compare text wrapping, chord anchors, stem joins, and handwriting. Record any rasterized regions and why they were needed.

## M9.5 — Public API refinement and compatibility

**Demonstrate** a small consumer that creates a surface, draws a view with paths, brushes and formatted text, handles input, and exports the same content using the documented public SDK. Provide named, typed operations for everyday tasks in C, C++, Swift and TypeScript. Keep command encoding and renderer details behind the interface. Document ownership, error handling, coordinate units, threading, teardown and host-driven redraws.

**Pass when** clean consumers on Windows, macOS, Linux and WebAssembly use the same pinned SDK candidate through the applicable bindings. Require matching layout and interaction results, M0–M9 regressions, invalid-input and lifetime tests, and compatibility checks against the previously accepted public contract. Preserve ABI 1 for compatible additions. Explicitly version and document any unavoidable break and test the migration. Verify continuous and event-driven hosts retain scheduling and presentation. Record example code, API reference, compatibility policy and review results before M10.

## M10 — Performance and resource management

**Demonstrate** scrolling, zooming, annotating, resizing, and turning pages in a 100-page document with 100,000 characters, thousands of vector objects, hundreds of strokes, images, and concurrent animations. Run this workload through the M9.5 public interface. Exercise graphics resource loss and recovery where supported.

**Pass when** each target meets the agreed frame-time, input-latency, and memory budgets on named reference hardware. Set budgets before testing using earlier measurements. Report typical and slow frames, peak memory, cache behavior, and idle activity. Repeat the workload to detect growing resource use. Verify recovery preserves the document and annotations.

## GPU rendering milestones before M11

Scott approved builds through M10.7, authorized M10.8 and added M10.95 to the plan. Retain a single SDK contract, deterministic CPU fallback, host-owned scheduling and presentation, and all four Actions targets at every step. No external project dependencies or shared checkouts.

- [ ] **M10.6 · Resident surfaces and direct presentation**. Add an opt-in SDK target for drawing to a host-owned destination. Keep layer textures resident across frames. Verify reuse, eviction, invalidation, resize, device loss, CPU recovery and visual error. Count transfers and separate test captures from live frames. Compare real hosts at both densities. No implicit full-frame GPU readback on direct frames.
- [ ] **M10.7 · Native GPU backends**. Implement Direct3D 12 on Windows, Metal on macOS and Vulkan on Linux behind the SDK boundary. Exercise explicit backend selection, adapter identification, presentation, device loss, cleanup and fallback without exposing implementation types to portable consumers.
- [ ] **M10.8 · Browser rendering**. Add WebGPU with WebGL2 and CPU fallback. Test capability negotiation, device loss, resizing, resource limits and visual parity. Repeat desktop checks.
- [ ] **M10.9 · Physical acceptance**. Benchmark the same scenes, viewport sizes, densities and inputs on named reference devices with agreed budgets. Record adapter, renderer, cold and steady frame times, percentiles, input latency, memory, transfers, idle and visual sign-off. Software drivers never substitute for hardware acceptance.

- [ ] **M10.95 · Full GPU integration**. After M10.9 and before M11, use the physical baselines to evaluate and integrate automatic acceleration for everyday drawing, ink, text, animation, zoom and page transitions. Keep CPU fallback and visual parity. Preserve the public API, SDK ownership of graphics resources and host control of scheduling and presentation. Repeat all four platform checks, compare input latency, memory and transfers, and obtain device sign-off before changing defaults.

- [ ] **M10.96.01 · Regional invalidation and retained composition**. One combined task before M11. Scott authorized the hosted work with prior device reviews still open.
  - [x] A–B. Accumulate damage and track old and new View coverage, visibility, focus, size, local edits and subtree removal.
  - [x] C–F. Regional CPU repaint, partial texture updates, cached View composition, transformations, merging and fallback.
  - [x] G. Live diagnostics and optional update outlines.
  - [x] H automated. Four-platform comparison, idle, transfer accounting and regression tests, preview 154.
  - [ ] H manual. Verify physical device performance, artifacts, clipping, transparency, recovery, scaling and input before acceptance.

M11 stays queued for native integration and cumulative acceptance after these checks.

## M11 — Native application integration

**Demonstrate** the drawing area embedded in a native application on each desktop and in a web page. Use platform controls for navigation, pen settings, and zoom. Exercise keyboard focus, accessibility, display changes, resizing, and repeated creation and disposal of drawing areas.

**Pass when** each host feels native and the same page still passes the M0 visual comparisons. Keyboard shortcuts reach the focused component, platform controls work alongside drawing gestures, and closing a view releases its resources. Run the complete M0–M11 regression suite, including M9.5 public consumer checks, on all four targets.

## Milestone review

For each milestone, record what a tester should try, the expected result, and what actually happened on each target. Include links to the builds, screenshots, PDFs where applicable, and performance measurements. Identify any failed or pending checks and the work needed to close them. Mark the milestone complete only after all four targets pass.

## 8. Acceptance record and handoff

Maintain one report per milestone in the Lab. Include checkpoint locations, build usage and the remaining verification budget when known. Use one row per scenario and target. Include any applicable physical iPad checks alongside the four required targets.

| Scenario | Target and hardware | Expected | Observed | Status | Evidence |
| --- | --- | --- | --- | --- | --- |
| Clean consumer launch | Fill in OS, architecture and IDE | Pinned binaries load | Record result | Unrun | Add run link |

Record the SDK and Lab commits, version, renderer, test configuration, tolerance rationale, measured results, captures, download links and any human verification. Keep a short `STATUS.md` with the current milestone, last passing revision pair, remaining checks and exact next command. On resumption, inspect both pins and the report before continuing.

At each handoff give Scott the repository links, the four build results, platform-specific launch steps, filenames, what to try and what he should see. State which results were verified locally, by automated runners and by people. Include failure details and precise reproduction steps. At M11 deliver the cumulative Lab, SDK packages, public API documentation and final four-target comparison.
