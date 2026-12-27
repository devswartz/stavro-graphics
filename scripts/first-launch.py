#!/usr/bin/env python3
"""Measure and judge ways to lower a first launch's memory on a real GPU.

The plan is docs/FIRST-LAUNCH-MEMORY.md. Windows with an NVIDIA card:

    python -I first-launch.py run OUT --demo DEMO.exe --example EX.exe --stage screen
    python -I first-launch.py run OUT --demo DEMO.exe --example EX.exe --stage confirm --arms renew,early
    python -I first-launch.py show OUT
    python -I first-launch.py decide OUT
    python -I first-launch.py self-test

`run` starts one fresh process after another and stops before the quiet hold
is over; the same command again goes on where it stopped. Each launch gets a
copy of the program under a name never used before, which gives it a cold
driver shader cache; then the same copy is started again, warm. Whether a
launch really was cold or warm is read from the driver's cache folder, and a
launch that was not is left out and listed; its pair is run again after the
others, whatever the figures were. No budget is changed here.
"""
import argparse
import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import uuid
from pathlib import Path

CONTROLS = ["demo", "stock", "default"]
CANDIDATES = ["early", "renew", "reduced", "paths", "renew+reduced+paths"]
SCREEN_ROUNDS, CONFIRM_ROUNDS = 3, 8
PROBE = 20
TRIES = 3  # of a pair with a launch in the wrong cache state
GRACE = 15  # seconds past --minutes in which a launch may still end

# The decision rule, fixed on 2026-12-26 before any of these launches.
BUDGET = 192.0  # judged by the suite itself (peak_rss)
MARGIN = 3.0  # the spread of the full-size cold peaks so far: 195.38 to 198.09
LIMIT = BUDGET - MARGIN
SAME = 3.0  # controls closer than this agree; a candidate must save more
MIN_FAILS = 5  # of the demo's 8 cold launches: else the problem did not occur
FRAME_MORE = (1.10, 0.5)  # p95 may grow by 10 % or 0.5 ms, the larger
ADDED_MS = 70.0  # 500 ms for a cold create, less the worst cold one, 429.7
COLOUR = 2  # largest difference of a colour value from stock's frames


def cache_files(folder):
    """{path: size}"""
    out = {}
    for p in Path(folder).rglob("*"):
        try:
            if p.is_file():
                out[str(p)] = p.stat().st_size
        except OSError:
            pass  # gone meanwhile
    return out


def system_peak(process):
    """The highest working set of a process that has ended, in MB, as Windows
    counted it: no sample can miss it. For the record. None off Windows."""
    if os.name != "nt":
        return None
    import ctypes
    from ctypes import wintypes as w

    class Counters(ctypes.Structure):
        _fields_ = [("cb", w.DWORD), ("faults", w.DWORD)] + [(n, ctypes.c_size_t) for n in ("peak", "now", "a", "b", "c", "d", "pagefile", "pagefile_peak")]

    c = Counters()
    c.cb = ctypes.sizeof(c)
    get = ctypes.WinDLL("kernel32").K32GetProcessMemoryInfo
    get.argtypes = [w.HANDLE, ctypes.POINTER(Counters), w.DWORD]
    return round(c.peak / 1048576, 2) if get(int(process._handle), ctypes.byref(c), c.cb) else None


def cpu_times():
    """(idle, total) of all cores, or None off Windows."""
    if os.name != "nt":
        return None
    import ctypes

    t = [ctypes.c_ulonglong() for _ in range(3)]
    if not ctypes.windll.kernel32.GetSystemTimes(*map(ctypes.byref, t)):
        return None
    return t[0].value, t[1].value + t[2].value  # kernel time includes idle


def schedule(stage, arms):
    """(round, arm) in the order to run: every arm once per round, starting
    one further on each time and going backwards in every second round, so no arm
    is always early, late or after the same one."""
    rounds = SCREEN_ROUNDS if stage == "screen" else CONFIRM_ROUNDS
    out = []
    for r in range(rounds):
        way = -1 if r % 2 else 1
        out += [(r, arms[(r + way * i) % len(arms)]) for i in range(len(arms))]
        if stage == "screen" and r < 2:
            out.append((r, "probe"))
    return out


