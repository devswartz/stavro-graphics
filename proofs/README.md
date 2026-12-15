# Proofs: the M0 print sheet on three platforms

Each PDF is the same view (`ChartView` print sheet) rendered by that platform's own CI job, with its original bytes (downloaded from the CI artifact, not re-encoded). All three come from **one source commit**:

**Source commit:** `c93b3aac24e1e91584f9bbf7814c0fcbba8f41a1`

| Platform | File | CI run | Artifact | sha256 |
|---|---|---|---|---|
| Linux x86_64 | `linux/Stavro-Graphics-M0-linux.pdf` | [Stavro Graphics M0, run 49438940758](https://github.com/devswartz/stavro-graphics/actions/runs/49438940758), job `Demo / linux-x86_64` | `Stavro-Graphics-M0-linux-x86_64-c93b3aac24e1e91584f9bbf7814c0fcbba8f41a1-r1.pdf` | `d79853deb3a7a8b08e3eb3913c570126910079124f9fe9fcfed995cd8a02244a` |
| Windows x86_64 | `windows/Stavro-Graphics-M0-windows.pdf` | [Stavro Graphics M0, run 49438940758](https://github.com/devswartz/stavro-graphics/actions/runs/49438940758), job `Demo / windows-x86_64` | `Stavro-Graphics-M0-windows-x86_64-c93b3aac24e1e91584f9bbf7814c0fcbba8f41a1-r1.pdf` | `a1ea4a83a492f54b2b142ae6831d0b60f737fb86ee363ded04a9e00819cf61a2` |
| macOS arm64 (native AppKit app, headless `--export-pdf`) | `macos/Stavro-Graphics-M0-macos.pdf` | [Stavro Graphics Apple, run 49438940719](https://github.com/devswartz/stavro-graphics/actions/runs/49438940719), job `macOS app + iPad build (macos-15)` | `Stavro-Graphics-M0-macos-app-arm64-49438940719-r1.pdf` | `3bfbffff9b4cbbf2d4c49779b910afff15cbfb2800f8dd62dcac66e3775c0a0c` |

Every CI job validated its own PDF with poppler (`scripts/validate-pdf.py`) before uploading it. The proofs commit itself is not expected to produce new PDFs.

Verify: `sha256sum proofs/*/*.pdf`.

## Printing guide

- Paper: **US Letter**, **portrait**.
- Scaling: **Actual size (100%)**. Turn off "fit to page" and "shrink to printable area".
- The upper staff measures **4½ in** (4.5 in) and the lower staff **5⅝ in** (5.625 in); measure both to confirm nothing was scaled.
