#!/usr/bin/env python3
"""Check packaging/consumers/rust/tests/host_paths.rs against the baseline.

    host-paths.py [baseline-rev]

That file names the public API of stavro-graphics-host, and rust-consumer.py
compiles it against the packaged adapter. Here the baseline itself answers
for it: the file has to compile against the baseline's host crate, and to name
every module, item, field, method and hand-written trait implementation that
rustdoc finds in it. As a negative control, each of them in turn is taken out
of the text and has to be missed.

Needs the baseline commit in the local history. Rustdoc's JSON is unstable, so
use the compiler version pinned in .github/workflows/packages.yml.
"""

import json
import os
import pathlib
import re
import shutil
import subprocess
import sys

repo = pathlib.Path(__file__).resolve().parent.parent
source = repo / "packaging/consumers/rust/tests/host_paths.rs"
if len(sys.argv) > 1:
    rev = sys.argv[1]
else:
    lines = (repo / "packaging/api-baseline").read_text().splitlines()
    rev = next(l.strip() for l in lines if l.strip() and not l.startswith("#"))

base = repo / "target/api-baseline"
shutil.rmtree(base, ignore_errors=True)
base.mkdir(parents=True)
archive = subprocess.run(["git", "archive", rev], cwd=repo, check=True, stdout=subprocess.PIPE).stdout
subprocess.run(["tar", "-x", "-C", str(base)], input=archive, check=True)
if not (base / "host/src/area.rs").exists():
    sys.exit(f"error: the host of baseline {rev} has no code of its own, so it answers for nothing")
shutil.copy(source, base / "host/tests/host_paths.rs")


def cargo(*args, **env):
    env = {**os.environ, "CARGO_TARGET_DIR": str(repo / "target"), **env}
    subprocess.run(["cargo", *args], cwd=base, env=env, check=True)


cargo("check", "--locked", "-p", "stavro-graphics-host", "--test", "host_paths")
doc = repo / "target/doc/stavro_graphics_host.json"
doc.unlink(missing_ok=True)
cargo("rustdoc", "--locked", "-p", "stavro-graphics-host", "--lib", "--", "-Zunstable-options",
      "--output-format=json", RUSTC_BOOTSTRAP="1")
crate = json.loads(doc.read_text())
index = crate["index"]


def item(id):
    return index[str(id)]


# What the source has to contain for each path: a name, or a field of a
# pattern such as `host::area::CacheUsage { entries, bytes }`.
paths, fields = [], []
# Hand-written implementations, as `is_deref_mut::<host::area::ViewMut<`.
impls = []


def walk(module, path):
    for id in item(module)["inner"]["module"]["items"]:
        it = item(id)
        kind, inner = next(iter(it["inner"].items()))
        if kind == "use":
            if inner["is_glob"]:
                sys.exit(f"error: a glob re-export in {path} is not understood")
            paths.append(f"{path}::{inner['name']}")
            continue
        here = f"{path}::{it['name']}"
        paths.append(here)
        if kind == "module":
            walk(id, here)
        elif kind == "struct":
            if "plain" not in inner["kind"]:
                sys.exit(f"error: {here} is not a struct with named fields")
            fields.extend((here, item(f)["name"]) for f in inner["kind"]["plain"]["fields"]
                          if item(f)["visibility"] == "public")
            for i in inner["impls"]:
                imp = item(i)["inner"]["impl"]
                if imp["trait"] is None:
                    paths.extend(f"{here}::{item(m)['name']}" for m in imp["items"]
                                 if item(m)["visibility"] == "public")
                elif not (imp["is_synthetic"] or imp["blanket_impl"]
                          or "automatically_derived" in item(i)["attrs"]):
                    trait = imp["trait"]["path"].rsplit("::", 1)[-1]
                    snake = re.sub(r"(?<!^)(?=[A-Z])", "_", trait).lower()
                    impls.append(f"is_{snake}::<{here}<")
        elif kind not in ("function", "constant"):
            sys.exit(f"error: {here} is a {kind}, which this check does not understand")


walk(crate["root"], "host")
text = re.sub(r"//.*", "", source.read_text())


def missing(text):
    lost = [p for p in paths if not re.search(rf"\b{p}\b", text)]
    for owner, field in fields:
        bodies = re.findall(rf"\b{owner} \{{([^}}]*)\}}", text)
        if not any(re.search(rf"\b{field}\b", b) for b in bodies):
            lost.append(f"{owner}.{field}")
    return lost + [i for i in impls if i not in text]


lost = missing(text)
if lost:
    sys.exit("error: host_paths.rs does not name " + ", ".join(lost))
for p in paths:
    if p not in missing(re.sub(rf"\b{p}\b", "gone", text)):
        sys.exit(f"error: the check does not notice that {p} is missing")
for owner, field in fields:
    cut = re.sub(rf"(\b{owner} \{{)([^}}]*)\}}",
                 lambda m: m[1] + re.sub(rf"\b{field}\b", "gone", m[2]) + "}", text)
    if f"{owner}.{field}" not in missing(cut):
        sys.exit(f"error: the check does not notice that {owner}.{field} is missing")
if not impls:
    sys.exit("error: no hand-written trait implementation found in the baseline")
for i in impls:
    if i not in missing(text.replace(i, "gone")):
        sys.exit(f"error: the check does not notice that {i} is missing")
print(f"host_paths.rs compiles against {rev} and names all its {len(paths)} paths, "
      f"{len(fields)} fields and {len(impls)} hand-written trait implementations; "
      "each one is missed when it is taken out")
