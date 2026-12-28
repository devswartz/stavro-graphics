#!/usr/bin/env python3
"""The GL start-up and context loss verdict of the Mesa llvmpipe runs
(docs/DESKTOP-GPU.md).

    python3 -I scripts/recovery-summary.py --shell M11.json --perf M10-GPU.json

Judges only what a lost context must keep, and that the reports name every step
of the GL start-up (docs/COLD-CREATE.md), not how long a step took. The reports' own "pass" also holds
frame time and memory budgets that are not judged on a software GL
(docs/KNOWN-GAPS.md), so it is not read.

--shell: a `--renderer=gpu --shell-smoke` report. Its three shared context and
loss checks and its three start-up step checks must be there and pass, on the
GPU renderer.
--perf: a `--renderer=gpu --perf-check` report. Its recovery check must pass,
with one loss per run, each onto a new GL context.

Exits 1 if a report is missing or unreadable, a row did not run, or a row
failed.
"""
import json
import sys

SHELL_CHECKS = (
    "shared context: three windows draw with one GL context",
    "context loss: every window returns on a new GL context with the same pixels",
    "context loss without a GPU: every window returns on the CPU",
    "GL window steps: of the last completed window only, within its call",
    "launch: the first window's GL steps are all there, in order",
    "launch: times the first window, not a later one",
)


def shell_rows(r):
    by_name = {c.get("name"): c for c in r.get("checks") or []}
    rows = [("the GPU renderer ran", r.get("renderer") == "gpu", r.get("renderer"))]
    for name in SHELL_CHECKS:
        c = by_name.get(name)
        rows.append((name, c is not None and c.get("pass") is True, c.get("detail") if c else "did not run"))
    return rows


def perf_rows(r):
    by_name = {c.get("check"): c for c in r.get("checks") or []}
    c = by_name.get("recovery")
    losses = r.get("recovery") or []
    made = (r.get("gl") or {}).get("contexts_made")
    seen = [
        {k: x.get(k) for k in ("run", "pass", "ops_equal", "pixel_bytes_differing", "strokes", "annotations")}
        for x in losses
    ]
    return [
        (
            "recovery: every run's loss restores ops, pixels and ink",
            c is not None and c.get("pass") is True and bool(losses) and all(x.get("pass") is True for x in losses),
            seen if c else "did not run",
        ),
        ("one new GL context per loss", bool(losses) and made == len(losses) + 1, {"contexts_made": made, "losses": len(losses)}),
    ]


def main(args):
    kinds = {"--shell": shell_rows, "--perf": perf_rows}
    if not args or len(args) % 2 or any(a not in kinds for a in args[::2]):
        print(__doc__, file=sys.stderr)
        return 2
    ok = True
    for kind, path in zip(args[::2], args[1::2]):
        print(f"### GL context loss (judged) · {path}\n")
        try:
            with open(path, encoding="utf-8") as f:
                rows = kinds[kind](json.load(f))
        except (OSError, ValueError) as e:
            print(f"**FAIL**: cannot read the report ({e})\n")
            ok = False
            continue
        for name, passed, detail in rows:
            ok &= passed
            print(f"- {'pass' if passed else '**FAIL**'} {name} `{json.dumps(detail)[:400]}`")
        print()
    print(f"GL context loss: {'pass' if ok else 'FAIL'}")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
