#!/usr/bin/env python3
"""Markdown summary of M10 --perf-check reports (docs/M10-BUDGETS.md).

    python3 -I scripts/perf-summary.py REPORT.json [REPORT.json ...]

Prints one table per report: every check with its measured value, its
budget and pass/FAIL, then the frame, latency, memory, cache and growth
figures. A desktop GPU report also has a table of targets: those rows do not
decide the result, but the process peak is also a judged check (peak_rss). Exits 1 if a report is missing, unreadable or did not pass, so a
CI step can both summarise and gate.
"""
import json
import sys


def short(v):
    s = json.dumps(v, separators=(", ", ": "))
    return s if len(s) <= 160 else s[:157] + "..."


def vm_table(growth):
    """macOS: RSS next to the physical footprint and the regions and malloc
    zones that moved, at the end of each run (vmmap -summary; reported, not
    judged)."""
    vms = [(g.get("run"), g.get("process_mb"), g.get("vm")) for g in growth if g.get("vm")]
    if not vms:
        return
    names = set()
    for _, _, vm in vms:
        names |= set((vm.get("regions") or {}).keys())
    first, last = vms[0][2], vms[-1][2]

    def res(vm, n):
        return ((vm.get("regions") or {}).get(n) or {}).get("resident_mb") or 0

    def dirty(vm, n):
        return ((vm.get("regions") or {}).get(n) or {}).get("dirty_mb") or 0

    moved = sorted(
        (n for n in names if max(abs(res(last, n) - res(first, n)), abs(dirty(last, n) - dirty(first, n))) >= 0.5 or n == "TOTAL"),
        key=lambda n: -abs(res(last, n) - res(first, n)),
    )[:12]
    print("\n| Run | RSS MB | Footprint MB | " + " | ".join(f"{n} res/dirty" for n in moved) + " |")
    print("| --- | --- | --- | " + " | ".join("---" for _ in moved) + " |")
    for run, rss, vm in vms:
        cells = [f"{res(vm, n)}/{dirty(vm, n)}" for n in moved]
        print(f"| {run} | {rss} | {vm.get('phys_footprint_mb')} | " + " | ".join(cells) + " |")
    print("\n| Run | Malloc zone | Resident MB | Dirty MB | Allocated MB | Frag MB | Allocations |\n| --- | --- | --- | --- | --- | --- | --- |")
    for run, _, vm in vms:
        for z, v in sorted((vm.get("malloc_zones") or {}).items()):
            print(f"| {run} | {z} | {v.get('resident_mb')} | {v.get('dirty_mb')} | {v.get('allocated_mb')} | {v.get('frag_mb')} | {v.get('allocations')} |")
    print()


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
        print(f"**Runner CPU**: {m.get('cpu') or 'unknown'} · {m.get('logical_cores')} logical cores\n")
        if r.get("error"):
            print(f"**Error**: {r['error']}\n")
        print("| Check | Measured | Budget | Result |\n| --- | --- | --- | --- |")
        for c in r.get("checks") or []:
            res = "pass" if c.get("pass") is True else "**FAIL**"
            measured = json.dumps(c.get("measured"), separators=(", ", ": ")) if c.get("check") == "growth" else short(c.get("measured"))
            print(f"| {c.get('check')} | `{measured}` | `{short(c.get('budget'))}` | {res} |")
        print()
        targets = (r.get("gpu_targets") or {}).get("rows") or []
        if targets:
            print("Targets (these rows do not decide the result; one with a check named is judged by it above):\n")
            print("| Target | Measured MB | Target MB | Result | Judged by |\n| --- | --- | --- | --- | --- |")
            for t in targets:
                mb = t.get("measured_mb")
                print(f"| {t.get('target')} | {'—' if mb is None else mb} | {t.get('target_mb')} | {t.get('result')} | {t.get('judged_by') or 'report only'} |")
            print()
        for k in ("frame_ms", "before_present_ms", "latency_ms", "memory", "idle"):
            if k in r:
                print(f"- **{k}**: `{short(r[k])}`")
        cache = r.get("cache") or {}
        if cache:
            print(f"- **page cache**: `{short(cache.get('page'))}` peak {cache.get('peak_bytes')} bytes")
            print(f"- **offscreen**: `{short(cache.get('offscreen'))}`")
        for g in r.get("growth") or []:
            keep = {k: g.get(k) for k in ("run", "process_mb", "phys_footprint_mb", "gpu_bytes", "gpu_count", "cache_entries", "cache_bytes", "live_surfaces", "strokes", "annotations")}
            print(f"- growth: `{short(keep)}`")
        vm_table(r.get("growth") or [])
        if r.get("host_phases"):
            print(f"- **host phases (ms, unbudgeted)**: `{json.dumps(r['host_phases'], separators=(', ', ': '))}`")
        for f in r.get("failures") or []:
            print(f"- **failure**: {f}")
        print()
    return 0 if ok else 1


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__, file=sys.stderr)
        sys.exit(2)
    sys.exit(main(sys.argv[1:]))
