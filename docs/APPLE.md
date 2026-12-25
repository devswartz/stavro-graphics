# Apple hosting (M0 hosting)

The engine runs inside native Apple views: an AppKit `NSView` on macOS and a
UIKit `UIView` wrapped for SwiftUI on iPad, each with native toolbars. Rust
reaches Swift through one UniFFI crate. The `stavro-graphics-demo` binary
stays the headless PDF exporter; the macOS app can also export headlessly.

```
stavro-graphics (portable, forbid unsafe)
  └ stavro-graphics-skia (raster + PDF surfaces, forbid unsafe)
     └ stavro-graphics-demo (FixtureChart view, forbid unsafe)
        └ stavro-graphics-ffi (UniFFI edge, deny unsafe)         ffi/
           └ StavroGraphicsRust.xcframework (staticlib slices)   scripts/apple-xcframework.sh
              └ StavroGraphicsKit (Swift package)                apple/StavroGraphicsKit
                 ├ StavroGraphicsCore   pure Swift: gesture maths, frame pacing
                 ├ StavroGraphicsFFI    generated UniFFI Swift
                 └ StavroGraphicsKit    ChartController, ChartNSView, ChartUIView,
                                        ChartViewRepresentable, ChartAccessibility
                    ├ Stavro Graphics M0 (macOS app)             apple/App/macOS
                    └ Stavro Graphics M0 (iPad app)              apple/App/iOS
```

## The FFI API

`ffi/src/lib.rs`, UniFFI **0.33.0** pinned exactly (`=0.33.0`) in both the
crate and the `ffi/uniffi-bindgen` binary, because the generated Swift must
match the scaffolding checksum for checksum.

| Swift | Meaning |
|---|---|
| `ChartEngine(page:viewWidth:viewHeight:deviceScale:) throws` | Lay out the fixture chart. `PageWidth` is `.ipadPortrait`, `.macWindow`, `.fixed(width:)` or `.followView` (re-wraps on resize). |
| `resize(viewWidth:viewHeight:deviceScale:) throws` | New view size in points and backing scale; may re-wrap. Keeps zoom, selection and ink. |
| `render() throws -> Frame` | RGBA8 premultiplied pixels (`width`, `height`, `stride`, `rgba: Data`) at `deviceScale`. |
| `click(x:y:time:) -> Reply` | Tap or click in view points. |
| `key(key:time:) -> Reply` | `"z"` toggles zoom 100 % / 125 %; `"ArrowUp"` etc. scroll, `"+"` / `"-"` zoom about the centre, `"0"` goes home, `"i"` switches eased / immediate (M3), `"g"` eases to the M4 path gallery under the page. |
| `zoom(samples:) -> Reply` | Ordered `ZoomSample(factor:focalX:focalY:time:)` steps (pinch, magnify, toolbar). |
| `pan(dx:dy:time:) -> Reply` | Trackpad scroll or two-finger pan, view points, immediate. |
| `scroll(dx:dy:time:) -> Reply` | A discrete scroll step (wheel notch), view points; the demo eases it (M3). |
| `panEnd(vx:vy:time:) -> Reply` | A released pan's velocity (points/s); the demo continues it with inertia, and the next touch-down catches it (M3). |
| `viewportSummary() -> String`, `viewportCheck() throws -> String` | The displayed viewport as JSON; the M3 acceptance suite (also `"Stavro Graphics M0" --viewport-check`). |
| `pathsCheck() throws -> String` | The M4 vector path suite: joins, fill-rule holes, nested transform/clip restore, scaling, unchanged M0 glyphs, the gallery reference capture (also `"Stavro Graphics M0" --paths-check`). |
| `stylus(samples:) -> Reply` | `StylusSample(x:y:pressure:phase:time:)` batches; pressure 0…1 reaches the view. |
| `frame(time:) -> Reply` | One animation tick (the selection fade). |
| `Reply` | `handled`, `repaint`, `wantsFrame`. The host runs a display link only while `wantsFrame` is true. |
| `textElements() -> [TextElement]` | Accessibility hook: title, sections, chords, lyric lines and the staff in reading order, with bounds in view points and a `visible` flag. |
| `state() throws -> EngineState` | Zoom, offset, selected word, page size (tests and UI). |
| `exportPdf(path:) throws -> PdfExport` | The shared M0 print sheet (`stavro_graphics_chart::export`), the same view the Linux and Windows PDFs use. |
| `bundledFonts()`, `libraryVersion()` | Diagnostics. |