def pending(rows, stage, arms):
    """What is left to run. A pair with a launch in the wrong cache state, or
    cut off by the end of the hold, comes again after all the others. What the
    launch measured plays no part, and one that failed is not run again."""
    tries, again = {}, {}
    for r in rows:
        key = (r["round"], r["arm"])
        if r["stage"] == stage:
            if r["state"] == "cold":
                tries[key], again[key] = tries.get(key, 0) + 1, False
            again[key] |= r.get("cut", False) or ("report" in r and not valid(r))
    todo = schedule(stage, arms)
    return [x for x in todo if x not in tries] + [x for x in todo if again.get(x) and tries[x] < TRIES]


def launch(exe, arm, work, folder, frames, seconds=90.0):
    """One process, stopped after `seconds`. Returns what is recorded."""
    out = work / "report"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir()
    report = out / "report.json"
    if arm == "demo":
        args = ["--renderer=gpu", "--perf-check", str(out)]
    elif arm == "probe":
        args = ["probe", str(PROBE), str(report)]
    else:
        args = ["suite", arm, str(report)] + ([str(frames)] if frames else [])
    before, cpu, t0 = cache_files(folder), cpu_times(), time.time()
    cut = False
    with subprocess.Popen([str(exe), *args], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, errors="replace") as p:
        try:
            err = p.communicate(timeout=max(seconds, 1.0))[1][-2000:]
            code = p.returncode
        except subprocess.TimeoutExpired:
            p.kill()
            p.communicate()
            code, err, cut = None, f"stopped after {seconds:.0f} s", seconds < 90
        row = {"exit": code, "started": t0, "seconds": round(time.time() - t0, 1), "system_peak_mb": system_peak(p)}
    if cut:
        row["cut"] = True
    after = cpu_times()
    if cpu and after and after[1] > cpu[1]:
        row["all_cpu_percent"] = round(100 * (1 - (after[0] - cpu[0]) / (after[1] - cpu[1])))
    now = cache_files(folder)
    row["new_cache_files"] = len(now.keys() - before.keys())
    row["grown_cache_files"] = sum(now[f] != before[f] for f in now.keys() & before.keys())
    found = sorted(out.glob("*.json"))
    try:
        row["report"] = json.loads(found[0].read_text(encoding="utf-8"))
    except (IndexError, ValueError) as e:
        row["error"] = f"no report ({e}): {err}"
    return row


def run(a):
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    log = out / "launches.jsonl"
    folder = Path(a.shader_cache or Path(os.environ.get("LOCALAPPDATA", "")) / "NVIDIA" / "GLCache")
    if not folder.is_dir():
        sys.exit(f"no shader cache folder {folder}: cold and warm could not be told apart")
    arms = CONTROLS + (a.arms.split(",") if a.arms else CANDIDATES if a.stage == "screen" else [])
    end, longest = time.monotonic() + a.minutes * 60, 30.0
    # A copy may still be open in the virus scanner when the folder goes.
    with tempfile.TemporaryDirectory(prefix="first-launch-", ignore_cleanup_errors=True) as tmp:
        n = 0
        while todo := pending(load(out), a.stage, arms):
            rnd, arm = todo[0]
            if time.monotonic() + longest * 1.3 > end:
                print(f"time is up: {len(todo)} pairs left, run the same command in the next hold")
                return
            t0 = time.monotonic()
            src = Path(a.demo if arm == "demo" else a.example)
            exe = Path(tmp) / f"fl-{uuid.uuid4().hex[:12]}{src.suffix}"
            shutil.copy2(src, exe)
            rows = []
            for state in ["cold"] if arm == "probe" else ["cold", "warm"]:
                shots = a.stage == "screen" and state == "warm" and arm != "demo"
                shots = shots and (rnd == 0 or (rnd == 1 and arm == "stock"))
                name = f"{arm}-{rnd}.frames"
                row = launch(exe, arm, Path(tmp), folder, out / name if shots else None, min(90.0, end + GRACE - time.monotonic()))
                row |= {"stage": a.stage, "round": rnd, "arm": arm, "state": state}
                if shots:
                    row["frames"] = name
                rows.append(row)
                print(describe(row), flush=True)
            # Both or neither, so that a stopped pair is run again.
            with log.open("a", encoding="utf-8") as f:
                f.writelines(json.dumps(r) + "\n" for r in rows)
            try:
                exe.unlink()
            except OSError:
                pass  # the folder goes at the end
            longest = max(longest if n else 0.0, time.monotonic() - t0)
            n += 1
    if a.stage == "screen":
        frames(out, a.example)
    print("stage complete")


