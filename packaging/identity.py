#!/usr/bin/env python3
"""Write or check the identity of package artifacts.

    identity.py write DIR --version V [--tool "CMD ARGS"]... NAME=FILE...
    identity.py check DIR

`write` puts FILE.identity.json beside each FILE in DIR (package name and
version, SHA-256, git commit, build date and toolchain) and then SHA256SUMS
over the files and their identities. `check` recomputes all of it and fails on
any difference, a missing file or an artifact without an identity. Needs only
Python 3.9 or later; `sha256sum -c SHA256SUMS` works too.
"""

import argparse
import datetime
import hashlib
import json
import pathlib
import shlex
import shutil
import subprocess
import sys

SUFFIX = ".identity.json"
SUMS = "SHA256SUMS"


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def output(command):
    exe = shutil.which(command[0])
    if exe is None:
        sys.exit(f"error: {command[0]} is not on PATH")
    done = subprocess.run([exe, *command[1:]], capture_output=True, text=True, check=True)
    return done.stdout.strip()


def write(args):
    folder = pathlib.Path(args.dir)
    commit = output(["git", "rev-parse", "HEAD"])
    dirty = bool(output(["git", "status", "--porcelain"]))
    built = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    toolchain = {}
    for tool in args.tool:
        command = shlex.split(tool)
        # The first two lines carry the version of every tool used here
        # (xcodebuild prints its build number on the second).
        lines = output(command).splitlines()[: 2 if command[0] == "xcodebuild" else 1]
        toolchain[command[0]] = " ".join(line.strip() for line in lines)
    listed = []
    for item in args.artifacts:
        name, _, file = item.partition("=")
        path = folder / file
        if not file or not path.is_file():
            sys.exit(f"error: no artifact {path} for {item!r}")
        identity = {
            "name": name,
            "version": args.version,
            "file": file,
            "sha256": sha256(path),
            "bytes": path.stat().st_size,
            "commit": commit,
            "uncommittedChanges": dirty,
            "built": built,
            "toolchain": toolchain,
        }
        beside = folder / (file + SUFFIX)
        beside.write_text(json.dumps(identity, indent=2) + "\n", encoding="utf-8", newline="\n")
        listed += [path, beside]
    lines = [f"{sha256(p)}  {p.name}\n" for p in listed]
    (folder / SUMS).write_text("".join(lines), encoding="utf-8", newline="\n")
    print("".join(lines), end="")


def check(args):
    folder = pathlib.Path(args.dir)
    listed = {}
    for line in (folder / SUMS).read_text(encoding="utf-8").splitlines():
        digest, _, name = line.partition("  ")
        listed[name] = digest
    present = {p.name for p in folder.iterdir() if p.is_file()} - {SUMS}
    problems = [f"{n} is not in {SUMS}" for n in sorted(present - set(listed))]
    problems += [f"{n} is missing" for n in sorted(set(listed) - present)]
    for name in sorted(present & set(listed)):
        actual = sha256(folder / name)
        if actual != listed[name]:
            problems.append(f"{name}: SHA-256 is {actual}, {SUMS} says {listed[name]}")
        if name.endswith(SUFFIX):
            continue
        beside = folder / (name + SUFFIX)
        if not beside.is_file():
            problems.append(f"{name} has no identity file")
            continue
        identity = json.loads(beside.read_text(encoding="utf-8"))
        if (identity["file"], identity["sha256"]) != (name, actual):
            problems.append(f"{beside.name} describes another file")
    if not listed:
        problems.append(f"{SUMS} is empty")
    if problems:
        sys.exit("error: " + "\nerror: ".join(problems))
    print(f"{len(listed)} files match {SUMS}")


parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
modes = parser.add_subparsers(required=True)
w = modes.add_parser("write")
w.add_argument("dir")
w.add_argument("--version", required=True)
w.add_argument("--tool", action="append", default=[])
w.add_argument("artifacts", nargs="+", metavar="NAME=FILE")
w.set_defaults(run=write)
c = modes.add_parser("check")
c.add_argument("dir")
c.set_defaults(run=check)
args = parser.parse_args()
args.run(args)
