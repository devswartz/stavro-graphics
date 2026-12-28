#!/usr/bin/env python3
"""Compare the first GPU window of two builds of the demo on a real card.

The plan and the rule are docs/COLD-CREATE.md. Windows with an NVIDIA card:

    python -I cold-create.py run OUT --old OLD.exe --new NEW.exe
    python -I cold-create.py show OUT
    python -I cold-create.py decide OUT
    python -I cold-create.py self-test
    python -I cold-create.py prove OUT --old OLD.exe --new NEW.exe

`run` starts one fresh process after another and stops before the quiet hold
is over; the same command again goes on where it stopped. A round starts both
builds, on the GPU under a file name never used before (`fresh`: a cold driver
shader cache), then the same file again (`warm`), then on the CPU (`cpu`). A
round disturbed by something else is left out whole and run again after the
others, whatever it measured. `prove` lists the demo's windows and tries the
outside timing on a few launches that never count.
"""
import argparse
import importlib.util
import json
import math
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import uuid
from pathlib import Path

spec = importlib.util.spec_from_file_location("first_launch", Path(__file__).with_name("first-launch.py"))
fl = importlib.util.module_from_spec(spec)
sys.dont_write_bytecode = True  # no compiled copy with a local path in it
spec.loader.exec_module(fl)

ARMS, STATES = ["old", "new"], ["fresh", "warm", "cpu"]
# The rule, fixed on 2026-12-27 before any launch of the new build on a real card.
ROUNDS = 24
TRIES = 3  # of a round that was left out
BUDGET = 500.0  # judged by the shell itself, ms
LONGER = 10.0  # ms: a median difference above this is "longer", even if it could be chance
TITLE = "Stavro Graphics M0"  # of the demo's own window, in both builds
COLD, WARM = "lifecycle: create to first frame, cold", "lifecycle: create to first frame, warm"


def is_demo_window(title, visible, size):
    """Whether a window of the demo's process is the one the user sees. winit
    makes another with the style WS_VISIBLE when the event loop starts, 0 x 0
    and without a title; that is what the first hold timed by mistake."""
    return visible and size[0] > 0 and size[1] > 0 and title == TITLE


def windows_of(pid):
    """[{class, title, visible, style, size of the client area}] of a process."""
    import ctypes
    from ctypes import wintypes as w

    user, found = ctypes.WinDLL("user32"), []

    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def each(window, _):
        h, owner, area = w.HWND(window), w.DWORD(), w.RECT()
        user.GetWindowThreadProcessId(h, ctypes.byref(owner))
        if owner.value == pid:
            # GetWindowText asks another program's window nothing: it reads the
            # title that Windows keeps, so a busy demo cannot hold it up.
            title, name = ctypes.create_unicode_buffer(256), ctypes.create_unicode_buffer(256)
            user.GetWindowTextW(h, title, 256)
            user.GetClassNameW(h, name, 256)
            user.GetClientRect(h, ctypes.byref(area))
            found.append({"class": name.value, "title": title.value, "visible": bool(user.IsWindowVisible(h)),
                          "style": f"{user.GetWindowLongW(h, -16) & 0xFFFFFFFF:#010x}", "size": [area.right, area.bottom]})
        return True

    user.EnumWindows(each, 0)
    return found


class Watch(fl.Watch):
    """The same, but only the demo's real window counts as visible."""

    def visible(self):
        return any(is_demo_window(x["title"], x["visible"], x["size"]) for x in windows_of(self.pid))


def created_ms(process, wall):
    """ms from the wall clock `wall` (100 ns units) to the moment at which Windows
    says it created the process. It checks the new program before that."""
    import ctypes

    t = [ctypes.c_ulonglong() for _ in range(4)]
    ctypes.WinDLL("kernel32").GetProcessTimes(ctypes.c_void_p(int(process._handle)), *map(ctypes.byref, t))
    return (t[0].value - wall) / 1e4


def wall_clock():
    import ctypes

    t = ctypes.c_ulonglong()
    ctypes.WinDLL("kernel32").GetSystemTimePreciseAsFileTime(ctypes.byref(t))
    return t.value


