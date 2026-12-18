# M10.6 · Direct surface contract in progress

Scott approved M10.6–M10.9 in the [backlog](development/BACKLOG.md). Only M10.6 is active. The first check requires a public target and diagnostics from the installed SDK. Scott observed CPU rendering on macOS with preview 106. Device acceptance remains pending. Keep M11 queued.

## Prior checkpoint

[Private M10.5 preview 106](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m105-preview-106) · [SDK Actions](https://github.com/scott1717/stavro-graphics/actions/runs/50214202277) · [Lab Actions](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50214691803) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/REPORT.md) · [Device checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/PROTOCOL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10.5/USAGE.md)

SDK 0.1.0-dev.1.106, ABI 1, `19dddde230e2defde7661926d6357b95cc57bdaf`. Lab `5e22cb7e1e132ecbc65f57a5907a7c6d2ad7996e`. All five SDK jobs and all eleven consumer jobs passed. Verified the four packaged application digests against the release. The SDK defaults to CPU. Interactive Lab launches request automatic selection. F shows timing, mode and adapter. G switches between CPU and automatic. H cycles the meter target.

Scott reported some improvement on Windows with M10 preview 99. M0–M9.5 approved. M10.04 and M10.5 physical checks remain open. Compare automatic with CPU during zoomed Book interactions and while dragging Curl on real hardware. Record OS, scale, input, adapter, timing, visual differences and any remaining stalls. iPad Safari and Pencil remain unverified. Keep M11 queued.

Resume on m0/architecture. Run `git status -sb && git log -1 --oneline` in both checkouts, verify private origins, SDK pin, Actions results and any device feedback.