Errors are `EngineError` (`Fonts`, `Layout`, `Render`, `Pdf`, `InvalidInput`,
`Stopped`) and always reach the UI: the views show a red label rather than a
blank page.

**Unsafe policy.** The ffi crate is the only first-party crate without
`forbid(unsafe_code)`. UniFFI's macros expand to `extern "C"` functions, which
`forbid` would reject. The crate uses `#![deny(unsafe_code)]`, so hand-written
`unsafe` is still an error; the reasoning is in the crate docs. No
`unsafe impl Send`: Skia objects are not `Send`, so each `ChartEngine` owns a
worker thread that holds them and calls cross a channel.

**Swift bindings are committed** (`apple/StavroGraphicsKit/Sources/StavroGraphicsFFI/stavro_graphics_ffi.swift`
and `apple/StavroGraphicsKit/Generated/include/`). Reasons: the Swift package
builds and reviews without Rust installed, and the API diff shows up in code
review. They are generated in library mode on Linux or macOS
(`scripts/gen-swift-bindings.sh`), and `scripts/gen-swift-bindings.sh --check`
(part of `scripts/macos.sh check` and so of CI) fails when they drift from the
Rust API. The XCFramework itself is never committed; CI and
`scripts/apple-xcframework.sh` build it.

## Skia feature pin for Apple

`skia/Cargo.toml` pins `skia-safe` 0.159 with
`default-features = false, features = ["binary-cache", "embed-icudtl", "pdf", "textlayout"]`.
That resolves to the prebuilt-binary key
`3efd44b091e3bab76a56-<target>-jpegd-jpege-pdf-textlayout`, and the
skia-binaries 0.159 release publishes exactly that combination for
`aarch64-apple-darwin`, `x86_64-apple-darwin`, `aarch64-apple-ios`,
`aarch64-apple-ios-sim` and `x86_64-apple-ios` (and for Linux and Windows).
Any other feature set (for example adding `svg` or `gl`, or the default
features) changes the key; if that combination is not published the build
silently falls back to compiling Skia from source, which takes about an hour
and needs Python and Ninja. Check the release assets before changing the list.

`embed-icudtl` is required: SkParagraph needs ICU data, and an iOS app has no
`icudtl.dat` next to its executable.

Apple link libraries (from `--print native-static-libs`):

- macOS: `c++`, `ApplicationServices`.
- iOS: `c++`, `CoreFoundation`, `CoreGraphics`, `CoreText`, `ImageIO`,
  `MobileCoreServices`, `UIKit`.

They are declared once in `apple/StavroGraphicsKit/Package.swift`.

## FontMgr risk test

On Apple platforms Skia's default font manager is CoreText, not FreeType. The
bundled fonts (Noto Sans, Noto Sans KR subset, Bravura) are parsed from bytes,
so a CoreText manager that cannot parse them would leave the chart without
text. `skia/tests/fontmgr.rs` checks this first: every bundled face parses,
the family names come back, and Hangul and SMuFL code points map to glyphs.
CI runs it before anything else on the macOS runner, with `--nocapture`, so
the manager line (`fontmgr: platform manager, parse-only on macos`) is in the
log.

## Hosts

Shared in `StavroGraphicsKit`:

- `ChartController` (main actor): owns the engine, forwards input, renders
  only when dirty, turns `Frame` into a `CGImage` without copying, and paces
  frames.
