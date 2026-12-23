# Releasing

A release is a `vX.Y.Z` tag on a commit of `main` whose CI is green, plus a GitHub release carrying the files that CI built from that commit. No workflow creates the GitHub release; it is made by hand. No package is published to a registry (every crate is `publish = false`).

## What a tag push runs

| Workflow | Runs on a tag push | Why |
| --- | --- | --- |
| `apple.yml` | the macOS and iPad build job only | `on: push` has no branch or tag filter. The `testflight` job has `if: github.event_name == 'workflow_dispatch'`, so **a tag never uploads to TestFlight**. |
| `m0-desktop.yml` | yes (Linux, Windows) | `on: push`, no filter |
| `web.yml` | yes | `on: push`, no filter |
| `scans.yml` | yes | `on: push`, no filter |
| `m10-macos-diag.yml` | no | `workflow_dispatch` only |

So tagging needs no trigger changes, and it rebuilds the tagged commit. If anyone adds a `branches:` filter under `push:`, tag pushes stop matching unless a `tags:` filter is added too.

TestFlight is separate: starting **Stavro Graphics Apple** by hand, on any ref including a tag, uploads an iPad build ([APPLE.md](APPLE.md)). Its version is `0.1.<run number>`, set by the workflow and independent of the tag.

## Steps

1. On a branch, prepare the release commit:
   - Set `version` in every first-party `Cargo.toml` (`git ls-files '*Cargo.toml'`), then run `cargo update --workspace` so `Cargo.lock` follows. Set `MARKETING_VERSION` in `apple/project.yml` to match.
   - In [CHANGELOG.md](../CHANGELOG.md), move the Unreleased entries under `## [X.Y.Z] - YYYY-MM-DD` and leave an empty Unreleased section. For the first release, fold them into the existing 0.1.0 entry and date it; the versions are already 0.1.0.
2. Merge to `main`. Wait for **Stavro Graphics M0**, **Stavro Graphics Apple**, **Stavro Graphics M0 · web** and **Scans** to pass on that commit. A failed run blocks the release, including a performance budget miss. If a rerun passes, say so in the release notes and keep the link to the failed attempt.
3. Tag that commit and push the tag:

   ```sh
   git tag -a vX.Y.Z -m "Stavro Graphics X.Y.Z" <commit>
   git push origin vX.Y.Z
   ```

4. Wait for the four workflows on the tag to pass.
5. From each tag run's **Summary** page, download:
   - Linux: the demo `.tar.gz` and the print PDF
   - Windows: the demo `.zip` and the print PDF
   - macOS: the app `.tar.gz` and the app's PDF
   - Web: the web `.zip`

   GitHub deletes run artifacts after 90 days, so the release is the lasting copy.
6. Create the release with those files, their checksums and the changelog entry as notes:

   ```sh
   sha256sum * > SHA256SUMS      # in a folder holding only the downloads
   gh release create vX.Y.Z --verify-tag --title "Stavro Graphics X.Y.Z" --notes-file ../notes.md *
   ```

   The macOS app and Windows exe are unsigned; say so in the notes and link the README's "Trying the builds".

Every downloadable archive carries `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD-PARTY-NOTICES` and the fonts' `OFL.txt` files (in the macOS app, under `Contents/Resources/Licences/`); the packaging scripts add them. After any dependency change, regenerate the notices with `python3 scripts/gen-notices.py` and commit the result.

If a tag run fails, do not move the tag. Fix on `main` and release the next patch version.
