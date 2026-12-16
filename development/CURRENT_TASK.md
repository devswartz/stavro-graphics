# M1.05 · Physical pen and touch review

[Lab run 49889771981](https://github.com/scott1717/stavro-graphics-lab/actions/runs/49889771981) passed all eleven jobs. Lab [`77dada50c0d355993dcfe7d41007fe931d695fa5`](https://github.com/scott1717/stavro-graphics-lab/commit/77dada50c0d355993dcfe7d41007fe931d695fa5) used SDK 0.1.0-dev.0.2, ABI 1, `f2f8182891256ae51de711ee94e44d71cc8104ef`. [Private preview 20](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m1-preview-20) · [M1 results](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M1/REPORT.md)

Verify the tested revisions, private origins and runs before resuming. Collect [device observations](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M1/MANUAL.md) including pen feel, touch, pressure, palm rejection and capture loss. Review the 3,800-sample in-memory limit and highlighter overlap on real devices. Route any rendering gaps through a failing public test. Rerun both suites across all targets after changes. Keep both manual gates open and M2 queued.

## M0.17 · Verify the tested preview on devices

Branch `m0/architecture`. Tested Lab `3ee462ab57d9af812ce4a01f53e7c7c94883db88`. SDK `3eedeab25801e9944e2df482b6cf62672fabb29f`. Later documentation commits do not change this pair.

Check both private branches and outstanding runs. Use [preview 14](https://github.com/scott1717/stavro-graphics-lab/releases/tag/m0-preview-14) and the [manual checklist](https://github.com/scott1717/stavro-graphics-lab/blob/m0/architecture/evidence/M0/MANUAL.md). Collect IDE launch, display, input and desktop PDF observations. Record any gaps or failures. Reproduce a missing public capability with a failing contract test before editing the SDK. Any changed candidate needs a fresh four-target run. Retain the previous reference pending explicit acceptance.