def order(rnd):
    """Which build starts, by round: old new, new old, ..."""
    return ARMS if rnd % 2 == 0 else ARMS[::-1]


def check(row, name):
    return next(c for c in row["report"]["checks"] if c["name"] == name)


def cold(row):
    return check(row, COLD)["detail"]["ms"]


def after_show(row):
    """ms from the shown window to the first frame. Both builds report it, in
    one lap on the CPU and in two on the GPU."""
    steps = check(row, COLD)["detail"]["breakdown"]["steps"]
    shown = [s["step"] for s in steps].index("show_window")
    assert len(steps) > shown + 1, "no laps after show_window"
    return sum(s["ms"] for s in steps[shown + 1:])


def to_frame(row):
    """Process start to first frame, ms, measured alike for both builds: until
    the window was seen on the screen from outside, plus the program's own
    laps from there on. The end of `show_window` can be missing from it, for
    either build."""
    return row["window_visible_ms"] + after_show(row)


def failed(row):
    """Checks missed, except the cold create, which is counted by itself."""
    if "report" not in row:
        return [row.get("error", "no report")]
    out = [c["name"] for c in row["report"]["checks"] if not c["pass"] and c["name"] != COLD]
    if row["state"] != "cpu" and row["report"].get("renderer") != "gpu":
        out.append("not on the GPU")
    return out


def left_out(rows):
    """Why a round does not count. No time that it measured plays a part, and
    a launch that crashed is no reason: it is a failure of its build."""
    why = []
    for r in rows:
        no = fl.disturbed(r) + (["cut off by the end of the hold"] if r.get("cut") else [])
        if r["state"] != "cpu" and "report" in r and (r["new_cache_files"] > 0) != (r["state"] == "fresh"):
            no.append("wrong state of the shader cache")
        if "report" in r and r["window_visible_ms"] is None:
            no.append("the window was not seen")
        why += [f"{r['arm']} {r['state']}: {x}" for x in no]
    if len(rows) != len(ARMS) * len(STATES):
        why.append("incomplete")
    return why


def tries(rows):
    """{round: [the launches of each try]}"""
    out = {}
    for r in rows:
        out.setdefault(r["round"], {}).setdefault(r["attempt"], []).append(r)
    return {n: [t[a] for a in sorted(t)] for n, t in out.items()}


def pending(rows):
    """[(round, try)]: the new ones first, then those that were left out."""
    done = tries(rows)
    again = [(n, len(t)) for n, t in sorted(done.items()) if left_out(t[-1]) and len(t) < TRIES]
    return [(n, 0) for n in range(ROUNDS) if n not in done] + again


def interval(diffs):
    """(low, median, high): a 95 % interval of the median, from the order of
    the differences alone, so one very slow launch cannot move it."""
    x, n = sorted(diffs), len(diffs)
    below, k = 0.0, 0
    while (below := below + math.comb(n, k) / 2**n) <= 0.025:
        k += 1
    if k == 0:
        return -math.inf, statistics.median(x), math.inf
    return x[k - 1], statistics.median(x), x[n - k]


