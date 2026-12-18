# M10.04 · Physical performance review

[SDK run 50138742869](https://github.com/scott1717/stavro-graphics/actions/runs/50138742869) produced the approved 0.1.0-dev.1.95 package on `0e76d7f28d5fc0404fa5da88c3c4190fe9b811c5` (ABI 1). [Lab run 50203512938](https://github.com/scott1717/stavro-graphics-lab/actions/runs/50203512938) passed all eleven jobs on `899f7a797a3d6e5da78e3893c2d8a97817803d41`. Windows, macOS, Linux and WebAssembly used that same SDK pin.

[Private preview 93](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m10-preview-93) · [Report](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/REPORT.md) · [Protocol](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/PROTOCOL.md) · [Manual checks](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/MANUAL.md) · [Usage](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/USAGE.md)

M0–M9.5 approved. M10.01–03 passed hosted checks. Scott previewed M10 on all four platforms and reported lag specifically on Windows. M10.04 remains open. [Windows investigation](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M10/WINDOWS.md) Physical timing and iPad/Pencil measurements remain unreported. M11 stays queued. Next run `git status -sb && git log -1 --oneline` on m0/architecture in both repositories. Check the private origins and pin, isolate the affected Windows interaction and display scale, then compare frame gaps, draw and presentation times before retesting on the affected machine.

[Previous checkpoints](development/CURRENT_TASK.md)
