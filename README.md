# Stavro Graphics

The SDK owns portable drawing, resource lifetimes and graphics adapters. Keep the portable crate safe. Keep all native interop in an audited boundary. The host supplies a destination. A View borrows a Painter for one pass and releases it before presentation.

Private development for Scott Schampers. M0.17 and M1.05 remain open. M5 automated verification passed on SDK 0.1.0-dev.1.3. See [image slots](docs/API.md). M2.05, M3.04, M4.04 and M5.04 remain open. No release is accepted.

Read [status](STATUS.md), the [architecture decisions](docs/DECISIONS.md) and the [M0–M11 specification](docs/DIRECTIVE.md). This project builds on GitHub Actions. From the Actions tab select the four-target workflow and the candidate branch once the workflow is installed. Local compilation is outside the current plan.

## Build and inspect a candidate

See [ABI 1](docs/API.md). The SDK workflow sets SG_REVISION to the checkout SHA, installs Rust 1.89.0, runs `cargo test --workspace --locked`, and invokes `python3 scripts/candidate.py <windows|macos|linux|web>` on matching hosts. Select the SDK candidate workflow for diagnosis once installed on main. A trusted development push assembles all four archives and a digest manifest. A candidate prerelease does not indicate milestone acceptance.