def frames(out, example):
    """Every arm's frames against stock's, by the example's own compare."""
    base = out / "stock-0.frames"
    result = {}
    for f in sorted(out.glob("*.frames")):
        if f != base:
            p = subprocess.run([example, "compare", str(base), str(f)], capture_output=True, text=True)
            result[f.stem] = json.loads(p.stdout)["compare"] if p.returncode == 0 else p.stderr
    (out / "frames.json").write_text(json.dumps(result, indent=1), encoding="utf-8")


def load(out):
    log = Path(out) / "launches.jsonl"
    return [json.loads(x) for x in log.read_text(encoding="utf-8").splitlines()] if log.exists() else []


def valid(row):
    """A complete report, from a cache in the state it should have."""
    return "report" in row and (row["new_cache_files"] > 0) == (row["state"] == "cold")


def peak(row):
    return row["report"]["memory"]["peak_process_mb"]


def whole_peak(row):
    """The highest reading of the whole launch. The suite samples only while it
    runs; an option's work before it must not hide a peak there."""
    seen = row["report"].get("first_launch", {}).get("memory", {}).get("peak", {})
    return max(peak(row), seen.get("resident_mb", 0.0))


def failed(row):
    v = row["report"]
    names = [c["check"] for c in v["checks"] if not c["pass"]]
    return names or ([] if v["pass"] else ["suite"])


def describe(row):
    head = f"{row['stage']} {row['round']} {row['arm']} {row['state']}: "
    if "report" not in row:
        return head + row["error"]
    head += "" if valid(row) else f"LEFT OUT ({row['new_cache_files']} new cache files) "
    if row["arm"] == "probe":
        return head + f"peak {row['report']['memory']['peak']['resident_mb']} MB"
    fails = ", ".join(failed(row))
    return head + f"peak {peak(row):.2f} MB (whole launch {whole_peak(row):.2f}, Windows {row.get('system_peak_mb')}), p95 {row['report']['frame_ms']['p95']} ms, " + (f"FAIL {fails}" if fails else "pass")


