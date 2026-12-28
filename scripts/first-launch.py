#!/usr/bin/env python3
"""Measure and judge ways to lower a first launch's memory on a real GPU.

The plan is docs/FIRST-LAUNCH-MEMORY.md. Windows with an NVIDIA card:

    python -I first-launch.py run OUT --demo DEMO.exe --example EX.exe --stage screen
    python -I first-launch.py run OUT --demo DEMO.exe --example EX.exe --stage confirm --arms renew,early
    python -I first-launch.py run OUT --stage builds --builds base=A.exe,fonts=B.exe,exe=C.exe,both=D.exe --examples base=E.exe,...
    python -I first-launch.py run OUT --stage repeat --builds base=A.exe,both=B.exe,small=C.exe,lto=D.exe
    python -I first-launch.py run OUT --stage cpu --builds both=B.exe,small=C.exe,lto=D.exe --minutes 4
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

Newer builds of the demo judge Windows' own peak themselves (peak_rss_os). A
miss of it is a failed check here like any other, but the controls still ask
for peak_rss by name, as their rules were written. At the end such a build
starts a short powershell.exe, which a watched launch may list among the other
programs.
"""
import argparse
import json
import os
import shutil
import statistics
import struct
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from pathlib import Path

CONTROLS = ["demo", "stock", "default"]
CANDIDATES = ["early", "renew", "reduced", "paths", "renew+reduced+paths"]
SCREEN_ROUNDS, CONFIRM_ROUNDS = 3, 8
BUILDS = ["base", "fonts", "exe", "both"]  # four builds of the demo itself
BUILD_ROUNDS = 9
PROFILES = ["lto", "small"]  # "both" with other build settings; for the record only
SETTINGS = ["both", "small", "lto"]  # the same, interleaved with "both"; judged by judge_settings. The cheaper to build comes first
BASE_AT = {0: 0, 4: 1, 8: 3}  # round: place of a pair of "base" among them, a check of the machine
BASE_PEAK = 203.54  # its median cold peak, as Windows counted it, in the stage "builds"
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
# The stage "builds" has a rule of its own (judge_builds), fixed on 2026-12-27
# before any changed build was launched. It uses the figures above, except that
# frames must be identical. The stage "settings" (judge_settings) applies the
# same conditions to two build settings, with "both" as the control, and asks for
# the saving in every round. It was fixed after the stage "builds" and uses none
# of its launches. The stage "repeat" is that comparison once more, under the
# same rule, with a limit for other programs that was missing before.
REPEAT = "repeat"
# A build that passes there must also draw fast enough on the CPU: the stage
# "cpu" runs the suite in all three builds at the same moment, each on fast
# cores of its own, which they exchange from round to round.
CPU = "cpu"
CPU_CHECK = "cpu-check"  # the same rounds once, to try the method on known builds; it decides nothing
CPU_SAME = 1.05  # three copies of one build: highest median against the lowest
CPU_ROUNDS = 3  # each build once on each group of cores, in a repeated round on the same one
CPU_MORE = 1.10  # frame p95 against "both", medians of the rounds
CPU_CORES = [0xF << 2, 0xF << 6, 0xF << 10]  # two cores each (four threads), of the eight fast ones of an i9-14900
# While a launch runs, on average over it, in cores, of a PC with 32:
ONE_PROGRAM = 0.5  # any other program
ALL_PROGRAMS = 2.0  # all of them together
FREE_MB = 4096.0  # below this Windows may take memory from programs
GPU_LOOK = 8.0  # seconds kept for the last look at it
GPU_IDLE = 20  # percent, just before and after the launches
JOBS = ("cargo", "rustc", "link", "cl", "msbuild", "dotnet", "ffmpeg", "blender", "godot")  # none may run at all
SERVICES = ("svchost.exe", "services.exe", "SearchIndexer.exe", "TiWorker.exe", "WmiPrvSE.exe")  # Windows' own background work: under ALL_PROGRAMS only
SERVES = ("System", "dwm.exe", "csrss.exe", "MsMpEng.exe")  # Windows itself, working for the launch: kernel, screen, virus scanner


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


TITLE = "Stavro Graphics M0"  # of the demo's own window
TITLES = (TITLE, TITLE + " (M10 perf check)")  # with --perf-check


def is_demo_window(title, visible, size):
    """Whether a window of the demo's process is the one the user sees. winit
    makes another with the style WS_VISIBLE when the event loop starts, 0 x 0
    and without a title; until 2026-12-28 that one was timed by mistake."""
    return visible and size[0] > 0 and size[1] > 0 and title in TITLES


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


