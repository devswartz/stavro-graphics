# Stavro Graphics M0 on Apple

Native hosts for the shared engine: an AppKit app for macOS and a SwiftUI/UIKit
app for iPad. Design, FFI API and verification status: [docs/APPLE.md](../docs/APPLE.md).

| Path | What |
|---|---|
| `StavroGraphicsKit/` | Swift package: `StavroGraphicsCore` (pure Swift gesture and frame-pacing logic), `StavroGraphicsFFI` (generated UniFFI bindings, committed), `StavroGraphicsKit` (`ChartController`, `ChartNSView`, `ChartUIView`, `ChartViewRepresentable`) |
| `App/macOS/` | "Stavro Graphics M0" for macOS, `com.stavrolabs.graphics.m0.mac` |
| `App/iOS/` | "Stavro Graphics M0" for iPad, `com.stavrolabs.graphics.m0` |
| `project.yml` | XcodeGen spec; the generated `.xcodeproj` is not committed |
| `ACCESSIBILITY.md` | VoiceOver plan |

## Requirements

- macOS 14+ with Xcode 26 or newer.
- Rust via rustup, plus the Apple targets you build for, for example
  `rustup target add aarch64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim`.
- [XcodeGen](https://github.com/yonaskolb/XcodeGen).
- poppler (`pdfinfo`, `pdffonts`, `pdftotext`, `pdftoppm`) for the validated
  PDF export.
- An iOS platform runtime, which Xcode needs for the iPad app target (asset
  catalog and destinations). The Swift package alone builds for iOS without it:
  `swift build --triple arm64-apple-ios17.0 --sdk "$(xcrun --sdk iphoneos --show-sdk-path)"`.

## Build and run

```sh
./scripts/macos.sh build          # XCFramework for this Mac, xcodegen, unsigned app
./scripts/macos.sh package        # + ad-hoc sign, dist/macos/*.app.tar.gz and the app's PDF
open "target/xcode/Build/Products/Release/Stavro Graphics M0.app"
```

To build every Apple slice (arm64 Mac, iPad and simulator):

```sh
STAVRO_APPLE_TARGETS="aarch64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim" \
  ./scripts/apple-xcframework.sh
cd apple && xcodegen generate && open StavroGraphicsM0.xcodeproj
```

Package tests (no app, real engine): `cd apple/StavroGraphicsKit && swift test`
after building the XCFramework.

Headless print sheet from the app:

```sh
"Stavro Graphics M0.app/Contents/MacOS/Stavro Graphics M0" --export-pdf out.pdf
```

After changing the FFI API, regenerate the bindings with
`./scripts/gen-swift-bindings.sh`. `--check` reports drift, and CI fails on it.

## Running a CI build (unsigned prototype)

The CI artifact is ad-hoc signed, not notarized. To run it:

```sh
tar xzf Stavro-Graphics-M0-macos-arm64-*.tar.gz
xattr -dr com.apple.quarantine "Stavro Graphics M0.app"
open "Stavro Graphics M0.app"
```

Without the `xattr` step, Gatekeeper reports the app as damaged.

The iPad app reaches testers only through TestFlight. The workflow job for it
exists but is disabled until signing secrets are configured (see
docs/APPLE.md).

## Controls

| | macOS | iPad |
|---|---|---|
| Select a word | click | tap |
| Zoom 100 % / 125 % | `Z`, toolbar | hardware `Z`, toolbar |
| Zoom | trackpad pinch, toolbar ± | pinch, toolbar ± |
| Pan | scroll, two-finger swipe | two-finger or trackpad pan |
| Ink | — | Apple Pencil (pressure sets width) |
| Export PDF | File > Export PDF… (⇧⌘E) | toolbar (file exporter) |
| Print | File > Print… (⌥⌘P) | toolbar |
| Cards | Navigate menu, toolbar ‹ card › , `⌘[` `⌘]` | toolbar ‹ card menu › , hardware keys |
| Pen, colour, width, undo | Pen and Edit menus, toolbar | toolbar, hardware keys |

## Text input

While a text block is being edited, keys go through the platform's text system
(`ChartTextInput.swift`), and the engine keeps the text, caret and selection.

- **macOS**: `ChartNSView` is an `NSTextInputClient`: input methods with the
  candidate window beside the composed text, dead keys, press-and-hold accents,
  the character palette and dictation. Editing commands and Cmd shortcuts keep
  the shared key mapping.
- **iPad**: `ChartTextField`, an invisible `UITextInput` over the chart, is
  first responder during editing. That shows the on-screen keyboard and brings
  its input methods, autocorrect and dictation; it goes away when the text
  loses focus or the keyboard is dismissed (tap the text to get it back). The
  chart pans the edited line out from under the keyboard, as far as the page
  scrolls. There is no system selection loupe or edit menu.

## M11 application integration (macOS)

The menus (File, Edit, View, Navigate, Pen, Window) and the toolbar are built
from the engine's command catalog (`commandCatalog()`): ids, labels, radio
sets and shortcuts. Menu items validate and check from `controls()`. Toolbar
controls never take keyboard focus, so keys reach the chart only while it is
first responder (`takesShortcut` decides which keys the area keeps, e.g. ⌘Z
in a focused text block and plain keys in the print preview). File > New
Window (⌘N) opens another window with its own engine; closing one releases
it.

`--integration-check [dir]` drives the real app in CI: menus and toolbar
during a stroke, key routing, accessibility, display scale and live resize,
55 window open/close cycles against live counts and memory growth, frame time,
latency and idle frames. It writes `m11-integration-macos-app.json` to `dir`.
