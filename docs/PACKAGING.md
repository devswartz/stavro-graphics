# Packages

The SDK is one Rust crate to use, `stavro-graphics-sdk`, and the two it is made of: `stavro-graphics` (the portable part) and `stavro-graphics-skia` (the renderer). Platforms, limits and evidence are in the [handoff](sdk/HANDOFF.md). This page says how to use them outside this repository, how CI proves they work, and how to publish them. CI also builds two demo artifacts, for Swift and for the web, which are not part of the SDK. **Nothing is published yet**: CI builds everything up to the upload, and the upload is a command a maintainer runs ([Publishing](#publishing)).

| What | For | Built by | Run artifact |
| --- | --- | --- | --- |
| **SDK:** `stavro-graphics-sdk`, `stavro-graphics`, `stavro-graphics-skia` (`.crate`) | Rust, on Windows, macOS and Linux | `packages.yml`, `packaging/crates.sh` | `packages-crates` |
| **SDK, compiled:** one `.tar.gz` for one exact Rust version and target | Rust, on Windows x64, macOS arm64 and Linux x64 | `packages.yml`, `packaging/bundle.py` | `packages-bundle-<platform>` |
| **SDK:** API reference of the three crates (`cargo doc`) | readers | `packages.yml`, `packaging/docs.sh` | `packages-docs` |
| **Companion demo artifact:** `StavroGraphicsKit` (SwiftPM, with an XCFramework) | macOS and iPad apps in Swift | `apple.yml`, `packaging/swift.py` | `packages-swift` |
| **Companion demo artifact:** `stavro-graphics-web` (npm tarball) | web pages | `web.yml`, `packaging/npm.py` | `packages-npm` |

**Not in the SDK:** `stavro-application`, an [experimental companion](../application/README.md) for interactive programs, and `stavro-graphics-host`, an adapter that re-exports it under older paths. Both are crates of this workspace that are not packaged (`publish = false`), like `chart`, `demo`, `ffi`, `web`, `gtk` and `edge/win-menu`. Use them from a checkout ([below](#from-the-host-crate-to-030)). The interactive types, such as `View`, are defined in the companion since 0.3.0.

All of them share one version, `[workspace.package]` in the root `Cargo.toml`.

**What each one lets you do.** With the SDK you measure text, draw to pixels, keep images and write PDFs, without a window. The Swift and npm packages contain the finished demonstration chart, built with the companion: Swift and JavaScript code can show and drive it, but cannot supply a view, because a view is Rust code compiled into the binary. An application with its own views on those targets builds its own binary; `ffi/` and `web/` are the hosts to copy.

## Checksums and identity

Every artifact folder has a `SHA256SUMS` and, for each package, a `<file>.identity.json` with its name, version, size, SHA-256, git commit, build date and toolchain. `uncommittedChanges` is `true` when the tree differed from that commit; do not publish such a build.

```sh
sha256sum -c SHA256SUMS                       # or, on any system and checking the identities too:
python3 packaging/identity.py check <folder>
```

## Using the packages

### Rust

Once published:

```toml
[dependencies]
stavro-graphics-sdk = "0.3"
```

The feature `gl` adds a surface for the current OpenGL or WebGL 2 context, and `test-support` a recording surface for tests ([README](../sdk/README.md)).

Before that, unpack the `.crate` files (they are `tar.gz`) and add them to the application's `.cargo/config.toml` or `Cargo.toml`; the dependency above stays as it is, and nothing else of this repository is needed:

```toml
[patch.crates-io]
stavro-graphics = { path = "packages/stavro-graphics-0.3.0" }
stavro-graphics-skia = { path = "packages/stavro-graphics-skia-0.3.0" }
stavro-graphics-sdk = { path = "packages/stavro-graphics-sdk-0.3.0" }
```

The first build downloads a prebuilt Skia. Linux also needs the fontconfig and FreeType development packages. The smallest complete program is [packaging/consumers/rust](../packaging/consumers/rust/src/main.rs).

The fonts inside `stavro-graphics-skia` are under the SIL Open Font License 1.1, beside the crate's own MIT OR Apache-2.0. An application must ship their notices.

#### The compiled SDK

The bundle holds the SDK as compiled `.rlib` files, with a small package that points Cargo at them. It works with **one exact Rust version**, the one in its file name, because Rust has no stable format for compiled libraries. For any other compiler or target, use the source crates above.

1. Download `packages-bundle-<platform>` from a run of `packages.yml`, check it with `SHA256SUMS`, and unpack the `.tar.gz` beside your project. Bundles of the same version for other targets unpack into the same folder.
2. Depend on that folder:

   ```toml
   [dependencies]
   stavro-graphics-sdk = { path = "../stavro-graphics-sdk-0.3.0-rustc-1.100.1" }
   ```

3. Choose the compiler in a `rust-toolchain.toml` in your project. Another one is refused with a message that names the right one.

   ```toml
   [toolchain]
   channel = "1.100.1"
   ```

The code is the same as with the source crates. Several libraries of one program can depend on the folder and pass the SDK's types to each other. No Stavro or Skia shared library is needed when the program runs. To build, Linux needs the fontconfig and FreeType development packages and a C library as new as Ubuntu 24.04's, macOS Xcode or its command line tools, and Windows the Visual Studio C++ build tools.

- The features are fixed: `gl` is in the Windows and Linux bundles, not in the macOS one. `test-support` is in none.
- A program can have one bundle, and not another copy of Skia beside it. On Windows it needs the dynamic C runtime, which is Rust's default. Programs built with the Windows bundle need the Visual C++ runtime on the computer they run on.
- `lto = "fat"` works. The SDK's own code keeps its release settings.
- A new Rust version, target, feature set or SDK version needs a new bundle: `python3 packaging/bundle.py`, with `RUSTUP_TOOLCHAIN` set to the version.

#### From the host crate to 0.3.0

Version 0.3.0 no longer packages `stavro-graphics-host` and `stavro-application`. A project that uses either one takes it from a checkout of this repository:

1. Check out the commit you want to build against, beside your project.
2. Take **all** of the crates below from that checkout, and remove the `[patch.crates-io]` lines for the packages. Types from an unpacked package and from the checkout are different types to Rust and do not work together.

   ```toml
   [dependencies]
   stavro-application = { path = "../stavro-graphics/application" }
   stavro-graphics = { path = "../stavro-graphics" }
   stavro-graphics-skia = { path = "../stavro-graphics/skia" }
   ```

3. Import from `stavro_application` what came from `stavro_graphics_host`: `DrawingArea`, `Session`, `PointerRouter` and the rest have the same names. Import `View`, `Event`, `Reply` and the other interactive types from there too: they have left `stavro_graphics` ([list](../CHANGELOG.md)).

`stavro-graphics-host = { path = "../stavro-graphics/host" }` keeps the older paths of `DrawingArea` and the rest, but not those of `View` and the types that left the core. The companion is experimental: its API may change in any commit, so stay on one commit until you choose to move. [packaging/consumers/companion](../packaging/consumers/companion/src/main.rs) is a complete example.

A project that uses only the SDK depends on `stavro-graphics-sdk = "0.3"`, adds its line to `[patch.crates-io]`, changes the folder names there and imports from `stavro_graphics_sdk`. If it only draws with functions, little else changes; the [changelog](../CHANGELOG.md) lists what does. If it implements `View` or uses input, accessibility, routing, `move_caret` or the viewport's scroll and fling, it needs the companion or its own version of them.

### Swift (companion demo artifact)

Not part of the Graphics SDK: it shows the demonstration chart.

Unzip `StavroGraphicsKit-<version>.zip`, which contains the XCFramework, rename the folder to `StavroGraphicsKit` and depend on it by path (or drag it into an Xcode project):

```swift
dependencies: [.package(path: "../StavroGraphicsKit")],
targets: [.target(name: "App", dependencies: [
    .product(name: "StavroGraphicsKit", package: "StavroGraphicsKit"),
])]
```

macOS 14 and iOS 17 or later, arm64 only (Mac, iPad and the simulator on Apple silicon). `StavroGraphicsKit` is the product with the views.

To depend on a URL, SwiftPM needs a Git repository with `Package.swift` at its root, which this one does not have. `StavroGraphicsKit-<version>-source.zip` is the content of such a repository: the same package, with a manifest that downloads `StavroGraphicsRust-<version>.xcframework.zip` from this repository's GitHub release and checks its checksum. See [Publishing](#swift).

### Web (companion demo artifact)

Not part of the Graphics SDK: it shows the demonstration chart.

```sh
npm install ./stavro-graphics-web-0.3.0.tgz      # once published: npm install stavro-graphics-web
```

```js
import { mount } from "stavro-graphics-web";
await mount(element, { baseUrl: "/stavro/" });   // a copy of the package's dist folder
```

`baseUrl` can be left out when the package's files are served as they are. One mount per page. If Skia cannot use the WebGL context, the page reloads once with `?renderer=cpu`. TypeScript types are included. The [package README](../packaging/npm/README.md) has the details.

## Proof: clean projects

Each has a small project in `packaging/consumers`. CI copies `rust`, `two-libraries`, `probes`, `window`, `swift` and `web` out of the repository and builds them against the downloaded artifact only.

| Project | Runs on | What it proves |
| --- | --- | --- |
| `rust` | Linux, Windows, macOS | **The SDK.** Text is measured and drawn to pixels, to a kept image and to a PDF, from the packaged crates alone. The same source is built for the CPU and, except on macOS, with the GPU surface compiled in; a headless run has no GL context, so nothing is drawn there. The script fails unless Cargo resolved all three crates to the unpacked packages, if any other crate of this repository is there, and if the test recorder is there without its feature. |
| `two-libraries` | Linux, Windows, macOS | **The compiled SDK**, in a job that has no checkout. Cargo is offline and has no crates. One library measures and the other draws, with the program's one font book, to pixels and to a PDF. The program also builds with fat link-time optimization, and needs only the system's shared libraries. On Linux another Rust version is refused with the bundle's message. The project `rust` is built with the bundle too. |
| `probes` | Linux, Windows, macOS | **The compiled SDK**, in the same job: the text worker, work counter, caret and sliding page probes of `sdk/tests`, unchanged, on the CPU. |
| `window` | Linux; built only on Windows, whose CI machines have no OpenGL 2 or later | **The compiled SDK in a window**, in the same job. `show` has the two libraries of `two-libraries` draw to the screen and checks the frame; `gpu-probes` runs the caret, sliding page, recording and tile probes on OpenGL, on a software driver. GLFW opens the windows, so this project alone takes crates from the registry, pinned by its lock file. |
| `companion` | Linux, Windows, macOS | The companion, from a checkout: a view of its own is drawn and pressed through `DrawingArea`. Run by `packaging/companion.sh`. |
| `swift` | macOS; built for the iOS simulator | The AppKit view and its controller render, and a click selects a word. The iPad view compiles. The `-source` manifest names the checksum of the packed XCFramework. |
| `web` | headless Chromium, WebGL 2 and CPU | The tarball installs, its types compile and the mounted area draws. |

```sh
packaging/crates.sh                    # --allow-dirty with uncommitted changes
packaging/docs.sh
python3 packaging/check-sdk.py         # needs the files of both; --self-test for its controls
python3 packaging/rust-consumer.py dist/packages/crates /tmp/clean-rust
python3 packaging/bundle.py
python3 packaging/bundle-consumer.py dist/packages/bundle /tmp/clean-bundle   # --wrong-toolchain 1.99.0, --window run

./scripts/web.sh build && packaging/npm.py
packaging/npm-consumer.sh dist/packages/npm /tmp/clean-web

./scripts/apple-xcframework.sh && packaging/swift.py          # macOS
packaging/swift-consumer.sh dist/packages/swift /tmp/clean-swift
```

`--window` needs Windows or Linux, a C compiler and CMake; on Linux also the X11 development packages (`xorg-dev`). `run` needs a display (or `xvfb-run -a`) and an OpenGL driver. To see the badge until you close the window, start `target/window/release/show` in the clean folder.

**The SDK stays separate.** `packaging/check-sdk.py` fails if the companion, the adapter or any other crate of this repository is among the shipped files, or in the dependency tree of the three crates. It counts every feature, every target, and build and dev-dependencies. Its `--self-test` puts the companion or the adapter back in a copy, once in each of those ways, and fails unless each one is reported.

**The renderer stays hidden.** `packaging/check-backend.py` reads the public API of the three crates and fails if an item, signature or re-export uses a type from outside the SDK and the standard library, or has the renderer's name. It also fails if `stavro-graphics-sdk` does not re-export exactly what the renderer crate offers. Its `--self-test` puts backend types back in a copy. The renderer crate has two features for this repository only: `_backend-access`, which exposes Skia to the demo's diagnostics, and `desktop-gl`.

Not proved before a release: SwiftPM downloading the XCFramework from its URL. The iPad view is compiled, not run, and no package is tried on a real iPad.

## Compatibility

Versions follow [Semantic Versioning](https://semver.org/) as Cargo reads it: while the version is 0.x, `0.3.1` must work for code written against `0.3.0`, and a break needs `0.4.0`. The promise covers the public API of `stavro-graphics` and `stavro-graphics-skia`, and so of `stavro-graphics-sdk`, which re-exports them. It does not cover the companion and its adapter, pixels, the Swift and JavaScript APIs (no tool compares them; list their breaks in the changelog) or the minimum Rust version.

**CI enforces it.** The API compatibility job runs `packaging/check-api.sh`, which compares those two crates with the commit named in `packaging/api-baseline` using [cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks). Removing or changing something public fails; adding passes. The tool finds most breaks, not all: a parameter's changed type, for example, can get through. The packaged consumer and `tests/m0_painter.rs` catch some of the rest, and review has to catch the others. As a negative control, `check-api.sh --self-test` makes a public method of each crate private in a copy and fails unless the same comparison reports both. It therefore also fails while the version is ahead of the baseline, when breaks are allowed.

**Moving the baseline** (always in a commit that says why):

- *After a release*, set it to the tag, for example `v0.3.0`.
- *A break before the version is released*: commit the change with a **Breaking** line in the changelog, then set the baseline to that commit in a second commit.
- *A break after the version is released*: raise the version to the next incompatible one in the same change (`0.3.x` to `0.4.0`), then set the baseline to that commit in a second commit. In between the comparison allows every break, and the self-test fails to say so.

The separation of the SDK ([map](sdk/REQUIREMENTS-MAP.md)) takes several breaking steps, all within 0.3.0. The baseline moves after each finished one, so the check keeps guarding everything the next step does not mean to change.

The baseline is a commit until there is a `v0.3.0` tag, so it has to stay in the history: a squash or rebase merge drops it and the job then fails with a message that says so.

### New `Painter` methods

Everything after M0 on `Painter` has a default, so a painter that implements only the M0 methods compiles and keeps compiling. A default does the nearest honest thing with the M0 methods (a clip path clips to its bounds, a layer draws without its effect) or draws nothing, and either way calls `Painter::unsupported`, so that a surface can report it. A view that has an alternative asks `Painter::supports(Capability)` first.

A new method therefore needs a default body, a `Capability` variant if the default cannot do the whole job, and an answer in `SkiaPainter`. `tests/m0_painter.rs` holds a painter with only the M0 methods; a method without a default breaks its build.

## Publishing

For a maintainer with the accounts; CI has no credentials for any registry. Nothing goes to a registry without the owner's decision, and the Swift and web steps publish companion demo artifacts, not the SDK. First cut the release as in [RELEASING.md](RELEASING.md), so that every file comes from the tagged commit's runs. Check that the names of the three crates and the npm name are still free. A published version can never be replaced, only yanked or deprecated.

### Rust

From a clean checkout of the tag:

```sh
cargo login
cargo publish --locked -p stavro-graphics -p stavro-graphics-skia -p stavro-graphics-sdk
```

Cargo uploads them in the order of their dependencies and waits for each. Every other crate here is `publish = false`, so Cargo refuses it. docs.rs then builds the API reference.

### Web

With the tarball from the tag's `packages-npm` artifact:

```sh
npm login
npm publish ./stavro-graphics-web-0.3.0.tgz --access public
```

### Swift

Take all files from **one** `packages-swift` artifact, because the source package holds the checksum of that build's XCFramework.

1. Upload the XCFramework to the GitHub release, where the manifest expects it:

   ```sh
   gh release upload v0.3.0 StavroGraphicsRust-0.3.0.xcframework.zip
   ```

2. Commit the content of `StavroGraphicsKit-0.3.0-source.zip` to its own repository and tag it. The first time, create that repository, for example `gh repo create devswartz/stavro-graphics-swift --public --clone`. In its checkout:

   ```sh
   unzip -o ../StavroGraphicsKit-0.3.0-source.zip && cp -R StavroGraphicsKit-0.3.0/. . && rm -r StavroGraphicsKit-0.3.0
   git add -A && git commit -m "StavroGraphicsKit 0.3.0" && git tag 0.3.0 && git push origin HEAD 0.3.0
   ```

Applications then use `.package(url: "https://github.com/devswartz/stavro-graphics-swift", from: "0.3.0")`. Try that in an empty project once; it is the step CI cannot run beforehand.