- `FramePacer` (Core): start the display link when a reply wants frames, stop
  it on the first tick that does not. Idle charts draw nothing.
- Gesture maths (Core, unit-tested without the engine): magnify deltas
  (`1 + m`), pinch ratios between successive cumulative scales, scroll
  classification (`ScrollInput`: precise deltas pan, wheel lines scroll by
  40 points each), Pencil force to pressure (0…1; no force reads 1).

macOS (`ChartNSView`, app in `apple/App/macOS`):

- A layer-backed, flipped `NSView` whose layer contents is the rendered `CGImage`.
- `NSToolbar`: Zoom Out, Zoom (Z), Zoom In and Export PDF (`NSSavePanel`).
- Input: click, `Z`, trackpad magnify with the cursor as focal point (each
  sample eased about its own focal point), precise scroll pans at once and
  keeps macOS's own momentum (the native inertia; touching the trackpad
  stops it), a wheel notch scrolls by an eased step, arrow keys scroll,
  + / - zoom, 0 goes home, I switches eased / immediate, G eases to the M4
  vector path gallery under the page.
- Backing scale follows `viewDidChangeBackingProperties`.
- Frames come from `NSView.displayLink` (macOS 14), which runs only while frames are requested.
- Headless mode: `Stavro Graphics M0 --export-pdf <path>` prints the
  placements JSON and exits (used by `scripts/macos.sh package` and CI).

iPad (`ChartUIView`, `ChartViewRepresentable`, app in `apple/App/iOS`):

- A SwiftUI `NavigationStack` with a toolbar (zoom out, Z, zoom in, export through `.fileExporter`).
- Gestures: tap, pinch with its focal point (eased per sample, M3), and two-finger or trackpad pan. Releasing a pan sends its `velocity(in:)` as `panEnd`, which glides; the next finger down catches it (the catching tap does not select).
- Apple Pencil: `touches*` with coalesced touches; `force / maximumPossibleForce` becomes the pressure. Predicted touches stay in the host and are not sent.
- Keys: hardware `Z`, arrows (scroll), + / - (zoom), 0 (home), I (eased / immediate), G (M4 gallery). Without a keyboard, scroll down past the page to reach the gallery.
- Display scale is tracked with `registerForTraitChanges`.
- Frames come from `CADisplayLink`, which runs only while needed.

Bundle ids: iPad `com.stavrolabs.graphics.m0`, macOS
`com.stavrolabs.graphics.m0.mac`. `apple/project.yml` (XcodeGen) sets
`INFOPLIST_FILE` only. It has no `info:` block, because XcodeGen would regenerate
the plist and drop hand-written keys. The iOS plist has `UILaunchScreen`
(an empty dict), `CFBundleIconName` and an opaque 1024×1024 RGB `AppIcon`
(`scripts/make-app-icon.py`).

### M11: native menus, toolbars, accessibility and windows

Since M11 both apps host the demo's shared `ChartArea` through the FFI and
build their controls from its command catalog (33 commands with ids, labels,
groups, shortcuts and check or radio state, `ChartCommands.swift`), so a menu
item, a toolbar control and a shortcut give identical state and ops.

macOS:

- **Menus.** File (New Window ⌘N, Close ⌘W, Export PDF… ⇧⌘E, Export Page…,
  Print… ⌥⌘P), Edit (the catalog's undo, redo and clear, plus Cut, Copy,
  Paste and Select All for text fields), View, Navigate, Pen and Window.
  Every catalog command is an item with the catalog's key equivalent, and
  `validateMenuItem` sets enabled and check state from the engine. ⌘P is
  the catalog's print preview, so the system print panel takes ⌥⌘P.
- **Toolbar.** An `NSToolbar` with navigation (previous, next), a card
  popup, zoom with a percent readout, a tool segment, colour and width
  popups, and undo and redo. No toolbar control takes first responder, so
  the chart keeps the keyboard.
- **Keys.** Plain shortcuts reach the chart only while it is first
  responder. The text card takes typing and ⌘Z; the open print preview
  takes its plain keys.
