#!/usr/bin/env python3
"""Prove a compiled bundle (packaging/bundle.py) in clean projects.

    bundle-consumer.py BUNDLE_DIR WORK_DIR [--wrong-toolchain CHANNEL] [--window build|run]

Unpacks the bundle for this machine into WORK_DIR, which must be outside the
repository, and builds the projects of packaging/consumers there: `two-libraries`,
a program and two libraries that share the SDK's types and one font book, `rust`,
the project that also proves the .crate files, and `probes`, which runs the
probes of sdk/tests (text, counters, caret, sliding page, recording, tiles, output).
Cargo works offline with an empty home, so nothing but the bundle can supply the
SDK. The two libraries are built again with fat link-time optimization, and each
program is checked to need only shared libraries of the system.

With --window, on Windows and Linux, the project `window` is built too: the two
libraries draw to a window, and the probes run on OpenGL. `run` also runs both,
which needs a display and an OpenGL driver. This project alone takes crates from
the registry, as its lock file names them, and needs CMake and a C compiler.

With --wrong-toolchain, the same project must be refused by that toolchain, with
the bundle's own message.

CI runs this without a checkout: it needs only this file, identity.py and
consumers/ beside it, and ../sdk/tests. Runs on Windows, macOS and Linux with
Python 3.9 or later. The compiler is the one `cargo` runs, so set
RUSTUP_TOOLCHAIN to choose.
"""

import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tarfile

here = pathlib.Path(__file__).resolve().parent
args = sys.argv[1:]
options = {}
while len(args) >= 4 and args[-2] in ("--wrong-toolchain", "--window"):
    value = args.pop()
    options[args.pop()] = value
wrong, window = options.get("--wrong-toolchain"), options.get("--window")
if len(args) != 2 or window not in (None, "build", "run"):
    sys.exit(__doc__)
bundles, work = (pathlib.Path(a).resolve() for a in args)
if here.parent in work.parents or work == here.parent:
    sys.exit(f"error: {work} is inside this repository, so it proves nothing")
subprocess.run([sys.executable, "-I", str(here / "identity.py"), "check", str(bundles)], check=True)
host = re.search(r"^host: (.+)$", subprocess.run(["rustc", "-vV"], check=True, stdout=subprocess.PIPE,
                                                encoding="utf-8").stdout, re.M).group(1)

shutil.rmtree(work, ignore_errors=True)
work.mkdir(parents=True)
archives = list(bundles.glob(f"*-{host}.tar.gz"))
if len(archives) != 1:
    sys.exit(f"error: expected one bundle for {host} in {bundles}, found {len(archives)}")
with tarfile.open(archives[0]) as tar:
    names = {pathlib.PurePosixPath(m.name) for m in tar.getmembers()}
    if any(n.is_absolute() or ".." in n.parts for n in names) or not all(m.isfile() for m in tar.getmembers()):
        sys.exit("error: the bundle has an unexpected entry")
    tar.extractall(work, **({"filter": "data"} if hasattr(tarfile, "data_filter") else {}))
[top] = {n.parts[0] for n in names}
sdk = (work / top).rename(work / "stavro-graphics-sdk")
facts = (sdk / "lib" / host / "bundle.txt").read_text(encoding="utf-8")
gl = "\nfeatures=gl\n" in facts
built_by = re.search(r"^rustc=(.+)$", facts, re.M).group(1)
if window and not gl:
    sys.exit("error: this bundle has no `gl`, which the project `window` needs")
for project in ("two-libraries", "rust", *(["window"] if window else [])):
    shutil.copytree(here / "consumers" / project, work / project)
# The probes are the repository's own files, unchanged.
shutil.copytree(here / "consumers" / "probes", work / "probes")
shutil.copytree(here.parent / "sdk" / "tests", work / "probes" / "tests")
# `rust` names a version, as it would with a registry.
(work / "rust" / ".cargo").mkdir()
(work / "rust" / ".cargo" / "config.toml").write_text(
    f"[patch.crates-io]\nstavro-graphics-sdk = {{ path = {json.dumps(sdk.as_posix())} }}\n", encoding="utf-8")


