# SDK extraction baseline

The last verified working revision before any code moves for the SDK extraction
(requirement A01). Written 2026-12-30.

## Revision

| | |
| --- | --- |
| Commit | `485057f349e94a3b6e260380db48e105e4b8eef6` (2026-12-28) |
| Tag | `sdk-extraction-baseline`, annotated, **local only, not published** |
| Workspace version | 0.2.0, edition 2021 |
| Compared with | `main` on GitHub was at the same commit: no difference |
| Pending edits | None: no uncommitted, untracked or stashed changes, and no local branch with commits missing from `main` |

A fresh clone does not have the tag. The commit ID is the durable reference.

To look at or build the baseline without disturbing current work:

```sh
git worktree add ../stavro-baseline 485057f349e94a3b6e260380db48e105e4b8eef6
```

To compare later work with it:

```sh
git diff 485057f349e94a3b6e260380db48e105e4b8eef6..HEAD
```

## What "verified" means here

The evidence is from GitHub Actions runs of this exact commit, read from their
logs and artifacts. Nothing was built or run again for this document.

| Workflow | On `main` | Same commit, pushed to a branch |
| --- | --- | --- |
| Stavro Graphics M0 (Linux, Windows) | 52356993462 pass | 52351650942 pass |
| Web | 52356993721 pass | 52351650904 pass |
| Apple (macOS, iPad build) | 52356993620 pass | 52351650795 pass |
| Scans (cargo-deny, gitleaks) | 52356993796 pass | 52351650890 pass |
| Packages | 52356993466 **FAIL** | 52351650827 pass |

The one failure on `main`: in the job "API compatibility", the download of the
prebuilt Skia library was reset (`curl` error 35). The fallback source build
then failed, so `stavro-graphics-host` was not compared with its API baseline in
that run. The other jobs in the run passed. On the branch run of the same commit
the job passed and compared all three published crates: no version change
required.

Run artifacts expire on 2027-03-28.

## Toolchains

There is no `rust-toolchain` file; jobs use the runner's stable Rust unless
listed below.

| What | Version | Where it was read |
| --- | --- | --- |
| Rust and Cargo for packages and the API check | 1.100.1 | identity files in the package artifacts, API job |
| Rust in the M0 and Apple jobs | runner stable; version not printed | |
| cargo-semver-checks | 0.52.0 | `packages.yml` |
| cargo-deny / gitleaks | 0.22.3 / 8.30.1 | `scans.yml` |
| Emscripten / Node | 6.0.9 / 22.23.5 | web build and npm identity |
| Xcode | 26.3 (17C529); iPad simulator iOS 26.2 | Apple job |
| Runner images | `ubuntu-24.04`, `macos-15` (arm64), `windows-2025` | workflows |
| Linux GTK / Windows software GL | GTK 4.14.5 / Mesa 26.3.1 | M0 logs |
| Web test browser | Chromium 159.0.8154.6 | web log |

## Crates and feature flags

