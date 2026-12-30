# Packages

What an application outside this repository can depend on, how CI proves it works, and how to publish it. **Nothing is published yet**: CI builds everything up to the upload, and the upload is a command a maintainer runs ([Publishing](#publishing)).

| Package | For | Built by | Run artifact |
| --- | --- | --- | --- |
| `stavro-graphics`, `stavro-graphics-skia`, `stavro-graphics-host` (`.crate`) | Rust, on Windows, macOS and Linux | `packages.yml`, `packaging/crates.sh` | `packages-crates` |
| `StavroGraphicsKit` (SwiftPM, with an XCFramework) | macOS and iPad apps in Swift | `apple.yml`, `packaging/swift.py` | `packages-swift` |
| `stavro-graphics-web` (npm tarball) | web pages | `web.yml`, `packaging/npm.py` | `packages-npm` |
| API reference (`cargo doc`) | readers | `packages.yml`, `packaging/docs.sh` | `packages-docs` |

The host crate re-exports its code from `stavro-application`, an [experimental companion](../application/README.md) that is **not part of the library**: no compatibility is promised for it, and applications should not depend on it by name. Its `.crate` is in the same artifact only because the host does not build without it. Both are planned to leave the packaged set together ([map](sdk/REQUIREMENTS-MAP.md), step 6). `stavro-graphics` and `stavro-graphics-skia` do not depend on either.

All packages share one version, `[workspace.package]` in the root `Cargo.toml`.

**What each one lets you do.** With the Rust crates you write your own `View`. The Swift and npm packages contain the finished demonstration chart: Swift and JavaScript code can show and drive it but cannot supply a view, because a view is Rust code compiled into the binary. An application with its own views on those targets builds its own binary from the crates; `ffi/` and `web/` are the hosts to copy. The other crates here (`chart`, `demo`, `ffi`, `web`, `gtk`, `edge/win-menu`) are `publish = false`.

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
stavro-graphics = "0.2"
stavro-graphics-host = "0.2"   # to embed a view as a control
stavro-graphics-skia = "0.2"   # to draw it
```

Before that, unpack the `.crate` files (they are `tar.gz`) and add them to the application's `.cargo/config.toml` or `Cargo.toml`; the dependencies above stay as they are:

```toml
[patch.crates-io]
stavro-graphics = { path = "packages/stavro-graphics-0.2.0" }
stavro-graphics-skia = { path = "packages/stavro-graphics-skia-0.2.0" }
stavro-graphics-host = { path = "packages/stavro-graphics-host-0.2.0" }
stavro-application = { path = "packages/stavro-application-0.2.0" }   # for the host crate
```

The last two lines are needed only with the host crate.

**Moving from an earlier 0.2.0 package:** a project that uses `stavro-graphics-host` must add the `stavro-application` line. The host crate now depends on it, it is on no registry, and Cargo stops with "no matching package named `stavro-application` found" without it. No Rust code has to change.

The first build downloads a prebuilt Skia. Linux also needs the fontconfig and FreeType development packages. The smallest complete application is [packaging/consumers/rust](../packaging/consumers/rust/src/main.rs).

The fonts inside `stavro-graphics-skia` are under the SIL Open Font License 1.1, beside the crate's own MIT OR Apache-2.0. An application must ship their notices.

### Swift

Unzip `StavroGraphicsKit-<version>.zip`, which contains the XCFramework, rename the folder to `StavroGraphicsKit` and depend on it by path (or drag it into an Xcode project):

```swift
dependencies: [.package(path: "../StavroGraphicsKit")],
targets: [.target(name: "App", dependencies: [
    .product(name: "StavroGraphicsKit", package: "StavroGraphicsKit"),
])]
```

macOS 14 and iOS 17 or later, arm64 only (Mac, iPad and the simulator on Apple silicon). `StavroGraphicsKit` is the product with the views.

To depend on a URL, SwiftPM needs a Git repository with `Package.swift` at its root, which this one does not have. `StavroGraphicsKit-<version>-source.zip` is the content of such a repository: the same package, with a manifest that downloads `StavroGraphicsRust-<version>.xcframework.zip` from this repository's GitHub release and checks its checksum. See [Publishing](#swift-1).

### Web

```sh
npm install ./stavro-graphics-web-0.2.0.tgz      # once published: npm install stavro-graphics-web
```

```js
import { mount } from "stavro-graphics-web";
await mount(element, { baseUrl: "/stavro/" });   // a copy of the package's dist folder
```

`baseUrl` can be left out when the package's files are served as they are. One mount per page. If Skia cannot use the WebGL context, the page reloads once with `?renderer=cpu`. TypeScript types are included. The [package README](../packaging/npm/README.md) has the details.

## Proof: clean projects

Each target has a small project in `packaging/consumers` which CI copies out of the repository and builds against the downloaded artifact only.

| Project | Runs on | What it proves |
| --- | --- | --- |
| `rust` | Linux, Windows, macOS | A view of its own is drawn to pixels and to a PDF, and pressed through `DrawingArea`. The script fails unless Cargo resolved every library crate to the unpacked packages. Every baseline path of the host crate is named against the packaged adapter ([below](#compatibility)). |
| `swift` | macOS; built for the iOS simulator | The AppKit view and its controller render, and a click selects a word. The iPad view compiles. The `-source` manifest names the checksum of the packed XCFramework. |
| `web` | headless Chromium, WebGL 2 and CPU | The tarball installs, its types compile and the mounted area draws. |

```sh
packaging/crates.sh                    # --allow-dirty with uncommitted changes
python3 packaging/rust-consumer.py dist/packages/crates /tmp/clean-rust

./scripts/web.sh build && packaging/npm.py
packaging/npm-consumer.sh dist/packages/npm /tmp/clean-web

./scripts/apple-xcframework.sh && packaging/swift.py          # macOS
packaging/swift-consumer.sh dist/packages/swift /tmp/clean-swift
```

Not proved before a release: SwiftPM downloading the XCFramework from its URL. The iPad view is compiled, not run, and no package is tried on a real iPad.

## Compatibility

Versions follow [Semantic Versioning](https://semver.org/) as Cargo reads it: while the version is 0.x, `0.2.1` must work for code written against `0.2.0`, and a break needs `0.3.0`. The promise covers the public API of `stavro-graphics`, `stavro-graphics-skia` and `stavro-graphics-host`, not that of `stavro-application`. It does not cover pixels, the Swift and JavaScript APIs (no tool compares them; list their breaks in the changelog) or the minimum Rust version.

**CI enforces it.** The API compatibility job runs `packaging/check-api.sh`, which compares the crates with the commit named in `packaging/api-baseline` using [cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks). Removing or changing something public fails; adding passes. The tool finds most breaks, not all: a parameter's changed type, for example, can get through. The packaged consumer and `tests/m0_painter.rs` catch some of the rest, and review has to catch the others.

**The host crate has two checks of its own**, because cargo-semver-checks does not follow a re-export into another crate and would report all of `stavro-graphics-host` as removed:

| Check | What it compiles | Covers | Does not cover |
| --- | --- | --- | --- |
| Joined source, in `packaging/check-api.sh` | A stand-in in `target/`: the host's real `lib.rs` with the real source of `stavro-application` as a module in it. **Not the crate that users get** | Everything the tool compares for the other crates, derived and auto traits included, in what the host re-exports | **Hand-written trait implementations**: one that is removed or asks for more passes. The packaged crate, its manifest and its dependency on the companion; what `stavro-application` offers beyond the host's names |
| Named paths, in `packaging/rust-consumer.py` | `packaging/consumers/rust/tests/host_paths.rs` against the packaged adapter, on Linux, Windows and macOS | Every module, item, field and method of the baseline's host can be reached, with its type, and every hand-written trait implementation is there, with no more bounds | Derived and auto traits; behaviour, which the tests in `application/` cover |

Each has a negative control in CI. `check-api.sh --self-test` loses a re-export and renames a function; `rust-consumer.py` removes each re-export from the packaged adapter in turn, then removes and tightens `Default for Hooks` in the packaged companion. `packaging/host-paths.py` proves that the list of paths and implementations is right and complete: it compiles it against the baseline's own host and compares it with rustdoc's list.

All of this is temporary. It goes away when the host and the companion leave the packaged set ([map](sdk/REQUIREMENTS-MAP.md), step 6). Until then the baseline must be a commit whose host still holds its own code; both scripts refuse any other.

**Moving the baseline** (always in a commit that says why):

- *After a release*, set it to the tag, for example `v0.2.0`.
- *A break before the version is released*: commit the change with a **Breaking** line in the changelog, then set the baseline to that commit in a second commit.
- *A break after the version is released*: raise the version to the next incompatible one in the same change (`0.2.x` to `0.3.0`). The job then allows breaks, and checks nothing useful until the baseline moves too. Move it once the new API settles, at the latest on release.

The baseline is a commit until there is a `v0.2.0` tag, so it has to stay in the history: a squash or rebase merge drops it and the job then fails with a message that says so. v0.1.0 is not the baseline because the API had already changed incompatibly since (see the changelog), which is why the version is 0.2.0.

### New `Painter` methods

Everything after M0 on `Painter` has a default, so a painter that implements only the M0 methods compiles and keeps compiling. A default does the nearest honest thing with the M0 methods (a clip path clips to its bounds, a layer draws without its effect) or draws nothing, and either way calls `Painter::unsupported`, so that a surface can report it. A view that has an alternative asks `Painter::supports(Capability)` first.

A new method therefore needs a default body, a `Capability` variant if the default cannot do the whole job, and an answer in `SkiaPainter`. `tests/m0_painter.rs` holds a painter with only the M0 methods; a method without a default breaks its build.

## Publishing

For a maintainer with the accounts; CI has no credentials for any registry. First cut the release as in [RELEASING.md](RELEASING.md), so that every file comes from the tagged commit's runs. Check that the names of the four crates below and the npm name are still free. A published version can never be replaced, only yanked or deprecated.

### Rust

From a clean checkout of the tag:

```sh
cargo login
cargo publish --locked -p stavro-graphics -p stavro-graphics-skia -p stavro-application -p stavro-graphics-host
```

This would also publish the experimental `stavro-application`, which the host crate needs. Settle that first: leaving out both is the planned set.

Cargo uploads them in dependency order and waits for each. To publish one at a time, use the order core, skia, application, host. docs.rs then builds the API reference.

### Web

With the tarball from the tag's `packages-npm` artifact:

```sh
npm login
npm publish ./stavro-graphics-web-0.2.0.tgz --access public
```

### Swift

Take all files from **one** `packages-swift` artifact, because the source package holds the checksum of that build's XCFramework.

1. Upload the XCFramework to the GitHub release, where the manifest expects it:

   ```sh
   gh release upload v0.2.0 StavroGraphicsRust-0.2.0.xcframework.zip
   ```

2. Commit the content of `StavroGraphicsKit-0.2.0-source.zip` to its own repository and tag it. The first time, create that repository, for example `gh repo create devswartz/stavro-graphics-swift --public --clone`. In its checkout:

   ```sh
   unzip -o ../StavroGraphicsKit-0.2.0-source.zip && cp -R StavroGraphicsKit-0.2.0/. . && rm -r StavroGraphicsKit-0.2.0
   git add -A && git commit -m "StavroGraphicsKit 0.2.0" && git tag 0.2.0 && git push origin HEAD 0.2.0
   ```

Applications then use `.package(url: "https://github.com/devswartz/stavro-graphics-swift", from: "0.2.0")`. Try that in an empty project once; it is the step CI cannot run beforehand.