def cargo(project, *command, mode="--offline", **env):
    """Run Cargo, offline unless told otherwise, with a home that has no crates in it."""
    print(f"{project}: cargo {' '.join(command)}", flush=True)
    clean = {k: v for k, v in os.environ.items() if not k.startswith("CARGO_") and k != "RUSTFLAGS"}
    clean.update(CARGO_HOME=str(work / "cargo-home"), CARGO_TARGET_DIR=str(work / "target" / project), **env)
    return subprocess.run(["cargo", *command, mode], cwd=work / project, env=clean,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", errors="replace")


def built(project, *command, **options):
    done = cargo(project, *command, **options)
    if done.returncode:
        sys.exit(f"error: cargo failed:\n{done.stdout}")
    return done.stdout


def shared_libraries(program):
    """What the program loads, as (name, path or None) pairs."""
    def out(*command):
        return subprocess.run(command, check=True, stdout=subprocess.PIPE, encoding="utf-8", errors="replace").stdout
    if sys.platform == "win32":
        vswhere = r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe"
        dumpbin = out(vswhere, "-latest", "-products", "*", "-find", r"VC\Tools\MSVC\**\Hostx64\x64\dumpbin.exe")
        names = re.findall(r"^\s+(\S+\.dll)\s*$", out(dumpbin.splitlines()[-1], "/nologo", "/dependents", str(program)),
                           re.M | re.I)
        system = pathlib.Path(os.environ["SystemRoot"]) / "System32"
        # api-ms-win-* are names that Windows resolves itself.
        return [(n, system / n if (system / n).is_file() or n.lower().startswith("api-ms-win-") else None)
                for n in names]
    if sys.platform == "darwin":
        paths = re.findall(r"^\t(\S+) \(", out("otool", "-L", str(program)), re.M)
        return [(p, p if p.startswith(("/usr/lib/", "/System/")) else None) for p in paths]
    found = []
    for line in out("ldd", str(program)).splitlines():
        name, _, path = line.strip().partition(" => ")
        path = (path or name).split(" (")[0].strip()
        system = path.startswith(("/lib/", "/lib64/", "/usr/lib/", "linux-vdso"))
        found.append((name.split(" (")[0], path if system else None))
    return found


def check_static(program):
    libraries = shared_libraries(program)
    names = [pathlib.PurePath(n).name for n, _ in libraries]
    if not any(n.lower().startswith(("libc.so", "libsystem", "kernel32")) for n in names):
        sys.exit(f"error: the C library is not among the libraries of {program.name}, so the list is wrong: {names}")
    bad = [n for n, path in libraries if path is None or re.search("stavro|skia", n, re.I)]
    if bad:
        sys.exit(f"error: {program.name} needs shared libraries that are not the system's: {bad}")
    print(f"  only system libraries: {', '.join(names)}")


def run(project, name, profile, *arguments):
    program = work / "target" / project / profile / (name + (".exe" if sys.platform == "win32" else ""))
    print("  " + subprocess.run([str(program), *arguments], check=True, stdout=subprocess.PIPE,
                                encoding="utf-8").stdout.strip().replace("\n", "\n  "))
    check_static(program)


print(f"{archives[0].name}: {archives[0].stat().st_size / 1e6:.1f} MB, for {built_by}")
if wrong:
    done = cargo("two-libraries", "build", RUSTUP_TOOLCHAIN=wrong)
    said = [l for l in done.stdout.splitlines() if "was built by" in l]
    if done.returncode == 0 or not said or built_by not in said[0] or "E0514" in done.stdout:
        sys.exit(f"error: {wrong} was not refused with the bundle's message:\n{done.stdout}")
    print(f"  refused: {said[0].strip()}")
    shutil.rmtree(work / "target")

built("two-libraries", "build")
pdf = work / "badge.pdf"
run("two-libraries", "app", "debug", str(pdf))
if not pdf.read_bytes().startswith(b"%PDF-"):
    sys.exit("error: the program wrote no PDF")
# The bitcode in the bundle.
built("two-libraries", "build", "--release", CARGO_PROFILE_RELEASE_LTO="fat")
run("two-libraries", "app", "release", str(pdf))
built("rust", "build", *(["--features", "gl"] if gl else []))
run("rust", "stavro-graphics-consumer", "debug")
if not gl:
    done = cargo("rust", "build", "--features", "gl")
    if done.returncode == 0 or "without the feature `gl`" not in done.stdout:
        sys.exit(f"error: the missing feature was not refused:\n{done.stdout}")
    print("  the feature gl is refused")
# Each probe holds its own controls, which must fail inside it.
said = built("probes", "test")
probes = re.findall(r"^name = \"(\w+)\"$", (work / "probes" / "Cargo.toml").read_text(encoding="utf-8"), re.M)
ran = dict(re.findall(r"Running \S+ \(\S*[/\\](\w+)-\w+(?:\.exe)?\)\n+running (\d+) tests?\n", said))
passed = re.findall(r"^test result: ok\. (\d+) passed; 0 failed; 0 ignored;", said, re.M)
if sorted(ran) != sorted(probes) or list(ran.values()) != passed or "0" in passed:
    sys.exit(f"error: expected the probes {probes} to run whole:\n{said}")
print("  passed: " + ", ".join(f"{k} {v}" for k, v in ran.items()))
if window:
    # Last, because it fills Cargo's home. Release: the probes compare many frames.
    built("window", "build", "--release", mode="--locked")
    for name, *arguments in (["show", "--once"], ["gpu-probes"]):
        if window == "run":
            run("window", name, "release", *arguments)
        else:
            print(f"  built, not run: {name}")
