# M10.6 · Retained frame checkpoint

[M10.6 preview 111](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m106-preview-111) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50226311303) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50226788659) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6/REPORT.md) · [Checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.6/USAGE.md)

SDK 0.1.0-dev.1.107, ABI 1, `30d019e4bf7f091e951be6c6e560cd80a25b7ac9`. Lab `6dbb5302a16e69dae029259a2559d74d2f9e09b4`. All five SDK and eleven Lab jobs passed. Matched the private app archives to the release digests.

Use **Inspect retained frame** in the web Lab to zoom a snapshot. This tests one opaque source. Normal Lab rendering is unchanged. Linux and web used GL diagnostics. Windows and macOS used the raster control. No physical acceleration or speedup established.

Next continue M10.6 with resident layers, bounded eviction and invalidation, scaled pixel checks and interactive desktop destinations. Keep timing, window ownership and presentation in the host. M10.7–M10.9 remain planned. M11 queued. M0–M9.5 approved. M10.04 and M10.5.04 remain open. Scott observed CPU on macOS in preview 106. Resume by checking both working trees, private remotes, pins, runs and device feedback.

## Prior checkpoint

[Private M10.5 preview 106](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m105-preview-106) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50214202277) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50214691803) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/REPORT.md) · [Device checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/USAGE.md)

SDK 0.1.0-dev.1.106, ABI 1, `19dddde230e2defde7661926d6357b95cc57bdaf`. Lab `5e22cb7e1e132ecbc65f57a5907a7c6d2ad7996e`. All five SDK jobs and all eleven consumer jobs passed. Verified the four packaged application digests against the release. The SDK defaults to CPU. Interactive Lab launches request automatic selection. F shows timing, mode and adapter. G switches between CPU and automatic. H cycles the meter target.

Scott reported some improvement on Windows with M10 preview 99. M0–M9.5 approved. M10.04 and M10.5 physical checks remain open. Compare automatic with CPU during zoomed Book interactions and while dragging Curl on real hardware. Record OS, scale, input, adapter, timing, visual differences and any remaining stalls. iPad Safari and Pencil remain unverified. Keep M11 queued.

Resume on m0/architecture. Run `git status -sb && git log -1 --oneline` in both checkouts, verify private origins, SDK pin, Actions results and any device feedback.
