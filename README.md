# Stavro Graphics

The SDK owns portable drawing, resource lifetimes and graphics adapters. Keep the portable crate safe. Keep all native interop in an audited boundary. The host supplies a destination. A View borrows a Painter for one pass and releases it before presentation.

Private development for Scott Schampers. Scott approved M0–M5 previews. [M6 preview 59](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m6-preview-59) passed automated tests with SDK 0.1.0-dev.1.5. Scott approved M5.5 and M6 on all four platforms.

Read [status](STATUS.md), the [architecture decisions](docs/DECISIONS.md) and the [M0–M11 specification](docs/DIRECTIVE.md). This project builds on GitHub Actions. From the Actions tab select the four-target workflow and the candidate branch once the workflow is installed. Local compilation is outside the current plan.

[Integrating with an existing game or event loop](docs/HOST_LOOP.md)

## Build and inspect a candidate

See [ABI 1](docs/API.md). The SDK workflow sets SG_REVISION to the checkout SHA, installs Rust 1.89.0, runs `cargo test --workspace --locked`, and invokes `python3 scripts/candidate.py <windows|macos|linux|web>` on matching hosts. Select the SDK candidate workflow for diagnosis once installed on main. A trusted development push assembles all four archives and a digest manifest. A candidate prerelease does not indicate milestone acceptance.
