#!/usr/bin/env python3
"""Markdown summary of M10 --perf-check reports (docs/M10-BUDGETS.md).

    python3 -I scripts/perf-summary.py REPORT.json [REPORT.json ...]

Prints one table per report: every check with its measured value, its
budget and pass/FAIL, then the frame, latency, memory, cache and growth
figures. Exits 1 if a report is missing, unreadable or did not pass, so a
CI step can both summarise and gate.
"""
import json
import sys


def short(v):
    s = json.dumps(v, separators=(", ", ": "))
    return s if len(s) <= 160 else s[:157] + "..."


def main(paths):
    ok = True
    for p in paths:
        try:
            with open(p, encoding="utf-8") as f:
                r = json.load(f)
        except (OSError, ValueError) as e:
            print(f"### M10 perf-check · {p}\n\n**FAIL**: cannot read the report ({e})\n")
            ok = False
            continue
        passed = r.get("pass") is True
        ok &= passed
        m = r.get("machine") or {}
        print(f"### M10 perf-check · {r.get('target') or p} · {'pass' if passed else 'FAIL'}\n")
        print(f"{r.get('host')} · scale {r.get('device_scale')} · {short(m)}\n")
        if r.get("error"):
            print(f"**Error**: {r['error']}\n")
        print("| Check | Measured | Budget | Result |\n| --- | --- | --- | --- |")
        for c in r.get("checks") or []:
            res = "pass" if c.get("pass") is True else "**FAIL**"
            print(f"| {c.get('check')} | `{short(c.get('measured'))}` | `{short(c.get('budget'))}` | {res} |")
        print()
        for k in ("frame_ms", "latency_ms", "memory", "idle"):
            if k in r:
                print(f"- **{k}**: `{short(r[k])}`")
        cache = r.get("cache") or {}
        if cache:
            print(f"- **page cache**: `{short(cache.get('page'))}` peak {cache.get('peak_bytes')} bytes")
            print(f"- **offscreen**: `{short(cache.get('offscreen'))}`")
        for g in r.get("growth") or []:
            keep = {k: g.get(k) for k in ("run", "process_mb", "gpu_bytes", "gpu_count", "cache_entries", "cache_bytes", "live_surfaces", "strokes", "annotations")}
            print(f"- growth: `{short(keep)}`")
        for f in r.get("failures") or []:
            print(f"- **failure**: {f}")
        print()
    return 0 if ok else 1


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__, file=sys.stderr)
        sys.exit(2)
    sys.exit(main(sys.argv[1:]))
