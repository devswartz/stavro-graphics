# Proofs: the M0 print sheet on three platforms

Each PDF is the same view (`ChartView` print sheet) rendered by that platform's own CI job, with its original bytes (downloaded from the CI artifact, not re-encoded). All three come from **one source commit**:

**Source commit:** `2e97b0e481efcf997df487601c915f14884b3082`

| Platform | File | CI run | Artifact | sha256 |
|---|---|---|---|---|
| Linux x86_64 | `linux/Stavro-Graphics-M0-linux.pdf` | [Stavro Graphics M0, run 49701384067](https://github.com/devswartz/stavro-graphics/actions/runs/49701384067), job `Demo / linux-x86_64` | `Stavro-Graphics-M0-linux-x86_64-2e97b0e481efcf997df487601c915f14884b3082-r1.pdf` | `1d54871cbce24b92e5061b0d247d3f44f44c4e3e82054840908b025b2e97ecdb` |
| Windows x86_64 | `windows/Stavro-Graphics-M0-windows.pdf` | [Stavro Graphics M0, run 49701384067](https://github.com/devswartz/stavro-graphics/actions/runs/49701384067), job `Demo / windows-x86_64` | `Stavro-Graphics-M0-windows-x86_64-2e97b0e481efcf997df487601c915f14884b3082-r1.pdf` | `2f5cbcdcb876bbd06eaba8f43bed88973305dee5229d694c74f35fc5d49e5a58` |
| macOS arm64 (native AppKit app, headless `--export-pdf`) | `macos/Stavro-Graphics-M0-macos.pdf` | [Stavro Graphics Apple, run 49701384089](https://github.com/devswartz/stavro-graphics/actions/runs/49701384089), job `macOS app + iPad build (macos-15)` | `Stavro-Graphics-M0-macos-app-arm64-49701384089-r2.pdf` | `936e8ae6476ed34cb51d65a212ddf24227cfa692220fdeb1a8bb2a560d442c50` |

Every CI job validated its own PDF with poppler (`scripts/validate-pdf.py`) before uploading it. The proofs commit itself is not expected to produce new PDFs.

Verify: `sha256sum proofs/*/*.pdf`.

## Printing guide

- Paper: **US Letter**, **portrait**.
- Scaling: **Actual size (100%)**. Turn off "fit to page" and "shrink to printable area".
- The upper staff measures **4½ in** (4.5 in) and the lower staff **5⅝ in** (5.625 in); measure both to confirm nothing was scaled.