def judge(rows, shots):
    """The decision rule. Returns (lines, {arm: verdict})."""
    lines, verdicts = [], {}
    rows = [r for r in rows if r["stage"] == "confirm"]
    good = {}
    for r in rows:
        if valid(r):
            good.setdefault((r["arm"], r["state"]), []).append(r)
        else:
            lines.append("left out: " + describe(r))
    arms = list(dict.fromkeys(r["arm"] for r in rows))

    def med(arm, state, f=peak):
        return statistics.median(map(f, good[arm, state]))

    def p95(r):
        return r["report"]["frame_ms"]["p95"]

    why = []
    for arm in CONTROLS:
        for state in ("cold", "warm"):
            n = len(good.get((arm, state), []))
            if n < CONFIRM_ROUNDS:
                why.append(f"{arm} has {n} good {state} launches, not {CONFIRM_ROUNDS}")
    if not why:
        fails = sum("peak_rss" in failed(r) for r in good["demo", "cold"])
        n = len(good["demo", "cold"])  # over 8 if a pair was run again
        if fails * CONFIRM_ROUNDS < MIN_FAILS * n:
            why.append(f"the demo itself failed peak_rss in only {fails} of {n} cold launches")
        for x, y in (("stock", "demo"), ("default", "stock")):
            d = med(x, "cold") - med(y, "cold")
            if abs(d) > SAME:
                why.append(f"{x} differs from {y} by {d:+.2f} MB cold")
    if why:
        return lines + ["NO DECISION, the controls do not hold: " + "; ".join(why)], {}
    for arm in (a for a in arms if a not in CONTROLS):
        no = []
        for state in ("cold", "warm"):
            g = good.get((arm, state), [])
            if len(g) < CONFIRM_ROUNDS:
                no.append(f"only {len(g)} good {state} launches")
                continue
            bad = sorted({c for r in g for c in failed(r)})
            if bad:
                no.append(f"{state}: fails {', '.join(bad)}")
            top = max(map(whole_peak, g))
            if top > LIMIT:
                no.append(f"{state}: peak up to {top:.2f} MB, over {LIMIT:.0f}")
            base = med("stock", state, p95)
            if med(arm, state, p95) > max(base * FRAME_MORE[0], base + FRAME_MORE[1]):
                no.append(f"{state}: frame p95 {med(arm, state, p95):.2f} ms against {base:.2f}")
        added = [r["report"]["first_launch"]["added_ms"] for r in good.get((arm, "cold"), [])]
        if added and max(added) > ADDED_MS:
            no.append(f"adds up to {max(added):.0f} ms before the first frame")
        look = shots.get(f"{arm}-0")
        if not isinstance(look, list):
            no.append("no frames compared")
        elif max(f["largest"] for f in look) > COLOUR:
            no.append(f"frames differ by up to {max(f['largest'] for f in look)} levels")
        saved = med("stock", "cold") - med(arm, "cold") if good.get((arm, "cold")) else 0.0
        verdict = "ADOPT" if not no else "HELPS, NOT ENOUGH" if saved > SAME else "NO EFFECT"
        verdicts[arm] = verdict
        lines.append(f"{arm}: {verdict}, saves {saved:.2f} MB cold (median)" + "".join("\n    " + x for x in no))
    return lines, verdicts


def show(out):
    rows = load(out)
    for r in rows:
        print(describe(r))
    print()
    for stage in ("screen", "confirm"):
        got = {}
        for r in rows:
            if r["stage"] == stage and r["arm"] != "probe" and valid(r):
                got.setdefault((r["arm"], r["state"]), []).append(peak(r))
        for (arm, state), p in got.items():
            print(f"{stage} {arm} {state}: {len(p)} launches, peak {min(p):.2f} / {statistics.median(p):.2f} / {max(p):.2f} MB (lowest / median / highest)")


def decide(out):
    f = Path(out) / "frames.json"
    lines, _ = judge(load(out), json.loads(f.read_text(encoding="utf-8")) if f.exists() else {})
    print("\n".join(lines))


