# StavroGraphicsKit

**Companion demo artifact.** This package is not part of the Graphics SDK, which is the Rust crates `stavro-graphics` and `stavro-graphics-skia`. It holds the project's demonstration chart and the experimental companion `stavro-application`.

The Swift package of [Stavro Graphics](https://github.com/devswartz/stavro-graphics), for macOS 14 and iOS 17 or later on Apple silicon: native views over the Rust and Skia engine in `StavroGraphicsRust.xcframework`.

```swift
import StavroGraphicsKit

let controller = try ChartController(page: .macWindow)
let view = ChartNSView(controller: controller)   // AppKit; ChartUIView on iPad
```

There are arm64 slices for macOS, iOS and the iOS simulator, and none for Intel.

## What it shows

The views show the project's demonstration chart. Swift code cannot supply its own view: a view is Rust code, built into the XCFramework with the `stavro-graphics`, `stavro-application` (experimental) and `stavro-graphics-skia` crates. The repository's `ffi/` crate and `scripts/apple-xcframework.sh` show how.

## Licence

MIT OR Apache-2.0. The binary contains third-party software (`THIRD-PARTY-NOTICES`) and fonts under the SIL Open Font License 1.1 (`Fonts`). Ship those notices with your application.
