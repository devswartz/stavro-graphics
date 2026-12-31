# Releasing

A release is a `vX.Y.Z` tag on a commit of `main` whose CI is green, plus a GitHub release carrying the files that CI built from that commit. No workflow creates the GitHub release; it is made by hand. What CI packages (the three Rust crates of the SDK, and the Swift and npm companion demo artifacts) is published separately, also by hand: [PACKAGING.md](PACKAGING.md).

## What a tag push runs

| Workflow | Runs on a tag push | Why |
| --- | --- | --- |
| `apple.yml` | the macOS and iPad build job only | `on: push` has no branch or tag filter. The `testflight` job has `if: github.event_name == 'workflow_dispatch'`, so **a tag never uploads to TestFlight**. |
| `m0-desktop.yml` | yes (Linux, Windows) | `on: push`, no filter |
| `web.yml` | yes | `on: push`, no filter |
| `scans.yml` | yes | `on: push`, no filter |
| `packages.yml` | yes; it packages, it never publishes | `on: push`, no filter |
| `m10-macos-diag.yml` | no | `workflow_dispatch` only |

So tagging needs no trigger changes, and it rebuilds the tagged commit. If anyone adds a `branches:` filter under `push:`, tag pushes stop matching unless a `tags:` filter is added too.

TestFlight is separate: starting **Stavro Graphics Apple** by hand, on any ref including a tag, uploads an iPad build ([APPLE.md](APPLE.md)). Its version is `0.1.<run number>`, set by the workflow and independent of the tag.

## Steps

1. On a branch, prepare the release commit:
   - In the root `Cargo.toml`, set `version` in `[workspace.package]` and for every crate in `[workspace.dependencies]`, then run `cargo update --workspace` so `Cargo.lock` follows. Set `MARKETING_VERSION` in `apple/project.yml` to match. If the minor version changed while it is 0.x (or the major after that), also change the versions in `packaging/consumers/rust/Cargo.toml`, and move `packaging/api-baseline` to that commit in a second one ([PACKAGING.md](PACKAGING.md#compatibility)).
   - In [CHANGELOG.md](../CHANGELOG.md), move the Unreleased entries under `## [X.Y.Z] - YYYY-MM-DD` and leave an empty Unreleased section. For 0.3.0 the section and the versions are already there; it only needs its date. 0.2.0 was never released, so the notes for 0.3.0 cover both sections.
2. Merge to `main`. Wait for **Stavro Graphics M0**, **Stavro Graphics Apple**, **Stavro Graphics M0 · web**, **Packages** and **Scans** to pass on that commit. A failed run blocks the release, including a performance budget miss. If a rerun passes, say so in the release notes and keep the link to the failed attempt.
3. Tag that commit and push the tag:

   ```sh
   git tag -a vX.Y.Z -m "Stavro Graphics X.Y.Z" <commit>
   git push origin vX.Y.Z
   ```

4. Wait for the five workflows on the tag to pass.
5. From each tag run's **Summary** page, download:
   - Linux: the demo `.tar.gz` and the print PDF
   - Windows: the demo `.zip` and the print PDF
   - macOS: the app `.tar.gz` and the app's PDF
   - Web: the web `.zip`
   - Packages: `packages-crates`, `packages-swift`, `packages-npm` and `packages-docs`. Each has its own `SHA256SUMS`; check it (`sha256sum -c`), then leave it out, since the release gets one list for everything.

   GitHub deletes run artifacts after 90 days, so the release is the lasting copy.
6. Create the release with those files, their checksums and the changelog entry as notes:

   ```sh
   sha256sum * > SHA256SUMS      # in a folder holding only the downloads
   gh release create vX.Y.Z --verify-tag --title "Stavro Graphics X.Y.Z" --notes-file ../notes.md *
   ```

   The macOS app and Windows exe are unsigned; say so in the notes and link the README's "Trying the builds".

7. Publish the packages if this release should be on the registries ([PACKAGING.md](PACKAGING.md#publishing)). The Swift package needs its XCFramework in the GitHub release.
8. On `main`, set `packaging/api-baseline` to the tag, so later changes are compared with what was released.

Every downloadable archive carries `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD-PARTY-NOTICES` and the fonts' `OFL.txt` files (in the macOS app, under `Contents/Resources/Licences/`); the packaging scripts add them. After any dependency change, regenerate the notices and commit the result:

```sh
cargo install cargo-about --version 0.9.3 --features cli --locked   # once; 0.9.3 is the version the current file was checked with
python3 scripts/gen-notices.py       # rewrites THIRD-PARTY-NOTICES from Cargo.lock and the Skia sources; slow (about 20 minutes here)
git diff --stat THIRD-PARTY-NOTICES  # empty if nothing changed
cargo deny --workspace check         # advisories, bans, licences and sources
```

`scripts/notices/about.toml` makes the generator fail on any dependency under a licence that is not on its accepted list, and `[licenses]` in `deny.toml` accepts the same list, so the two agree. The notices do not reproduce the fonts' licence texts: the packaging scripts ship each font folder's `OFL.txt` beside them, and the text of the bundled fonts (`skia/assets/fonts/README.md`) names those files. CI's `scans.yml` runs `cargo deny` with `advisories bans sources` only; the licence check is run by hand as above.

If a tag run fails, do not move the tag. Fix on `main` and release the next patch version.