def judge(rows):
    """(verdict, lines)"""
    kept = [t[-1] for t in tries(rows).values() if not left_out(t[-1])]
    lines = [f"{len(kept)} of {ROUNDS} rounds count"]
    # Every launch, also of rounds that are left out.
    crashed = {a: [f"round {r['round']} {r['state']}: {x}" for r in rows if r["arm"] == a and not r.get("cut") for x in failed(r)] for a in ARMS}
    for a in ARMS:
        gpu = [r for r in rows if r["arm"] == a and r["state"] != "cpu" and "report" in r]
        misses = [cold(r) for r in gpu if cold(r) > BUDGET]
        lines.append(f"{a}: {len(misses)} of {len(gpu)} GPU launches over {BUDGET:.0f} ms {misses}; other failures: {crashed[a] or 'none'}")
        lines[-1] += "" if a == "old" or misses or not gpu else f" (so the true rate is below {100 * (1 - 0.05 ** (1 / len(gpu))):.0f} %, with 95 % confidence)"
    if pending(rows):
        return "NOT FINISHED", lines + [f"rounds left: {pending(rows)}"]
    if len(kept) < ROUNDS:
        return "NO DECISION", lines + ["too many rounds were left out"]
    got = {}
    for state in STATES:
        for what, f in (("cold create", cold), ("process start to first frame", to_frame)):
            pairs = []
            for t in kept:
                one = {r["arm"]: r for r in t if r["state"] == state and "report" in r}
                if len(one) == 2:
                    pairs.append((f(one["old"]), f(one["new"])))
            if not pairs:
                return "NOT ACCEPTED" if crashed["new"] else "NO DECISION", lines + [f"{state}: no pair of reports"]
            low, mid, high = got[state, what] = interval([n - o for o, n in pairs])
            o, n = (statistics.median(p[i] for p in pairs) for i in (0, 1))
            lines.append(f"{state}, {what}: old {o:.1f}, new {n:.1f}; new less old {mid:+.1f} ms ({low:+.1f} to {high:+.1f}), {len(pairs)} pairs")
    if crashed["new"]:
        return "NOT ACCEPTED", lines + ["the new build failed another check"]
    longer = [f"{s}, {w}" for (s, w), (low, mid, _) in got.items() if low > 0 or mid > LONGER]
    if longer:
        return "NOT ACCEPTED", lines + ["longer: " + "; ".join(longer)]
    create, frame = ([got[s, w][2] < 0 for s in ("fresh", "warm")] for w in ("cold create", "process start to first frame"))
    if any(c and f for c, f in zip(create, frame)):
        return "FASTER", lines + ["cold create and process start to first frame are both shorter: " + ", ".join(s for s, c, f in zip(("fresh", "warm"), create, frame) if c and f)]
    if any(create):
        return "ONLY MOVED", lines + ["the cold create is shorter, the time from process start is not"]
    return "NO GAIN SHOWN", lines


def launch(exe, arm, state, rnd, attempt, work, folder, seconds):
    out = work / "report"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir()
    before, t0, cut = fl.cache_files(folder), time.time(), False
    args = [str(exe), "--shell-smoke", f"--renderer={'cpu' if state == 'cpu' else 'gpu'}", str(out)]
    # To files: a full pipe would hold the program up.
    with (work / "err.txt").open("w+", encoding="utf-8", errors="replace") as err:
        wall, began = wall_clock(), time.perf_counter()
        with subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=err) as p:
            watcher = Watch(p.pid, began)
            watcher.start()
            try:
                code = p.wait(max(seconds, 1.0))
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()
                code, cut = None, seconds < 90
            row = {"round": rnd, "attempt": attempt, "arm": arm, "state": state, "started": t0, "exit": code, "seconds": round(time.time() - t0, 1), "system_peak_mb": fl.system_peak(p), "created_ms": round(created_ms(p, wall), 1)} | watcher.result()
        err.seek(0)
        said = err.read()[-2000:]
    if cut:
        row["cut"] = True
    row["new_cache_files"] = len(fl.cache_files(folder).keys() - before.keys())
    try:
        row["report"] = json.loads(next(iter(sorted(out.glob("*.json")))).read_text(encoding="utf-8"))
    except (StopIteration, ValueError) as e:
        row["error"] = f"no report ({type(e).__name__}): {said}"
    return row


def describe(r):
    head = f"round {r['round']}.{r['attempt']} {r['arm']} {r['state']}: "
    if "report" not in r:
        return head + r["error"]
    seen = f"start to frame {to_frame(r):.1f}" if r["window_visible_ms"] is not None else "window not seen"
    own = (r["report"].get("launch") or {}).get("process_start_to_first_frame_ms")
    return head + f"cold create {cold(r):.1f}, {seen}" + (f" (its own count {own:.1f})" if own else "") + f", other programs {r['others']['all']} cores" + "".join(f", FAILED {x}" for x in failed(r))


def load(out):
    log = Path(out) / "launches.jsonl"
    return [json.loads(x) for x in log.read_text(encoding="utf-8").splitlines()] if log.exists() else []