def self_test():
    def row(arm, state, i, mb, **more):
        checks = [{"check": "peak_rss", "pass": mb <= BUDGET}]
        rep = {"pass": mb <= BUDGET, "checks": checks, "frame_ms": {"p95": more.get("p95", 5.0)},
               "memory": {"peak_process_mb": mb}, "first_launch": {"added_ms": more.get("added", 0.0), "memory": {"peak": {"resident_mb": more.get("tour", 0.0)}}}}
        return {"stage": "confirm", "round": i, "arm": arm, "state": state,
                "new_cache_files": more.get("files", 2 if state == "cold" else 0), "report": rep}

    def arm(name, cold, n=8, **more):
        return [row(name, "cold", i, cold + i * 0.3, **more) for i in range(n)] + [row(name, "warm", i, 130.0, p95=more.get("p95", 5.0)) for i in range(n)]

    controls = arm("demo", 195) + arm("stock", 195) + arm("default", 195)
    same = {"x-0": [{"largest": 0}]}

    def verdict(rows, shots=same):
        return judge(rows, shots)[1].get("x")

    assert verdict(controls + arm("x", 176)) == "ADOPT"
    # Each condition alone stops it.
    assert verdict(controls + arm("x", 187.5)) == "HELPS, NOT ENOUGH"  # up to 189.6: within the budget, not the margin
    assert verdict(controls + arm("x", 194)) == "NO EFFECT"
    assert verdict(controls + arm("x", 176, p95=6.0)) == "HELPS, NOT ENOUGH"
    assert verdict(controls + arm("x", 176, added=71.0)) == "HELPS, NOT ENOUGH"
    assert verdict(controls + arm("x", 176, n=7)) == "HELPS, NOT ENOUGH"
    assert verdict(controls + arm("x", 176), {"x-0": [{"largest": 3}]}) == "HELPS, NOT ENOUGH"
    assert verdict(controls + arm("x", 176), {}) == "HELPS, NOT ENOUGH"
    # A peak before the suite, which the suite's own figure does not see.
    assert verdict(controls + arm("x", 176, tour=188.9)) == "ADOPT"
    assert verdict(controls + arm("x", 176, tour=189.1)) == "HELPS, NOT ENOUGH"
    # Launches that were not cold do not count.
    assert verdict(controls + arm("x", 176, files=0)) != "ADOPT"
    # No verdict at all when a control is off.
    assert judge(arm("demo", 180) + arm("stock", 180) + arm("default", 180) + arm("x", 150), same)[1] == {}
    assert judge(arm("demo", 195) + arm("stock", 195) + arm("default", 185) + arm("x", 176), same)[1] == {}
    # A pair comes again for its cache state or a cut, never for its figures,
    # and not for ever.
    names = [*CONTROLS, "x"]
    ran = [x for r, a in schedule("confirm", names) for x in (row(a, "cold", r, 195), row(a, "warm", r, 130))]
    assert pending(ran, "confirm", names) == [] and pending(ran[2:], "confirm", names) == [(0, "demo")]
    ran[2]["report"]["pass"] = False
    del ran[4]["report"]
    assert pending(ran, "confirm", names) == []
    wrong = [row("stock", "cold", 0, 195), row("stock", "warm", 0, 195, files=2)]
    ran[2:4] = wrong
    assert pending(ran, "confirm", names) == [(0, "stock")] and pending(ran[2:], "confirm", names) == [(0, "demo"), (0, "stock")]
    assert pending(ran + wrong, "confirm", names) == [(0, "stock")] and pending(ran + wrong * 2, "confirm", names) == []
    assert pending(ran + [row("stock", "cold", 0, 195), row("stock", "warm", 0, 130)], "confirm", names) == []
    ran[4]["cut"] = True
    assert (0, ran[4]["arm"]) in pending(ran, "confirm", names)
    # Real processes: Windows' own peak, and a launch that must be stopped.
    with tempfile.TemporaryDirectory() as t:
        got = launch(sys.executable, "demo", Path(t), t, None, 30)  # refuses the arguments
        assert "report" not in got and got["exit"] and "cut" not in got
        assert (got["system_peak_mb"] or 0) > 1 or os.name != "nt"
    for stage in ("screen", "confirm"):
        s = [x for x in schedule(stage, CONTROLS + CANDIDATES) if x[1] != "probe"]
        assert len(s) == len(set(s)) == 8 * (SCREEN_ROUNDS if stage == "screen" else CONFIRM_ROUNDS)
        first = [next(a for r, a in s if r == n) for n in range(3)]
        assert len(set(first)) == 3
    print("first-launch self-test: pass")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("mode", choices=["run", "show", "decide", "self-test"])
    p.add_argument("out", nargs="?")
    p.add_argument("--demo")
    p.add_argument("--example")
    p.add_argument("--stage", choices=["screen", "confirm"])
    p.add_argument("--arms", help="candidates, with commas")
    p.add_argument("--minutes", type=float, default=5.5)
    p.add_argument("--shader-cache", help="the driver's folder, if not the usual one")
    a = p.parse_args()
    if a.mode == "self-test":
        return self_test()
    if not a.out:
        p.error("name the folder for the results")
    if a.mode == "run":
        if not (a.demo and a.example and a.stage) or (a.stage == "confirm" and not a.arms):
            p.error("run needs --demo, --example and --stage, and --arms to confirm")
        return run(a)
    return show(a.out) if a.mode == "show" else decide(a.out)


if __name__ == "__main__":
    main()