- **Windows.** ⌘N opens another window with its own engine; ⌘W closes it,
  and its engine, views and controller are released.
- **Accessibility.** The area's tree is exposed as `NSAccessibilityElement`s
  per node: headings, the lyric words as buttons (`AXPress` selects), the
  staff image with its description, the text blocks as `AXTextArea`s with
  value and selected range, increment and decrement on the document. See
  [apple/ACCESSIBILITY.md](../apple/ACCESSIBILITY.md).
- **`--integration-check [dir]`** (`apple/App/macOS/IntegrationCheck.swift`)
  drives the app in real `NSWindow`s and writes
  `m11-integration-macos-app.json`: the FFI's own integration check, 5 + 50
  window create and close cycles with live counts and memory growth
  (judged by M10 departure 15: physical footprint less the medium zone's
  dirty pages, plus any rise in allocated malloc bytes, with the Core
  Animation guard), three windows at once, menus, toolbar, keys, accessibility, a
  backing-scale change and live resizes, frame time, latency and idle. It
  is judged against [M11-BUDGETS.md](M11-BUDGETS.md); results are in
  [M11-ACCEPTANCE.md](M11-ACCEPTANCE.md).
- **`--device-check [dir]`** (`apple/App/macOS/DeviceCheckCommand.swift`)
  runs `--perf-check` and `--integration-check` and writes them with what
  the Mac is ([DEVICE-RESULTS.md](DEVICE-RESULTS.md)).

iPad:

- **Toolbar.** Previous Card, a card menu, Next, the pen controls, and on
  the right Zoom Out, the zoom percent (tapping it returns to actual size),
  Zoom (Z), Zoom In, Export PDF, Export Page and Print. The overflow menu
  has **Device Check**, the benchmark for this iPad
  ([DEVICE-RESULTS.md](DEVICE-RESULTS.md)).
- **Accessibility.** A flat list of `UIAccessibilityElement`s from the same
  tree, the root adjustable for zoom. Touch, Pencil, the toolbar and
  VoiceOver are hands-on rows, pending on Devon's iPad.

## Building

```sh
./scripts/macos.sh check     # fmt, clippy, FontMgr test first, tests, bindings drift
./scripts/macos.sh build     # XCFramework, xcodegen, unsigned macOS app
./scripts/macos.sh package   # + ad-hoc sign, .app tar.gz, the app's own PDF validated with poppler
./scripts/macos.sh export    # headless demo PDF, validated with poppler
```