def run(a):
    if os.name != "nt":
        sys.exit("run needs Windows")
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    folder = Path(a.shader_cache or Path(os.environ.get("LOCALAPPDATA", "")) / "NVIDIA" / "GLCache")
    if not folder.is_dir():
        sys.exit(f"no shader cache folder {folder}: fresh and warm could not be told apart")
    programs, end, longest = {"old": a.old, "new": a.new}, time.monotonic() + a.minutes * 60, 60.0
    with tempfile.TemporaryDirectory(prefix="cold-create-", ignore_cleanup_errors=True) as tmp:
        while todo := pending(load(out)):
            if longest * 1.1 > end - time.monotonic():
                return print(f"time is up: {len(todo)} rounds left, run the same command in the next hold")
            (rnd, attempt), t0, rows = todo[0], time.monotonic(), []
            for arm in order(rnd):
                exe = Path(tmp) / f"cc-{uuid.uuid4().hex[:12]}.exe"
                shutil.copy2(programs[arm], exe)
                for state in STATES:
                    rows.append(launch(exe, arm, state, rnd, attempt, Path(tmp), folder, min(90.0, end - time.monotonic())))
                    print(describe(rows[-1]), flush=True)
                try:
                    exe.unlink()
                except OSError:
                    pass  # the folder goes at the end
            for why in left_out(rows):
                print(f"round {rnd}.{attempt} is left out: {why}")
            with (out / "launches.jsonl").open("a", encoding="utf-8") as f:
                f.writelines(json.dumps(r) + "\n" for r in rows)
            longest = max(longest if rnd else 0.0, time.monotonic() - t0)
    print("complete")


AGREE = 15.0  # ms between the outside timing and the new build's own


def proof(rows):
    """[why the outside timing cannot be trusted], fixed before it was tried."""
    why = []
    for r in rows:
        name = f"round {r['round']} {r['arm']} {r['state']}"
        if "report" not in r or r["window_visible_ms"] is None:
            why.append(f"{name}: no report or no window seen")
        elif to_frame(r) < cold(r):
            why.append(f"{name}: the window was seen before the cold create could have shown it")
    if why:
        return why
    for state in STATES:
        new = [r for r in rows if (r["arm"], r["state"]) == ("new", state)]
        own = [r["report"]["launch"]["process_start_to_first_frame_ms"] for r in new]
        apart = {"from the process's creation": [to_frame(r) - r["created_ms"] - o for r, o in zip(new, own)]}
        # A file never seen before is checked by Windows before the process
        # exists. The program cannot count that, the runner does.
        if state != "fresh":
            apart["from the start command"] = [to_frame(r) - o for r, o in zip(new, own)]
        for what, x in apart.items():
            if not x or abs(statistics.median(x)) > AGREE:
                why.append(f"new {state}: {what}, the outside timing and the build's own differ by {[round(v, 1) for v in x]}")
    return why