class Watch(threading.Thread):
    """What every other program does while one launch runs, and when the
    launch's own window is first visible (which is not yet its first frame).
    Windows only. A program is looked at four times a second, so one that ends
    earlier than that may be missed."""

    def __init__(self, pid, start, ours=()):
        super().__init__(daemon=True)
        self.pid, self.start_at, self.over = pid, start, threading.Event()
        self.ours = {pid, os.getpid(), *ours}
        self.first, self.last, self.window_ms, self.free = {}, {}, None, float("inf")

    def programs(self):
        """{(pid, name): seconds of CPU so far}, of every account, as Windows
        lists them (NtQuerySystemInformation, 64-bit layout)."""
        import ctypes

        query = ctypes.WinDLL("ntdll").NtQuerySystemInformation
        query.argtypes, query.restype = [ctypes.c_ulong, ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong)], ctypes.c_ulong
        need, size = ctypes.c_ulong(), 1 << 20
        while True:
            buf = ctypes.create_string_buffer(size)
            status = query(5, buf, size, ctypes.byref(need))
            if status != 0xC0000004:  # too small
                break
            size = max(size * 2, need.value + 65536)
        if status:
            raise OSError(f"cannot list the programs: {status:#x}")
        out, at = {}, 0
        while True:
            step, = struct.unpack_from("<I", buf, at)
            user, kernel, length, _, text = struct.unpack_from("<qqHH4xQ", buf, at + 40)
            pid, = struct.unpack_from("<Q", buf, at + 80)
            if pid:
                out[pid, ctypes.wstring_at(text, length // 2) if length else "?"] = (user + kernel) / 1e7
            if not step:
                return out
            at += step

    def visible(self):
        return any(is_demo_window(x["title"], x["visible"], x["size"]) for x in windows_of(self.pid))

    def look(self):
        import ctypes

        class Memory(ctypes.Structure):
            _fields_ = [("size", ctypes.c_ulong), ("load", ctypes.c_ulong)] + [(n, ctypes.c_ulonglong) for n in ("total", "free", "a", "b", "c", "d", "e")]

        now = self.programs()
        for key, cpu in now.items():
            # One that was not there at the first look started since.
            self.first.setdefault(key, 0.0 if self.last else cpu)
        self.last |= now
        m = Memory()
        m.size = ctypes.sizeof(m)
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(m)):
            self.free = min(self.free, m.free / 1048576)

    def run(self):
        due = 0.0
        while not self.over.is_set():
            if self.window_ms is None and self.visible():
                self.window_ms = round(1000 * (time.perf_counter() - self.start_at), 1)
            if time.perf_counter() >= due:
                self.look()
                due = time.perf_counter() + 0.25
            self.over.wait(0.01 if self.window_ms is None else 0.1)

    def result(self):
        """Called when the launch has ended."""
        self.over.set()
        self.join()
        self.look()
        seconds = time.perf_counter() - self.start_at
        used = {k: (self.last[k] - self.first[k]) / seconds for k in self.last if k[0] not in self.ours}
        most = sorted(used.items(), key=lambda x: -x[1])
        return {"window_visible_ms": self.window_ms, "others": {
            "programs": [[name, round(c, 3)] for (_, name), c in most if name not in SERVES and c >= 0.02],
            "all": round(sum(c for (_, name), c in most if name not in SERVES), 3),
            "windows": [[name, round(c, 3)] for (_, name), c in most if name in SERVES and c >= 0.02],
            "jobs": sorted({name for _, name in used if is_job(name)}),
            "free_mb": round(self.free)}}


def is_job(name):
    name = name.lower().removesuffix(".exe")
    return name in JOBS or name.startswith("godot")


def disturbed(row):
    """Why a launch of the stage "repeat" was disturbed by other programs.
    What it measured plays no part."""
    o = row.get("others")
    if not o:
        return ["other programs were not watched"]
    why = [f"{name} used {c:.2f} cores" for name, c in o["programs"] if c > ONE_PROGRAM and name not in SERVICES]
    if o["all"] > ALL_PROGRAMS:
        why.append(f"other programs used {o['all']:.2f} cores together")
    why += [f"{name} ran" for name in o["jobs"]]
    if o["free_mb"] < FREE_MB:
        why.append(f"only {o['free_mb']} MB of memory free")
    return why


def gpu_load():
    """Percent, the median of three looks, a few seconds after the last launch."""
    time.sleep(2)
    seen = []
    for _ in range(3):
        try:
            p = subprocess.run(["nvidia-smi", "--query-gpu=utilization.gpu", "--format=csv,noheader,nounits"], capture_output=True, text=True, timeout=10)
            seen.append(int(p.stdout.split()[0]))
        except (OSError, ValueError, IndexError, subprocess.SubprocessError):
            return None
        time.sleep(0.5)
    return statistics.median(seen)


def fits(todo, longest, left):
    """Whether the rest of the round that comes next can end within `left` seconds."""
    pairs = sum(x[0] == todo[0][0] and x[2] == todo[0][2] for x in todo)
    return pairs * longest * 1.1 + GPU_LOOK <= left


def attempts(rows):
    """{round: {attempt: its launches}} of the stage "repeat"."""
    out = {}
    for r in (r for r in rows if r["stage"] == REPEAT):
        out.setdefault(r["round"], {}).setdefault(r["attempt"], []).append(r)
    return out


def broken(launches):
    """Why a whole round is left out: other programs, a launch cut off, or one
    in the wrong cache state."""
    why = []
    for r in launches:
        no = disturbed(r) + (["cut off"] if r.get("cut") else []) + (["wrong cache state"] if "report" in r and not valid(r) else [])
        why += [f"{r['arm']} {r['state']}: {x}" for x in no]
    return why


def pending_rounds(rows, arms):
    """[(round, arm, attempt)] still to run in the stage "repeat". A round that
    is left out stops there and comes again, whole, after all the others."""
    plan, seen, now, later = {}, attempts(rows), [], []
    for r, arm in schedule(REPEAT, arms):
        plan.setdefault(r, []).append(arm)
    for r, order in plan.items():
        n = max(seen.get(r, {0: []}))
        done = seen.get(r, {}).get(n, [])
        if broken(done):
            if n + 1 < TRIES:
                later += [(r, arm, n + 1) for arm in order]
        else:
            left = [(r, arm, n) for arm in order if arm not in {x["arm"] for x in done}]
            now = left + now if done else now + left
    return now + later


def schedule(stage, arms):
    """(round, arm) in the order to run: every arm once per round, starting
    one further on each time and going backwards in every second round, so no arm
    is always early, late or after the same one."""
    rounds = {"screen": SCREEN_ROUNDS, "profiles": SCREEN_ROUNDS, "builds": BUILD_ROUNDS, "settings": BUILD_ROUNDS, REPEAT: BUILD_ROUNDS}.get(stage, CONFIRM_ROUNDS)
    out = []
    for r in range(rounds):
        way = -1 if r % 2 else 1
        out += [(r, arms[(r + way * i) % len(arms)]) for i in range(len(arms))]
        if stage == "screen" and r < 2:
            out.append((r, "probe"))
        if stage in ("settings", REPEAT) and r in BASE_AT:
            out.insert(len(out) - len(arms) + BASE_AT[r], (r, "base"))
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


def launch(exe, arm, work, folder, frames, seconds=90.0, watch=False):
    """One process, stopped after `seconds`. Returns what is recorded."""
    out = work / "report"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir()
    report = out / "report.json"
    if arm == "demo" or arm in BUILDS + PROFILES:
        args = ["--renderer=gpu", "--perf-check", str(out)]
    elif arm == "probe":
        args = ["probe", str(PROBE), str(report)]
    else:
        args = ["suite", arm, str(report)] + ([str(frames)] if frames else [])
    before, cpu, t0 = cache_files(folder), cpu_times(), time.time()
    cut, began = False, time.perf_counter()
    with subprocess.Popen([str(exe), *args], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, errors="replace") as p:
        if watch:
            watcher = Watch(p.pid, began)
            watcher.start()
        try:
            err = p.communicate(timeout=max(seconds, 1.0))[1][-2000:]
            code = p.returncode
        except subprocess.TimeoutExpired:
            p.kill()
            p.communicate()
            code, err, cut = None, f"stopped after {seconds:.0f} s", seconds < 90
        row = {"exit": code, "started": t0, "seconds": round(time.time() - t0, 1), "system_peak_mb": system_peak(p)}
        if watch:
            row |= watcher.result()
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


def full_speed(process, cores):
    """Normal priority, no power throttling, and only these cores: a program
    started from a background task would otherwise run slower than a user's."""
    import ctypes
    from ctypes import wintypes as w

    class Throttling(ctypes.Structure):
        _fields_ = [("version", w.DWORD), ("control", w.DWORD), ("state", w.DWORD)]

    k, h = ctypes.WinDLL("kernel32"), w.HANDLE(int(process._handle))
    off = Throttling(1, 1, 0)
    return bool(k.SetProcessInformation(h, 4, ctypes.byref(off), w.DWORD(ctypes.sizeof(off))) and k.SetProcessAffinityMask(h, ctypes.c_size_t(cores)))


def cpu_round(programs, n, work, seconds):
    """The suite on the CPU renderer in every build at once. One row."""
    row = {"stage": CPU, "round": n, "started": time.time(), "builds": {}}
    began, running = time.perf_counter(), {}
    for i, b in enumerate(SETTINGS):
        out = work / f"cpu-{b}"
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir()
        p = subprocess.Popen([str(Path(programs[b]).resolve()), "--renderer=cpu", "--perf-check", str(out)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=0x20)
        slot = (i + n) % len(CPU_CORES)
        running[b] = p, out
        row["builds"][b] = {"cores": slot, "full_speed": full_speed(p, CPU_CORES[slot])}
    watcher = Watch(running["both"][0].pid, began, [p.pid for p, _ in running.values()])
    watcher.start()
    for b, (p, out) in running.items():
        got = row["builds"][b]
        try:
            got["exit"] = p.wait(max(1.0, seconds - (time.perf_counter() - began)))
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()
            row["cut"] = True
    row |= {"others": watcher.result()["others"], "seconds": round(time.perf_counter() - began, 1)}
    for b, (_, out) in running.items():
        for f in out.glob("*.json"):
            try:
                row["builds"][b]["report"] = json.loads(f.read_text(encoding="utf-8"))
            except ValueError:
                pass
    return row


def cpu_broken(row):
    """Why a timing round does not count. What it measured plays no part."""
    why = disturbed(row) + (["cut off"] if row.get("cut") else [])
    return why + [f"{b}: not at full speed" for b in SETTINGS if not row["builds"][b]["full_speed"]] + [f"{b}: no report" for b in SETTINGS if "report" not in row["builds"][b]]


def cpu_pending(rows):
    """The rounds of the stage "cpu" that still need a valid try."""
    rows = [r for r in rows if r["stage"] == CPU]
    return [n for n in range(CPU_ROUNDS) if all(cpu_broken(r) for r in rows if r["round"] == n)]


def run_cpu(a, out):
    programs, end, longest = named(a.builds), time.monotonic() + a.minutes * 60, 0.0
    with tempfile.TemporaryDirectory(prefix="first-launch-", ignore_cleanup_errors=True) as tmp:
        while todo := cpu_pending(load(out)):
            left = end - time.monotonic()
            if longest * 1.1 + 2 > left:
                return print(f"time is up: {len(todo)} timing rounds have no valid try")
            row = cpu_round(programs, todo[0], Path(tmp), left - 2)
            longest = max(longest, row["seconds"])
            with (out / "launches.jsonl").open("a", encoding="utf-8") as f:
                f.write(json.dumps(row) + "\n")
            print(describe_cpu(row), flush=True)
    print("stage complete")


def run_check(a, out):
    """The method on builds whose answer is known, on a PC in use: every round
    runs once and counts, disturbed or not."""
    programs = named(a.builds)
    with tempfile.TemporaryDirectory(prefix="first-launch-", ignore_cleanup_errors=True) as tmp:
        rows = [cpu_round(programs, n, Path(tmp), 90) | {"stage": CPU_CHECK} for n in range(CPU_ROUNDS)]
    with (out / "launches.jsonl").open("a", encoding="utf-8") as f:
        f.writelines(json.dumps(r) + "\n" for r in rows)
    print("\n".join([describe_cpu(r) for r in rows] + check_lines(rows)))


def cpu_medians(rows):
    return {b: statistics.median(r["builds"][b]["report"]["frame_ms"]["p95"] for r in rows) for b in SETTINGS}


def check_lines(rows):
    if any("report" not in b for r in rows for b in r["builds"].values()):
        return ["check failed: a report is missing"]
    mid = cpu_medians(rows)
    spread = max(mid.values()) / min(mid.values())
    lines = ["medians " + ", ".join(f"{b} {x:.2f}" for b, x in mid.items()), f"three copies of one build: {100 * (spread - 1):.1f} % apart, " + ("within 5 %" if spread <= CPU_SAME else "NOT within 5 %")]
    return lines + [f"{b} against both: {100 * (mid[b] / mid['both'] - 1):+.1f} %, " + ("fast enough" if mid[b] <= CPU_MORE * mid["both"] else "TOO SLOW") for b in SETTINGS[1:]]


def describe_cpu(row):
    p95 = ", ".join(f"{b} {x['report']['frame_ms']['p95'] if 'report' in x else None} ms" for b, x in row["builds"].items())
    why = cpu_broken(row)
    return f"cpu {row['round']}: p95 {p95} ({row['seconds']} s)" + (" LEFT OUT: " + "; ".join(why) if why else "")


def judge_cpu(rows):
    """Returns (lines, the builds that draw fast enough on the CPU)."""
    rows = [r for r in rows if r["stage"] == CPU]
    lines, good = [describe_cpu(r) for r in rows], {r["round"]: r for r in rows if not cpu_broken(r)}
    if len(good) < CPU_ROUNDS:
        return lines + [f"NOT SHOWN: {len(good)} valid timing rounds, not {CPU_ROUNDS}"], []
    mid = cpu_medians(good.values())
    fast = [b for b in SETTINGS[1:] if mid[b] <= CPU_MORE * mid["both"]]
    for b in SETTINGS[1:]:
        lines.append(f"{b}: CPU frame p95 {mid[b]:.2f} ms against {mid['both']:.2f} ({100 * (mid[b] / mid['both'] - 1):+.1f} %): " + ("fast enough" if b in fast else "TOO SLOW"))
    return lines, fast


def run(a):
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    if a.stage in (CPU, CPU_CHECK):
        return (run_cpu if a.stage == CPU else run_check)(a, out)
    log = out / "launches.jsonl"
    folder = Path(a.shader_cache or Path(os.environ.get("LOCALAPPDATA", "")) / "NVIDIA" / "GLCache")
    if not folder.is_dir():
        sys.exit(f"no shader cache folder {folder}: cold and warm could not be told apart")
    programs = named(a.builds)
    fixed = {"builds": BUILDS, "profiles": PROFILES, "settings": SETTINGS, REPEAT: SETTINGS}
    arms = fixed.get(a.stage) or CONTROLS + (a.arms.split(",") if a.arms else CANDIDATES if a.stage == "screen" else [])
    end, longest = time.monotonic() + a.minutes * 60, 30.0
    # A copy may still be open in the virus scanner when the folder goes.
    with tempfile.TemporaryDirectory(prefix="first-launch-", ignore_cleanup_errors=True) as tmp:
        n = 0
        if a.stage == REPEAT:
            note_gpu(out)
        while todo := pending_rounds(load(out), arms) if a.stage == REPEAT else pending(load(out), a.stage, arms):
            rnd, arm, *attempt = todo[0]
            left = end - time.monotonic()
            if not fits(todo, longest, left) if a.stage == REPEAT else longest * 1.3 > left:
                if a.stage == REPEAT:
                    note_gpu(out)
                print(f"time is up: {len(todo)} pairs left, run the same command in the next hold")
                return
            t0 = time.monotonic()
            src = Path(programs[arm] if programs else a.demo if arm == "demo" else a.example)
            exe = Path(tmp) / f"fl-{uuid.uuid4().hex[:12]}{src.suffix}"
            shutil.copy2(src, exe)
            rows = []
            for state in ["cold"] if arm == "probe" else ["cold", "warm"]:
                shots = a.stage == "screen" and state == "warm" and arm != "demo"
                shots = shots and (rnd == 0 or (rnd == 1 and arm == "stock"))
                name = f"{arm}-{rnd}.frames"
                row = launch(exe, arm, Path(tmp), folder, out / name if shots else None, min(90.0, end + (0 if a.stage == REPEAT else GRACE) - time.monotonic()), a.stage == REPEAT)
                row |= {"stage": a.stage, "round": rnd, "arm": arm, "state": state}
                if attempt:
                    row["attempt"] = attempt[0]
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
    if a.stage == REPEAT:
        note_gpu(out)
    if a.stage == "screen":
        frames(out, a.example)
    if a.examples:
        build_frames(out, named(a.examples), "both" if a.stage == "settings" else "base")
    print("stage complete")


def note_gpu(out):
    with (out / "gpu.jsonl").open("a", encoding="utf-8") as f:
        f.write(json.dumps({"at": time.time(), "percent": gpu_load()}) + "\n")


def named(text):
    """{"base": "A.exe"} from "base=A.exe,..."."""
    return dict(x.split("=", 1) for x in text.split(",")) if text else {}


def build_frames(out, examples, control):
    """The frames each build's own example draws, against the control's."""
    examples = {n: str(Path(p).resolve()) for n, p in examples.items()}
    for name, exe in examples.items():
        subprocess.run([exe, "suite", "stock", str(out / f"{name}-report.json"), str(out / f"{name}-0.frames")], capture_output=True, timeout=120)
    frames(out, examples[control], control)


def frames(out, example, control="stock"):
    """Every arm's frames against the control's, by the example's own compare."""
    base = out / f"{control}-0.frames"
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


def windows_peak(row):
    """The highest working set of the whole process, counted by Windows. The
    demo reports no reading before its suite, and no sample can miss this."""
    return row.get("system_peak_mb") or float("inf")


def quartile_range(values):
    q = statistics.quantiles(values, n=4, method="inclusive")
    return q[2] - q[0]


def good_launches(rows, stage, arms):
    """(lines on what is left out, {(arm, state): launches}, reasons not to decide)"""
    lines, good = [], {}
    for r in (r for r in rows if r["stage"] == stage):
        if valid(r):
            good.setdefault((r["arm"], r["state"]), []).append(r)
        else:
            lines.append("left out: " + describe(r))
    why = [f"{b} has {len(good.get((b, s), []))} good {s} launches, not {BUILD_ROUNDS}" for b in arms for s in ("cold", "warm") if len(good.get((b, s), [])) < BUILD_ROUNDS]
    return lines, good, why


def worse(good, shots, b, control):
    """What is worse in build b than in the control, apart from the peak."""
    no = []
    for state in ("cold", "warm"):
        g, base = good[b, state], good[control, state]
        for c in sorted({c for r in g for c in failed(r)}):
            share = [sum(c in failed(r) for r in x) / len(x) for x in (g, base)]
            if share[0] > share[1]:
                no.append(f"{state}: fails {c} in {share[0]:.0%} of launches, {control} in {share[1]:.0%}")
        p95 = [statistics.median(r["report"]["frame_ms"]["p95"] for r in x) for x in (g, base)]
        if p95[0] > max(p95[1] * FRAME_MORE[0], p95[1] + FRAME_MORE[1]):
            no.append(f"{state}: frame p95 {p95[0]:.2f} ms against {p95[1]:.2f}")
    look = shots.get(f"{b}-0")
    if not isinstance(look, list) or not look:
        no.append("no frames compared")
    elif max(f["largest"] for f in look) > 0:
        no.append("frames are not identical")
    return no


def keep(good, shots, change, control):
    """(what speaks against the change, the line that says so)"""
    a, b = ([windows_peak(r) for r in good[x, "cold"]] for x in (control, change))
    saved, spread = statistics.median(a) - statistics.median(b), max(SAME, quartile_range(a), quartile_range(b))
    no = worse(good, shots, change, control)
    if saved <= spread:
        no.insert(0, f"not beyond the spread of {spread:.2f} MB")
    return no, f"{change}: {'KEEP' if not no else 'DROP'}, saves {saved:.2f} MB cold (median)" + "".join("\n    " + x for x in no)


def solved(good, shots, build, control):
    """The same for "the problem is solved" with this build."""
    no = worse(good, shots, build, control)
    for state in ("cold", "warm"):
        g = good[build, state]
        no += [f"{state}: fails {c}" for c in sorted({c for r in g for c in failed(r)})]
        if (top := max(max(windows_peak(r), peak(r)) for r in g)) > LIMIT:
            no.append(f"{state}: peak up to {top:.2f} MB, over {LIMIT:.0f}")
    return no, f"build {build}: {'NOT SOLVED' if no else 'SOLVED'}" + "".join("\n    " + x for x in no)


def judge_builds(rows, shots):
    """The rule for the four builds. Returns (lines, {change: kept}, solved)."""
    lines, good, why = good_launches(rows, "builds", BUILDS)
    if not why:
        cold = good["base", "cold"]
        fails = sum("peak_rss" in failed(r) for r in cold)
        if fails * CONFIRM_ROUNDS < MIN_FAILS * len(cold):
            why.append(f"base failed peak_rss in only {fails} of {len(cold)} cold launches")
    if why:
        return lines + ["NO DECISION: " + "; ".join(why)], {}, False
    kept = {}
    for change in ("fonts", "exe"):
        no, line = keep(good, shots, change, "base")
        kept[change] = not no
        lines.append(line)
    build = "both" if all(kept.values()) else next((c for c in kept if kept[c]), None)
    if not build:
        return lines + ["NOT SOLVED: no change is kept"], kept, False
    no, line = solved(good, shots, build, "base")
    return lines + [line], kept, not no


def judge_repeat(rows, shots, gpu):
    """The same rule for the stage "repeat", over whole rounds that no other
    program disturbed. `gpu` is its load in percent, before and after."""
    lines, count = [], []
    for r, tries in sorted(attempts(rows).items()):
        for n, launches in sorted(tries.items()):
            if why := broken(launches):
                lines.append(f"round {r}, attempt {n + 1} left out: " + "; ".join(why))
            else:
                count += launches
    whole = {r["round"] for r in count if r["arm"] == "lto"} & {r["round"] for r in count if r["arm"] == "both"} & {r["round"] for r in count if r["arm"] == "small"}
    if len(whole) < BUILD_ROUNDS:
        return lines + [f"NOT SHOWN: {len(whole)} undisturbed rounds, not {BUILD_ROUNDS}; no setting is adopted"], None
    if len(gpu) < 2 or any(g is None or g > GPU_IDLE for g in gpu):
        return lines + [f"NOT SHOWN: the GPU was at {gpu} percent before and after, not at {GPU_IDLE} or less; no setting is adopted"], None
    timing, fast = judge_cpu(rows)
    more, adopted = judge_settings(count, shots, REPEAT, fast)
    return lines + timing + more, adopted


def judge_settings(rows, shots, stage="settings", fast=tuple(SETTINGS)):
    """The rule for the build settings. Returns (lines, the one adopted or None).
    `fast`: those that the stage "cpu" lets through."""
    lines, good, why = good_launches(rows, stage, SETTINGS)
    if not why:
        cold = [windows_peak(r) for r in good["both", "cold"]]
        over = sum(p > LIMIT for p in cold)
        if over * CONFIRM_ROUNDS < MIN_FAILS * len(cold):
            why.append(f"both went over {LIMIT:.0f} MB in only {over} of {len(cold)} cold launches")
        base = [windows_peak(r) for r in good.get(("base", "cold"), [])]
        if len(base) < len(BASE_AT) or any(abs(p - BASE_PEAK) > SAME for p in base):
            why.append(f"base peaked at {base}, not {len(BASE_AT)} times within {SAME:.0f} MB of {BASE_PEAK}")
    if why:
        end = "NOT SHOWN: " if stage == REPEAT else "NO DECISION: "
        return lines + [end + "; ".join(why)], None
    adopted = None
    for b in SETTINGS[1:]:
        no, line = keep(good, shots, b, "both")
        lines.append(line)
        by_round = [{r["round"]: windows_peak(r) for r in good[x, "cold"]} for x in ("both", b)]
        saved = [by_round[0][r] - by_round[1][r] for r in sorted(by_round[0])]
        lines.append("    saved in each round: " + ", ".join(f"{x:.2f}" for x in saved))
        if min(saved) <= SAME:
            no.append("round")
            lines.append(f"    not more than {SAME:.0f} MB in every round")
        more, line = solved(good, shots, b, "both")
        lines.append(line)
        if not no + more and b not in fast:
            lines.append(f"    {b} passes on memory, but not on its speed on the CPU")
        elif not no + more and not adopted:
            adopted = b
    return lines + [f"adopt {adopted}, if CI's suites pass with it" if adopted else "NOTHING ADOPTED: the null case"], adopted


def show(out):
    rows = load(out)
    for r in rows:
        print(describe_cpu(r) if r["stage"] in (CPU, CPU_CHECK) else describe(r))
    print()
    for stage in ("screen", "confirm", "builds", "profiles", "settings", REPEAT):
        got = {}
        for r in rows:
            whole = stage != REPEAT or not broken(attempts(rows)[r["round"]][r["attempt"]]) if r["stage"] == stage else False
            if whole and r["arm"] != "probe" and valid(r):
                got.setdefault((r["arm"], r["state"]), []).append((peak(r), windows_peak(r)))
        for (arm, state), both in got.items():
            text = ["{:.2f} / {:.2f} / {:.2f}".format(min(p), statistics.median(p), max(p)) for p in zip(*both)]
            print(f"{stage} {arm} {state}: {len(both)} launches, peak {text[0]} MB, by Windows {text[1]} (lowest / median / highest)")


def decide(out):
    f = Path(out) / "frames.json"
    rows, shots = load(out), json.loads(f.read_text(encoding="utf-8")) if f.exists() else {}
    stages = {r["stage"] for r in rows}
    if REPEAT in stages:
        log = Path(out) / "gpu.jsonl"
        gpu = [json.loads(x)["percent"] for x in log.read_text(encoding="utf-8").splitlines()] if log.exists() else []
        return print("\n".join(judge_repeat(rows, shots, gpu)[0]))
    lines = (judge_settings if "settings" in stages else judge_builds if "builds" in stages else judge)(rows, shots)[0]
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
    # The demo's check of Windows' own peak: its miss stops a candidate though
    # peak_rss passes, and it does not stand in for peak_rss in the control.
    def with_own(rows, mb):
        for r in rows:
            r["report"]["checks"].append({"check": "peak_rss_os", "pass": mb <= BUDGET, "measured": mb, "budget": BUDGET})
            r["report"]["pass"] &= mb <= BUDGET
        return rows

    assert verdict(controls + with_own(arm("x", 176), 182.0)) == "ADOPT"
    assert verdict(controls + with_own(arm("x", 176), 192.5)) == "HELPS, NOT ENOUGH"
    assert failed(with_own([row("demo", "cold", 0, 187.02)], 193.04)[0]) == ["peak_rss_os"]
    assert judge(with_own(arm("demo", 180), 193.0) + arm("stock", 180) + arm("default", 180) + arm("x", 150), same)[1] == {}
    # Launches that were not cold do not count.
    assert verdict(controls + arm("x", 176, files=0)) != "ADOPT"
    # No verdict at all when a control is off.
    assert judge(arm("demo", 180) + arm("stock", 180) + arm("default", 180) + arm("x", 150), same)[1] == {}
    assert judge(arm("demo", 195) + arm("stock", 195) + arm("default", 185) + arm("x", 176), same)[1] == {}
    # The four builds. 9 launches each, spread over 2.4 MB.
    def built(warm_fails=(), n=BUILD_ROUNDS, files=2, p95=5.0, **peaks):
        rows = []
        for b in BUILDS:
            for i in range(n if b == "both" else BUILD_ROUNDS):
                for state, mb in (("cold", peaks[b] + i * 0.3), ("warm", 130.0)):
                    r = row(b, state, i, mb - 6, p95=p95 if b == "fonts" else 5.0, files=(files if b == "both" else 2) if state == "cold" else 0)
                    r |= {"stage": "builds", "system_peak_mb": mb}
                    if state == "warm" and i == 0 and b in warm_fails:
                        r["report"]["checks"].append({"check": "growth", "pass": False})
                    rows.append(r)
        return rows

    look = {f"{b}-0": [{"largest": 0}] for b in BUILDS[1:]}
    good = {"base": 201, "fonts": 196.5, "exe": 192, "both": 186}

    def outcome(rows, shots=look):
        _, kept, solved = judge_builds(rows, shots)
        return "".join(c[0] for c in kept if kept[c]), solved

    assert outcome(built(**good)) == ("fe", True)
    assert outcome(built(**good | {"both": 186.7})) == ("fe", False)  # one launch at 189.1
    assert outcome(built(**good | {"fonts": 198.1})) == ("e", False)  # saves 2.9; exe alone is at 194.4
    assert outcome(built(**good | {"fonts": 198.1, "exe": 186})) == ("e", True)
    assert outcome(built(**good, p95=6.0))[0] == "e"
    assert outcome(built(("exe",), **good))[0] == "f"
    assert outcome(built(("exe", "base"), **good))[0] == "fe"  # no worse than base
    assert outcome(built(("both",), **good)) == ("fe", False)
    assert outcome(built(**good), look | {"exe-0": [{"largest": 1}]})[0] == "f"
    assert outcome(built(**good), look | {"both-0": "no such file"}) == ("fe", False)
    assert outcome(built(**good), {}) == ("", False)
    assert outcome(built(**good, n=8)) == outcome(built(**good, files=0)) == ("", False)
    assert "NO DECISION" in judge_builds(built(**good | {"base": 190}), look)[0][-1]
    unseen = built(**good)
    del next(r for r in unseen if r["arm"] == "both")["system_peak_mb"]
    assert outcome(unseen) == ("fe", False)
    assert len(set(schedule("builds", BUILDS))) == 4 * BUILD_ROUNDS

    # The build settings, by the same conditions.
    def set_up(n=BUILD_ROUNDS, bad=None, p95=5.0, both=191.0, small=181.0, lto=180.0, base=203.0, late=0.0):
        rows = []
        for b, mb in (("both", both), ("small", small), ("lto", lto), ("base", base)):
            for i in BASE_AT if b == "base" else range(n if b == "small" else BUILD_ROUNDS):
                for state, top in (("cold", mb + i * 0.2 - (late if i > 4 else 0)), ("warm", 126.0)):
                    r = row(b, state, i, top - 6, p95=p95 if b == "small" else 5.0)
                    r |= {"stage": "settings", "system_peak_mb": top}
                    if (b, state, i) == bad:
                        r["report"]["checks"].append({"check": "growth", "pass": False})
                    rows.append(r)
        return rows

    seen = {f"{b}-0": [{"largest": 0}] for b in SETTINGS[1:]}

    def settled(rows, shots=seen):
        return judge_settings(rows, shots)[1]

    assert settled(set_up()) == "small"  # the cheaper one, though lto is lower
    assert settled(set_up(small=187.5)) == "lto"  # small reaches 189.1
    assert settled(set_up(small=187.5, lto=187.6)) is None
    assert settled(set_up(both=190, small=187.2, lto=187.2)) is None  # saves 2.8
    assert settled(set_up(p95=6.0)) == settled(set_up(bad=("small", "warm", 3))) == "lto"
    assert settled(set_up(), seen | {"small-0": [{"largest": 1}]}) == "lto"
    assert settled(set_up(), {}) is settled(set_up(n=8)) is None
    one = set_up()  # one round without the saving, though under 189
    next(r for r in one if (r["arm"], r["state"], r["round"]) == ("small", "cold", 2))["system_peak_mb"] = 188.6
    assert settled(one) == "lto"
    for off in ({"both": 185}, {"base": 199}, {"base": 207}, {"late": 11.0}):  # the last: the machine changed halfway
        assert "NO DECISION" in judge_settings(set_up(**off), seen)[0][-1]
    assert settled([r for r in set_up() if r["arm"] != "base"]) is None
    assert settled([r | {"stage": "profiles"} for r in set_up()]) is None  # the record-only launches do not count
    plan = schedule("settings", SETTINGS)
    assert len(set(plan)) == len(plan) == 3 * BUILD_ROUNDS + 3
    assert plan[0] == (0, "base") and plan[-1] == (8, "base") and [r for r, b in plan] == sorted(r for r, b in plan)

    # The stage "repeat": the same rule over whole undisturbed rounds.
    calm = {"programs": [["svchost.exe", 0.9], ["a.exe", 0.4], ["b.exe", 0.4]], "all": 1.9, "windows": [["MsMpEng.exe", 3.0]], "jobs": [], "free_mb": 9000}
    again = [r | {"stage": REPEAT, "attempt": 0, "others": calm} for r in set_up()]

    def timed(small=5.0, lto=5.0, **more):
        p95 = {"both": 5.0, "small": small, "lto": lto}
        return [{"stage": CPU, "round": n, "arm": "", "state": "", "attempt": 0, "seconds": 30.0, "others": calm, "builds": {b: {"full_speed": True, "report": {"frame_ms": {"p95": x + n * 0.1}}} for b, x in p95.items()}} | more for n in range(CPU_ROUNDS)]

    memory = again
    again = memory + timed()
    assert judge_repeat(again, seen, [7, 5])[1] == "small" and pending_rounds(again, SETTINGS) == []
    assert judge_repeat(again, seen, [7, 21])[1] is judge_repeat(again, seen, [7])[1] is judge_repeat(again, seen, [7, None])[1] is None
    assert "NOT SHOWN" in judge_repeat(again, seen, [7, 21])[0][-1]
    assert "NOT SHOWN" in judge_repeat([r | {"system_peak_mb": 190.0} if r["arm"] == "base" else r for r in again], seen, [7, 5])[0][-1]
    whole = [(3, arm, 1) for r, arm in schedule(REPEAT, SETTINGS) if r == 3]
    for bad in ({"programs": [["a.exe", 0.51]]}, {"all": 2.1}, {"jobs": ["cargo.exe"]}, {"free_mb": 4000}, None):
        off = [r | {"others": bad and calm | bad} if (r["round"], r["arm"], r["state"]) == (3, "lto", "warm") else r for r in again]
        assert pending_rounds(off, SETTINGS) == whole and "NOT SHOWN" in judge_repeat(off, seen, [7, 5])[0][-1]
        redone = off + [r | {"attempt": 1} for r in again if r["round"] == 3]
        assert judge_repeat(redone, seen, [7, 5])[1] == "small" and pending_rounds(redone, SETTINGS) == []
        # Good launches of a round that is left out do not count beside the new ones.
        assert "NOT SHOWN" in judge_repeat([r for r in redone if r["attempt"] == 0 or r["arm"] != "both"], seen, [7, 5])[0][-1]
        assert pending_rounds(off + [r | {"attempt": n} for r in off if r["round"] == 3 for n in (1, 2)], SETTINGS) == []
    # The speed on the CPU: up to 10 % slower than "both" passes, more fails.
    def chosen(timing, launches=memory):
        return judge_repeat(launches + timing, seen, [7, 5])[1]

    slower = [r | {"stage": REPEAT, "attempt": 0, "others": calm} for r in set_up(small=187.5)]
    assert chosen(timed(small=5.5)) == "small" and chosen(timed(small=5.52)) == chosen(timed(small=6.5)) == "lto"
    assert chosen(timed(small=5.52, lto=5.52)) is chosen([]) is chosen(timed()[:2]) is None
    assert chosen(timed(lto=6.0), slower) is None and chosen(timed(), slower) == "lto"  # small fails on memory
    for bad in ({"others": calm | {"all": 2.1}}, {"cut": True}, {"others": None}):
        assert chosen(timed(**bad)) is None and cpu_pending(timed(**bad)) == [0, 1, 2]
        assert chosen(timed(**bad) + timed()) == "small" and cpu_pending(timed(**bad)[:1] + timed()) == []
    lost = timed()
    del lost[1]["builds"]["lto"]["report"]
    assert chosen(lost) is None and cpu_pending(lost) == [1]
    lost = timed()
    lost[2]["builds"]["small"]["full_speed"] = False
    assert cpu_pending(lost) == [2]
    assert cpu_pending(timed(small=50.0)) == []  # never again for what it measured
    # Trying the method: three copies at most 5 % apart, and a slowed one found.
    assert "within 5 %" in check_lines(timed(small=5.2))[1] and "NOT" not in check_lines(timed(small=5.2))[1]
    assert "NOT within" in check_lines(timed(small=5.4))[1] and "TOO SLOW" in check_lines(timed(small=6.0))[2]
    assert chosen([r | {"stage": CPU_CHECK} for r in timed()]) is None  # it never decides
    # No round starts that cannot end in time.
    todo = [(0, a, 0) for a in SETTINGS] + [(0, a, 1) for a in SETTINGS]
    assert fits(todo, 10.0, 41.1) and not fits(todo, 10.0, 40.9) and fits(todo[2:], 10.0, 19.1)
    # It never runs again for what it measured.
    high = [r | {"system_peak_mb": 230.0} if r["round"] == 3 else r for r in again]
    assert pending_rounds(high, SETTINGS) == [] and judge_repeat(high, seen, [7, 5])[1] is None
    # A round stops at a disturbance and goes to the end; one cut short goes on.
    some = [r for r in again if r["round"] == 1 and r["arm"] == "small"]
    assert pending_rounds(some, SETTINGS)[:2] == [(1, "both", 0), (1, "lto", 0)]
    stop = pending_rounds([r | {"others": calm | {"all": 3.0}} for r in some], SETTINGS)
    assert stop[0] == (0, "base", 0) and [x[2] for x in stop[-3:]] == [1, 1, 1] and len(stop) == 30
    assert is_job("Godot_v4.exe") and is_job("cl.exe") and not is_job("clock.exe")
    # Only the demo's own window is waited for, not winit's 0 x 0 one.
    for title in TITLES:
        assert is_demo_window(title, True, (1100, 720)), title
        assert not is_demo_window(title, True, (0, 0)), "a window without a size counted"
        assert not is_demo_window(title, True, (1100, 0)), "a window without a height counted"
        assert not is_demo_window(title, False, (1100, 720)), "a hidden window counted"
    assert not is_demo_window("", True, (0, 0)), "winit's event target counted as the window"
    assert not is_demo_window("", True, (1100, 720)), "a window that is not the demo's counted"
    assert not is_demo_window(TITLE, True, (0, 720)), "a window without a width counted"
    # The wait itself uses that filter: made-up windows in place of Windows' list.
    winit = {"class": "", "title": "", "visible": True, "style": "", "size": [0, 0]}
    own, real = winit | {"title": TITLE, "size": [1100, 720]}, globals()["windows_of"]
    for windows, seen in (([], False), ([winit], False), ([winit, own | {"visible": False}], False), ([winit, own], True)):
        globals()["windows_of"] = lambda pid: windows
        try:
            assert Watch(0, 0.0).visible() is seen, f"{windows}: {not seen}"
        finally:
            globals()["windows_of"] = real
    demo = Path(__file__).resolve().parent.parent / "demo" / "src"
    if demo.is_dir():  # not when the script was copied to the PC alone
        for name, text in (("shell.rs", f'const TITLE: &str = "{TITLE}"'), ("window.rs", f'const TITLE: &str = "{TITLE}"'), ("perf_window.rs", TITLES[1].replace(TITLE, "{TITLE}"))):
            assert text in (demo / name).read_text(encoding="utf-8"), f"{name} has another title"
    if os.name == "nt":
        assert windows_of(0) == [] and Watch(os.getpid(), 0.0).visible() is False
        # Real programs that go over each limit, and the same check without them.
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as t:
            assert "others" in launch(sys.executable, "stock", Path(t), t, None, 1.5, True)  # refuses the arguments
            job = Path(t) / "cargo.exe"
            shutil.copy2(Path(os.environ["SystemRoot"]) / "System32" / "ping.exe", job)
            spin = "import time\ne=time.time()+20\nwhile time.time()<e: pass"
            busy = [subprocess.Popen([sys.executable, "-I", "-c", spin]) for _ in range(3)]
            busy.append(subprocess.Popen([str(job), "-n", "20", "127.0.0.1"], stdout=subprocess.DEVNULL))
            try:
                w = Watch(0, time.perf_counter())
                w.start()
                time.sleep(2)
                found = w.result()["others"]
            finally:
                for p in busy:
                    p.kill()
                    p.wait()
            why = " / ".join(disturbed({"others": found}))
            assert "python" in why and "cores together" in why and "cargo.exe ran" in why, why
            assert "memory free" in " ".join(disturbed({"others": found | {"free_mb": found["free_mb"] % FREE_MB}}))
            w = Watch(0, time.perf_counter())
            w.start()
            time.sleep(0.5)
            mine = {k[0] for k in w.result() and w.last}
            assert not mine & {p.pid for p in busy}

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
    p.add_argument("--stage", choices=["screen", "confirm", "builds", "profiles", "settings", REPEAT, CPU, CPU_CHECK])
    p.add_argument("--arms", help="candidates, with commas")
    p.add_argument("--builds", help="for the stage builds: base=EXE,fonts=EXE,exe=EXE,both=EXE")
    p.add_argument("--examples", help="the first_launch example of each build, to compare their frames at the end")
    p.add_argument("--minutes", type=float, default=5.5)
    p.add_argument("--shader-cache", help="the driver's folder, if not the usual one")
    a = p.parse_args()
    if a.mode == "self-test":
        return self_test()
    if not a.out:
        p.error("name the folder for the results")
    if a.mode == "run":
        if names := {"builds": BUILDS, "profiles": PROFILES, "settings": ["base", *SETTINGS], REPEAT: ["base", *SETTINGS], CPU: SETTINGS, CPU_CHECK: SETTINGS}.get(a.stage):
            if set(named(a.builds)) != set(names):
                p.error(f"the stage {a.stage} needs --builds with " + ", ".join(names))
        elif not (a.demo and a.example and a.stage) or (a.stage == "confirm" and not a.arms):
            p.error("run needs --demo, --example and --stage, and --arms to confirm")
        return run(a)
    return show(a.out) if a.mode == "show" else decide(a.out)


if __name__ == "__main__":
    main()