`STAVRO_APPLE_TARGETS` picks the Rust targets for the XCFramework (default
for `macos.sh`: the host's darwin target; CI: `aarch64-apple-darwin
aarch64-apple-ios aarch64-apple-ios-sim`). More apps and instructions are in
[apple/README.md](../apple/README.md).

## CI

`.github/workflows/apple.yml` (`macos-15`) runs on push, pull_request and
workflow_dispatch; a newer push to a pull request cancels the running build.
It is the only macOS CI: the macOS leg of `m0-desktop.yml` was dropped so the
same thing is not built twice. It does the following, in order:

1. Selects Xcode 27, falling back to 26, and fails fast if neither is present.
2. Runs the FontMgr test.
3. Runs `macos.sh check`.
4. Builds the XCFramework (arm64 macOS, iOS device and iOS simulator).
5. Runs `swift test`, then the same package tests with `xcodebuild test` on an iPad simulator (this is where the iOS-only tests run), then packs the Swift package (`packages-swift`), which the `swift-consumer` job tries in a clean project afterwards ([PACKAGING.md](PACKAGING.md)).
6. Runs `macos.sh package`: the macOS app, ad-hoc signed and tarred, plus its headless PDF validated with Homebrew poppler.
7. Runs the demo PDF export.
8. Builds the iOS Simulator and unsigned iOS device builds.
9. Uploads the app tar.gz (`Stavro-Graphics-M0-macos-arm64-<sha>-r<attempt>.tar.gz`) and both PDFs.
10. Runs the M10 performance suite (the demo window and the app through the FFI) and uploads `m10-comparison-macos-arm64-<sha>-r<attempt>`.
11. Runs the M11 checks: the core's `--integration-check` and `--regression-check`, then the app's own `--integration-check`, and uploads `m11-comparison-macos-<sha>-r<attempt>` (`m11-integration-macos.json`, `regression-macos.json` and `.md`, `app/m11-integration-macos-app.json`) whether or not they pass.

The `testflight` job is **enabled** and **dispatch-only**: it runs only on `workflow_dispatch`, never on push or pull requests (so never with a fork's code). Start a build by hand with `gh workflow run apple.yml -R devswartz/stavro-graphics --ref main`. It does the following:

1. Installs the distribution certificate and App Store profile from secrets into a keychain that exists only for the job, after checking that the profile is for `com.stavrolabs.graphics.m0`, is a distribution profile, contains that certificate and has not expired (a warning when under 30 days are left).
2. Switches only the iPad app target to manual signing in the XcodeGen spec on the runner (`scripts/ci-manual-signing.py`, with a self-test), then generates the project. The Swift package targets take no profile, so these settings are not passed on the command line.
3. Sets version `0.1.<run>` and a literal `CFBundleVersion` with PlistBuddy.
4. Archives and exports with manual signing, **without** `-allowProvisioningUpdates` and without an API key, and checks that the exported IPA is signed by the stored identity.
5. Runs `altool --validate-app` and stops on any `FAILED`.
6. Only then runs `altool --upload-app`.
7. Deletes the keychain, the profile and the key file, even on failure.

### TestFlight signing

**One long-lived identity, no certificate per run.** The job used to sign in the cloud (`xcodebuild -allowProvisioningUpdates` with the App Store Connect key). Every fresh runner then minted a new *Apple Development* certificate, and the Apple team, which other projects share, reached its certificate limit ("Choose a certificate to revoke", exit 65). Now the job only uses what the secrets hold: xcodebuild never talks to the developer portal, so a run cannot create, renew or revoke a certificate or a profile.

Repository secrets:

| Secret | Contents |
|---|---|
| `APPLE_DIST_P12_BASE64` | Base64 of a `.p12` holding the **Apple Distribution** certificate and its private key. The private key exists only here: it was generated locally, sent to Apple as a CSR, and the local copy was shredded. |
| `APPLE_DIST_P12_PASSWORD` | The `.p12` password. |
| `APPLE_APPSTORE_PROFILE_BASE64` | Base64 of the **App Store** provisioning profile for `com.stavrolabs.graphics.m0`, issued for that certificate. Its name is read from the profile, so a renewed profile may have any name. |
| `ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_PRIVATE_KEY` | App Store Connect API key, now used only by `altool` to validate and upload. |

`APPLE_TEAM_ID` is no longer read; the team comes from the profile.

The iPad app is the only target that is uploaded. It has no app extensions and no entitlements file, so one profile covers it. Adding an extension or a capability needs a profile for each bundle id (and an updated profile after a capability change) plus an entry in the job's `provisioningProfiles`.

**Renewal (expires 2027-12-16).** The certificate and the profile both expire on **2027-12-16**. From 30 days before, the job prints a warning; after that date it fails at the first signing step with a message pointing here. To renew:

1. Generate a new RSA 2048 key and CSR locally, in a private temporary directory.
2. Create an Apple Distribution certificate from the CSR (App Store Connect API `POST /v1/certificates`, type `DISTRIBUTION`, or the developer portal).
3. Create an `IOS_APP_STORE` profile for `com.stavrolabs.graphics.m0` with that certificate (`POST /v1/profiles`).
4. Pack key and certificate into a `.p12` (`openssl pkcs12 -export -legacy`, because macOS `security import` rejects the newer default encryption) with a fresh random password.
5. Pipe each value straight into `gh secret set` (`base64 < dist.p12 | gh secret set APPLE_DIST_P12_BASE64`, and so on). Then shred the local files.
6. Dispatch the workflow once and check the run validates and uploads.
7. Revoke the old distribution certificate only after the new one has shipped a build. The team is shared, so revoke that certificate **by id**, never by name.

A profile also becomes invalid early if its certificate is revoked or if the App ID's capabilities change. Either way the signing step fails visibly; create a new profile as in step 3.

The team allows only a few Apple Distribution certificates, and other projects share them. Reuse this one; do not create one per branch or per run.

### First macOS CI run

1. Push the branch, or run "Stavro Graphics Apple" from the Actions tab. Pushing `.github/workflows/` needs a token with the `workflow` scope.
2. Read the "FontMgr" step log first: four tests and the manager line. A failure there means CoreText cannot parse the bundled fonts, and nothing after it is meaningful.
3. If the XCFramework step is slow (over 10 minutes per target), Skia is compiling from source because the binary key did not match. Check the `skia-bindings` build log for the key.
4. Download the artifact on an Apple silicon Mac:
   1. `tar xzf Stavro-Graphics-M0-macos-arm64-*.tar.gz`
   2. `xattr -dr com.apple.quarantine "Stavro Graphics M0.app"`
   3. Open the app.
   4. Compare `Stavro-Graphics-M0-macos-app.pdf` with the Linux and Windows sheets.

## Verification status (M0 hosting)

**Verified on Linux (x86_64):**

- `cargo fmt`, `clippy -D warnings`, and the full workspace tests, including the ffi crate's 12 engine tests.
- Swift binding generation and the drift check.
- The skia-binaries key resolves for the pinned features.

**Verified on a local Intel Mac** (macOS 15, Xcode 26.3, x86_64, with no iOS simulator runtime installed):

- The FontMgr test, first, passes 4/4 with the CoreText manager.
- Workspace `cargo test`: 67/67, with poppler on `PATH`.
- An XCFramework for `x86_64-apple-darwin` and `aarch64-apple-ios`.
- `swift test`: 12/12, of which 5 run against the real Rust engine.
- `xcodegen generate`.
- Unsigned Release `xcodebuild` of the macOS app.
- The app's headless `--export-pdf`, validated with poppler (`scripts/validate-pdf.py`: every check passes).
- The demo's headless export through `scripts/macos.sh export`.
- Cross-platform comparison: the app's PDF, the demo's macOS PDF and the Linux PDF rasterise to identical pixels (`pdftoppm -r 100`, an empty difference image).
- `scripts/macos.sh package`: the ad-hoc signed `.app` tar.gz, and the app's own PDF validated with poppler, all 21 checks.
- The app, unpacked from that tar.gz, launches in a GUI session. Checked through the accessibility API (System Events), because the remote session cannot take screenshots:
  - The window "Stavro Graphics M0" has the native toolbar: Zoom Out, Zoom (Z), Zoom In, Export PDF.
  - The "Chart" group exposes 29 text elements in reading order with top-down screen frames.
  - Pressing the toolbar buttons rescales and moves those elements, so the toolbar, engine, re-render and accessibility path is live.
- The Swift package builds for `arm64-apple-ios17.0` against the iPhoneOS SDK (`swift build --triple arm64-apple-ios17.0`), and the iPad app sources type-check against it, with no warnings.

**Not verified yet** (first CI run or a device):

- The arm64 macOS slice and the iOS Simulator slice.
- A full `xcodebuild` of the iPad app target. Xcode 26.3 with no iOS platform runtime installed has no `generic/platform=iOS` destination, and `actool` refuses to compile the iOS asset catalog. CI's runner has the runtimes.
- What the window looks like (no screenshot was possible remotely).
- Interactive behaviour by hand: click selection and fade, trackpad magnify, scrolling, Pencil pressure on hardware, display-link start and stop on screen.
- VoiceOver.