def prove(a):
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    folder = Path(a.shader_cache or Path(os.environ.get("LOCALAPPDATA", "")) / "NVIDIA" / "GLCache")
    rows = []
    with tempfile.TemporaryDirectory(prefix="cold-create-", ignore_cleanup_errors=True) as tmp:
        for arm in ARMS:
            seen, began = {}, time.perf_counter()
            (Path(tmp) / "list").mkdir(exist_ok=True)
            with subprocess.Popen([str(getattr(a, arm)), "--shell-smoke", "--renderer=gpu", str(Path(tmp) / "list")], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as p:
                while p.poll() is None:
                    for x in windows_of(p.pid):
                        seen.setdefault(json.dumps(x), round(1000 * (time.perf_counter() - began)))
                    time.sleep(0.01)
            (out / f"windows-{arm}.json").write_text(json.dumps([json.loads(k) | {"first_seen_ms": v} for k, v in seen.items()], indent=1), encoding="utf-8")
        for n in range(3):
            for arm in order(n):
                exe = Path(tmp) / f"cc-{uuid.uuid4().hex[:12]}.exe"
                shutil.copy2(getattr(a, arm), exe)
                rows += [launch(exe, arm, state, n, 0, Path(tmp), folder, 90.0) for state in STATES]
    (out / "launches.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8")
    for r in rows:
        print(describe(r) + f", created after {r['created_ms']} ms")
    why = proof(rows)
    print("\n".join(why + ["NOT PROVEN" if why else "PROVEN"]))
    sys.exit(1 if why else 0)


def self_test():
    """The rule on made-up launches, with a negative control for each part."""

    def rows(create=(0, 0, 0), frame=(0, 0, 0), change=None):
        out = []
        for n in range(ROUNDS):
            for arm in order(n):
                for i, state in enumerate(STATES):
                    wobble = (n * 7) % 11  # the machine, the same for both builds
                    wobble += (n % 3) if arm == "new" else 0
                    c = 300.0 + wobble + (create[i] if arm == "new" else 0)
                    seen = 400.0 + wobble + (frame[i] if arm == "new" else 0)
                    last = ["first_paint_and_present"] if state == "cpu" else ["first_paint", "first_present"]
                    detail = {"ms": c, "breakdown": {"steps": [{"step": s, "ms": 5.0} for s in ("window", "show_window", "geometry", *last)]}}
                    r = {"round": n, "attempt": 0, "arm": arm, "state": state, "exit": 0, "window_visible_ms": seen, "new_cache_files": 2 if state == "fresh" else 0,
                         "others": {"programs": [], "all": 0.1, "windows": [], "jobs": [], "free_mb": 9999},
                         "report": {"renderer": "cpu" if state == "cpu" else "gpu", "checks": [{"name": COLD, "pass": c <= BUDGET, "detail": detail}, {"name": WARM, "pass": True}]}}
                    if change:
                        change(r)
                    out.append(r)
        return out

    def at(n, arm, state, f):
        def change(r):
            if (r["round"], r["arm"], r["state"]) == (n, arm, state):
                f(r)
        return change

    # Seen from outside at 400, then 3 laps of 5 ms on the GPU and 2 on the CPU.
    assert [to_frame(r) for r in rows()[:3]] == [415.0, 415.0, 410.0]
    faster = dict(create=(-60, -40, 0), frame=(-60, -40, 0))

    def expect(what, verdict, **k):
        got, lines = judge(rows(**k))
        assert got == verdict, (what, got, lines)
        return lines

    expect("a real gain", "FASTER", **faster)
    expect("a gain in one state is enough", "FASTER", create=(-60, 0, 0), frame=(-60, 0, 0))
    expect("nothing changed", "NO GAIN SHOWN")
    expect("a little longer, but surely", "NOT ACCEPTED", create=(-60, -40, 0), frame=(-60, 5, 0))
    # Two thirds of the launches 60 ms faster by chance of the machine: not shown.
    expect("too noisy to tell", "NO GAIN SHOWN", change=lambda r: check(r, COLD)["detail"].update({"ms": check(r, COLD)["detail"]["ms"] + (-60 if r["round"] % 3 else 200) * (r["arm"] == "new")}))
    expect("the timer moved, the user waits as long", "ONLY MOVED", create=(-60, -40, 0))
    expect("the user waits longer", "NOT ACCEPTED", create=(-60, -40, 0), frame=(20, 20, 0))
    expect("the CPU got slower", "NOT ACCEPTED", create=(-60, -40, 20), frame=(-60, -40, 20))
    # One wild launch neither makes nor hides a gain, and is counted.
    wild = at(3, "new", "fresh", lambda r: check(r, COLD).update({"pass": False, "detail": check(r, COLD)["detail"] | {"ms": 900.0}}))
    lines = expect("one miss of the new build", "FASTER", change=wild, **faster)
    assert any("new: 1 of 48" in x and "900.0" in x for x in lines), lines
    lines = expect("no miss", "FASTER", **faster)
    assert any("new: 0 of 48" in x and "below 6 %" in x for x in lines), lines
    # Any other failed check, a crash and the CPU in place of the GPU stop it.
    expect("warm create fails", "NOT ACCEPTED", change=at(3, "new", "warm", lambda r: check(r, WARM).update({"pass": False})), **faster)
    expect("a crash", "NOT ACCEPTED", change=at(3, "new", "fresh", lambda r: r.pop("report")), **faster)
    expect("only crashes", "NOT ACCEPTED", change=lambda r: r.pop("report") if r["arm"] == "new" else None)
    expect("fell back to the CPU", "NOT ACCEPTED", change=at(3, "new", "warm", lambda r: r["report"].update({"renderer": "cpu"})), **faster)
    # Left out by rule, never by figure.
    reasons = {"other programs": lambda r: r["others"].update({"all": 9.0}), "a compiler": lambda r: r["others"].update({"jobs": ["cargo.exe"]}),
               "shader cache": lambda r: r.update({"new_cache_files": 0}), "cut off": lambda r: r.update({"cut": True}), "not seen": lambda r: r.update({"window_visible_ms": None})}
    for what, f in reasons.items():
        bad = rows(change=at(5, "old", "fresh", f), **faster)
        assert pending(bad) == [(5, 1)], (what, pending(bad))
        assert judge(bad)[0] == "NOT FINISHED", what
    slow = rows(change=at(5, "old", "fresh", lambda r: check(r, COLD)["detail"].update({"ms": 5000.0})), **faster)
    assert pending(slow) == [], "a slow launch was left out for its figure"
    never = rows(change=lambda r: reasons["cut off"](r) if r["round"] == 5 else None)
    never += [r | {"attempt": n} for r in never if r["round"] == 5 for n in (1, 2)]
    assert judge(never)[0] == "NO DECISION", judge(never)
    assert pending([]) == [(n, 0) for n in range(ROUNDS)]
    assert sum(order(n)[0] == "old" for n in range(ROUNDS)) == ROUNDS / 2
    # 24 differences: the 7th from either end, 97.7 % (P(X <= 6) = 0.0113).
    assert interval(list(range(1, 25))) == (7, 12.5, 18), interval(list(range(1, 25)))
    assert interval([1.0, 2.0])[2] == math.inf
    # The proof of the outside timing, and what must stop it.
    def tried(seen=0.0, own=0.0, early=None):
        got = rows()[:18]
        for r in got:
            r["created_ms"] = 400.0 if r["state"] == "fresh" else 2.0
            r["window_visible_ms"] += r["created_ms"] + (seen if r["arm"] == "new" else 0)
            r["report"]["launch"] = {"process_start_to_first_frame_ms": to_frame(r) - r["created_ms"] - (seen if r["arm"] == "new" else 0) + own}
        if early:
            got[early]["window_visible_ms"] = 35.0
        return proof(got)

    assert tried() == [], tried()
    assert len(tried(seen=20.0)) == 5 and len(tried(own=20.0)) == 5, "timings 20 ms apart agreed"
    assert "before the cold create" in tried(early=1)[0], "winit's window passed the proof"
    # Only the demo's real window is waited for, not winit's 0 x 0 one.
    assert is_demo_window(TITLE, True, (1100, 720))
    assert not is_demo_window("", True, (0, 0)), "winit's event target counted as the window"
    assert not is_demo_window(TITLE, True, (0, 0)), "a window without a size counted"
    assert not is_demo_window(TITLE, False, (1100, 720)), "a hidden window counted"
    assert not is_demo_window("", True, (1100, 720)), "a window that is not the demo's counted"
    if os.name == "nt":
        assert windows_of(0) == [] and Watch(os.getpid(), 0.0).visible() is False
    print("self-test ok")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("mode", choices=["run", "show", "decide", "self-test", "prove"])
    p.add_argument("out", nargs="?")
    p.add_argument("--old")
    p.add_argument("--new")
    p.add_argument("--minutes", type=float, default=5.5)
    p.add_argument("--shader-cache", help="the driver's folder, if not the usual one")
    a = p.parse_args()
    if a.mode == "self-test":
        return self_test()
    if not a.out:
        p.error("name the folder for the results")
    if a.mode in ("run", "prove"):
        if not (a.old and a.new):
            p.error(f"{a.mode} needs --old and --new")
        return run(a) if a.mode == "run" else prove(a)
    rows = load(a.out)
    if a.mode == "show":
        for r in rows:
            print(describe(r))
        for n, t in sorted(tries(rows).items()):
            for i, x in enumerate(t):
                for why in left_out(x):
                    print(f"round {n}.{i} is left out: {why}")
    verdict, lines = judge(rows)
    print("\n".join(lines))
    print(verdict)


if __name__ == "__main__":
    main()