| Crate | Published set | Features | Default |
| --- | --- | --- | --- |
| `stavro-graphics` (root) | yes | none | none |
| `stavro-graphics-host` | yes | none | none |
| `stavro-graphics-skia` | yes | `gl` (Skia GL; the web crate turns it on for Emscripten; always on for Windows and Linux), `desktop-gl` (GL windows; holds this crate's only `unsafe`) | none |
| `stavro-graphics-chart` | no | none | none |
| `stavro-graphics-demo` | no | `window`, `native-menu` (implies `window`) | both |
| `stavro-graphics-ffi` and `ffi/uniffi-bindgen` | no | none | none |
| `stavro-graphics-web` | no | none | none |
| `stavro-graphics-gtk` | no | none | none |
| `stavro-win-menu` (`edge/win-menu`) | no | none | none |

The Swift package is `apple/StavroGraphicsKit`. The demo is built with the
`demo` Cargo profile (release with `opt-level = "s"`). CI tests the workspace
with default features; on Windows it also runs clippy on the demo with
`--no-default-features --features window`.

## Test commands

The workflows in `.github/workflows/` are the authority. These are the main
commands they run at this commit.

**Linux** (packages and tools are listed in `m0-desktop.yml`):

```sh
./scripts/linux.sh check      # fmt, clippy -D warnings, build, test (workspace, --locked)
STAVRO_GTK=1 ./scripts/linux.sh package   # demo and GTK builds, checks, window smoke
xvfb-run -a -s "-screen 0 1600x1200x24" ./target/release/stavro-graphics-demo --perf-check dist/linux/m10
./scripts/linux.sh m11
python3 -I scripts/regression-summary.py dist/linux/m11
```

**Windows:**

```powershell
./scripts/windows.ps1 check
./scripts/windows.ps1 package   # includes the motion, viewport, paths, images, nested, curl, text and print checks
# then the window smoke step: --replay-check, --smoke (auto, CPU, and GPU on Mesa)
./target/release/stavro-graphics-demo.exe --perf-check dist/windows-x86_64/m10
./scripts/windows.ps1 m11       # shell smoke, UI Automation, integration and regression checks
```

**macOS and iPad:**

```sh
./scripts/macos.sh check        # fmt, clippy, tests, Swift binding drift
./scripts/apple-xcframework.sh
(cd apple/StavroGraphicsKit && swift test)
# xcodebuild test -scheme StavroGraphicsKit-Package on an iPad simulator
./scripts/macos.sh package
./scripts/macos.sh export
./scripts/macos.sh smoke        # CI sets STAVRO_SMOKE
# unsigned iPad app builds (simulator and device); --perf-check, --integration-check, --regression-check
```

**Web, packages and scans:**

```sh
STAVRO_INSTALL_BROWSER=1 ./scripts/web.sh package
packaging/npm.py
packaging/crates.sh             # publish dry run only
packaging/docs.sh
packaging/check-api.sh          # against packaging/api-baseline
cargo deny --workspace --locked check advisories bans sources
gitleaks git --config .gitleaks.toml --redact --no-banner --log-opts=--all .
```

The clean consumer jobs run `packaging/rust-consumer.py`,
`packaging/swift-consumer.sh` and `packaging/npm-consumer.sh`.

## Results at this commit

### Automated tests (hosted runners)

| Where | Passed | Failed or ignored |
| --- | --- | --- |
| Rust, Linux | 409 | 0 |
| Rust, Windows | 395 | 0 |
| Rust, macOS | 387 | 0 |
| Swift on macOS | 39 | 0 |
| Swift on the iPad simulator | 39 | 0 |

How these are counted, checked by test name in the logs:

- **Rust**: each test once per platform, that is one `cargo test --workspace`.
  The macOS job also runs the four tests of `skia/tests/fontmgr.rs` twice more
  on their own (once in `apple.yml`, once in `scripts/macos.sh`), so adding up
  every `test result` line of that job gives 8 more: 395.
- **Swift**: the number of tests in each run. 37 tests are in both runs, and
  each run has two of its own, for AppKit and for UIKit. So there are 41
  distinct tests, and 78 results.

### Demo and suites (hosted runners)

| Platform | Judged results |
| --- | --- |
| Linux | M10 performance pass (peak 132 MB); M11 GTK at scales 1 and 2, accessibility, integration and regression pass; window smoke with GPU, CPU and broken-GL fallback; GL loss and recovery pass |
| Windows | M10 pass (peak 129 MB); M11 shell, UI Automation (35 items), integration and regression pass; window smoke; GL loss and recovery pass |
| macOS | M10 pass for the demo and the app; integration and regression pass; app smoke and print export |
| Web | draw operations match the native reference exactly (layout tolerance 0.01); embedded-area budgets, M10 and M11 pass with WebGL and CPU |

The regression suites are replay, motion, viewport, paths, images, nested,
curl, text, print and integration.

### What kind of evidence this is

| Kind | What it covers |
| --- | --- |
| Compiled only | The iPad app: simulator build (Debug) and device build (Release, unsigned). Neither app was run |
| Automated | The tests and judged suites above, on hosted machines |
| Simulated | iPad simulator tests; GPU paths on software GL (llvmpipe, SwiftShader); Linux windows under Xvfb |
| Physical device | **None at this commit** |

## Known failures and gaps

The standing list is [KNOWN-GAPS.md](../KNOWN-GAPS.md). Specific to these runs:

- The Packages failure on `main` above.
- The informational Linux and Windows device checks end with exit code 1 on
  software GL. The GPU M10 rows are over the 192 MB budget (Linux 404 MB,
  Windows 231 MB). These steps do not judge the job.
- The Linux first-launch reports (`smoke-first-launch-*.json`) record misses on
  software GL. They are reports, not judged checks.
- On Linux, the first window with an empty Mesa shader cache would miss the
  cold-create budget; that row is not judged.

Earlier physical-device records, from one Windows PC with an NVIDIA RTX A2000
([DEVICE-RESULTS.md](../DEVICE-RESULTS.md)), are of older commits and do not
verify this one. The latest are of `b5601b1` (memory passed; GPU cold create
missed 500 ms in two of three runs) and `3cf50f9`, which still had a GL driver
thread that was later removed (all passed).

## Checks still pending on devices

- `--device-check` on the Windows PC at this commit, or at the revision that
  replaces it.
- Intel laptop, Windows and Linux; Apple silicon Mac; iPad. Steps:
  [DEVICE-RESULTS.md](../DEVICE-RESULTS.md#to-measure).
- A browser with a real GPU at this commit (the record there is older).
- Narrator, NVDA and input methods by hand:
  [SCREEN-READERS.md](../SCREEN-READERS.md).
- Touch, Pencil, toolbar and VoiceOver on an iPad, and pointer and trackpad
  behaviour by hand on a Mac: [APPLE.md](../APPLE.md).
