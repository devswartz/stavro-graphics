#!/usr/bin/env python3
"""Fail if the experimental companion or its adapter gets into the SDK.

    check-sdk.py [--self-test]

The SDK is stavro-graphics-sdk with the two crates it is made of,
stavro-graphics and stavro-graphics-skia. This looks at

- the shipped files in dist/packages (crates.sh and docs.sh write them): the
  three .crate files and nothing else, each with only the files of its own
  crate and with no other crate of this repository in its manifest or its lock
  file, and an API reference of the three crates alone;
- the workspace: only those three crates can be published, and no other crate of
  this repository is in their dependency tree, with every feature, every
  target and normal, build and dev-dependencies included.

--self-test puts the companion back in a copy, in each way it could return,
and fails unless each one is reported for that reason. Needs Cargo and Python
3.11 or later.
"""

import io
import json
import pathlib
import re
import shutil
import subprocess
import sys
import tarfile
import tomllib

SDK = {"stavro-graphics": "", "stavro-graphics-skia": "skia/",
       "stavro-graphics-sdk": "sdk/"}
GENERATED = {"Cargo.toml", "Cargo.toml.orig", "Cargo.lock", ".cargo_vcs_info.json"}
repo = pathlib.Path(__file__).resolve().parent.parent


def git_files():
    out = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
                         cwd=repo, check=True, stdout=subprocess.PIPE, encoding="utf-8").stdout
    return [f for f in out.split("\0") if f and (repo / f).is_file()]


def metadata(root):
    done = subprocess.run(["cargo", "metadata", "--format-version=1", "--all-features"],
                          cwd=root, capture_output=True, encoding="utf-8")
    if done.returncode:
        raise RuntimeError(done.stderr)
    return json.loads(done.stdout)


def tree_problems(root):
    """What is wrong with the workspace in `root`."""
    data = metadata(root)
    names = {p["id"]: p["name"] for p in data["packages"]}
    ours = {i: names[i] for i in data["workspace_members"]}
    problems = [f"{name} can be published, but is not in the SDK" for name in
                sorted(p["name"] for p in data["packages"]
                       if p["id"] in ours and p["publish"] != [] and p["name"] not in SDK)]
    problems += [f"{name} is not in the workspace" for name in sorted(set(SDK) - set(ours.values()))]
    # Without --filter-platform this graph has every target, and for the
    # crates of the workspace every kind of dependency.
    edges = {n["id"]: [d["pkg"] for d in n["deps"]] for n in data["resolve"]["nodes"]}
    for start in sorted(i for i in ours if ours[i] in SDK):
        came, todo = {start: None}, [start]
        while todo:
            at = todo.pop()
            for to in edges[at]:
                if to not in came:
                    came[to] = at
                    todo.append(to)
        for found in sorted(set(came) & set(ours), key=ours.get):
            if ours[found] not in SDK:
                path, at = [], found
                while at:
                    path.append(names[at])
                    at = came[at]
                problems.append(f"{ours[start]} depends on {ours[found]}: {' -> '.join(reversed(path))}")
    return problems


def dependencies(manifest):
    """The package names in every dependency table of a manifest."""
    for table in [manifest, *manifest.get("target", {}).values()]:
        for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
            for key, value in table.get(kind, {}).items():
                yield value.get("package", key) if isinstance(value, dict) else key


def crate_problems(file, name, version, sources):
    """What is wrong with one .crate file."""
    problems = []
    with tarfile.open(file) as tar:
        files = {m.name: tar.extractfile(m).read() for m in tar.getmembers() if m.isfile()}
    top = f"{name}-{version}/"
    for path in sorted(files):
        inner = path.removeprefix(top)
        if inner == path or (inner not in GENERATED and SDK[name] + inner not in sources[name]):
            problems.append(f"{file.name} contains {path}, which is not a file of {name}")
    # Its dependencies, and the packages its tests would lock.
    listed = set(dependencies(tomllib.loads(files[top + "Cargo.toml"].decode())))
    locked = {p["name"] for p in tomllib.loads(files[top + "Cargo.lock"].decode())["package"]}
    for where, found in (("manifest", listed), ("lock file", locked)):
        for other in sorted(n for n in found if n.startswith("stavro-") and n not in SDK):
            problems.append(f"the {where} of {file.name} names {other}")
    return problems


def dist_problems(dist, version, sources):
    """What is wrong with the shipped files."""
    want = {f"{name}-{version}.crate": name for name in SDK}
    have = {f.name: f for f in sorted((dist / "crates").glob("*.crate"))}
    problems = [f"{f} is missing" for f in sorted(set(want) - set(have))]
    problems += [f"{f} is not in the SDK" for f in sorted(set(have) - set(want))]
    sums = (dist / "crates/SHA256SUMS").read_text(encoding="utf-8")
    listed = {line.split("  ", 1)[1] for line in sums.splitlines()}
    wanted = {f for w in want for f in (w, w + ".identity.json")}
    problems += [f"SHA256SUMS lists {f}" for f in sorted(listed - wanted)]
    for file in sorted(set(want) & set(have)):
        problems += crate_problems(have[file], want[file], version, sources)
    top = f"stavro-graphics-docs-{version}"
    with tarfile.open(dist / "docs" / f"{top}.tar.gz") as tar:
        crates = {n.split("/")[1] for n in tar.getnames() if n.startswith(f"{top}/stavro_")}
    if crates != {name.replace("-", "_") for name in SDK}:
        problems.append(f"the API reference has the crates {', '.join(sorted(crates))}")
    return problems


def crate_files(files):
    """The files of the repository that belong to each SDK crate."""
    others = tuple(f.removesuffix("Cargo.toml") for f in files if f.endswith("/Cargo.toml"))
    return {name: {f for f in files if f.startswith(root)
                   and not any(f.startswith(o) for o in others if o != root)}
            for name, root in SDK.items()}


def edit_crate(file, edit):
    """Rewrite a .crate file; `edit` changes its {path: bytes}."""
    with tarfile.open(file) as tar:
        files = {m.name: tar.extractfile(m).read() for m in tar.getmembers() if m.isfile()}
    edit(files)
    with tarfile.open(file, "w:gz") as tar:
        for name, data in files.items():
            info = tarfile.TarInfo(name)
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))


def tree_controls(files):
    """Put the dependency back in a copy of the workspace, in each way."""
    copy = repo / "target/sdk-control"

    def fresh(*unlinked):
        shutil.rmtree(copy, ignore_errors=True)
        for f in files:
            if not f.startswith("proofs/"):
                (copy / f).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy(repo / f, copy / f)
        # The companion depends on the SDK, and Cargo refuses a cycle of
        # normal dependencies by itself. Without its own dependencies it can
        # be put back in those forms too.
        for name in unlinked:
            manifest = copy / name / "Cargo.toml"
            text = manifest.read_text(encoding="utf-8")
            text = re.sub(r"^\[(dev-)?dependencies\]\n(?:(?!\[).*\n?)*", "", text, flags=re.M)
            manifest.write_text(text, encoding="utf-8")

    def add(manifest, table, line):
        """Add `line` to `table`, which may exist already."""
        path = copy / manifest
        text = path.read_text(encoding="utf-8")
        if f"\n[{table}]\n" in text:
            text = text.replace(f"\n[{table}]\n", f"\n[{table}]\n{line}\n", 1)
        else:
            text += f"\n[{table}]\n{line}\n"
        path.write_text(text, encoding="utf-8")

    fresh()
    if tree_problems(copy):
        sys.exit("error: the unchanged copy of the workspace is reported")

    app = 'stavro-application = { path = "%sapplication" }'
    host = 'renamed = { package = "stavro-graphics-host", path = "../host" }'
    both = ("application", "host")
    core_app, skia_app = "stavro-graphics -> stavro-application", "stavro-graphics-skia -> stavro-application"
    cases = [
        ("a dev-dependency of the core", (), "Cargo.toml", "dev-dependencies", app % "", core_app),
        ("a dev-dependency of the renderer, under another name", (), "skia/Cargo.toml",
         "dev-dependencies", host, "stavro-graphics-skia -> stavro-graphics-host"),
        ("a dev-dependency for Windows only", (), "skia/Cargo.toml",
         "target.'cfg(windows)'.dev-dependencies", app % "../", skia_app),
        ("a normal dependency", both, "skia/Cargo.toml", "dependencies", app % "../", skia_app),
        ("an optional dependency behind a feature", both, "skia/Cargo.toml", "dependencies",
         'stavro-application = { path = "../application", optional = true }', skia_app),
        ("a build dependency", both, "Cargo.toml", "build-dependencies", app % "", core_app),
    ]
    for what, unlinked, manifest, table, line, expected in cases:
        fresh(*unlinked)
        add(manifest, table, line)
        found = tree_problems(copy)
        if not any(expected in p for p in found):
            sys.exit(f"error: {what} went unnoticed: {found}")
        print(f"noticed: {what}")

    fresh()
    add("skia/Cargo.toml", "dependencies", app % "../")
    try:
        tree_problems(copy)
    except RuntimeError as error:
        if "cyclic package dependency" not in str(error):
            raise
        print("refused by Cargo: a normal dependency on the companion as it is")
    else:
        sys.exit("error: Cargo accepts a cycle through the companion")

    fresh()
    path = copy / "application/Cargo.toml"
    path.write_text(path.read_text(encoding="utf-8").replace("publish = false\n", ""), encoding="utf-8")
    if "stavro-application can be published, but is not in the SDK" not in tree_problems(copy):
        sys.exit("error: a companion that can be published went unnoticed")
    print("noticed: a companion that can be published")
    shutil.rmtree(copy)


def dist_controls(dist, version, sources):
    """Put the companion back in a copy of the shipped files, in each way."""
    copy = repo / "target/sdk-control"
    skia = f"stavro-graphics-skia-{version}"
    crate = copy / "crates" / f"{skia}.crate"

    def extra():
        shutil.copy(crate, copy / "crates" / f"stavro-application-{version}.crate")

    def line(name, text):
        return lambda: edit_crate(crate, lambda f: f.update({f"{skia}/{name}": f[f"{skia}/{name}"] + text}))

    def source():
        edit_crate(crate, lambda f: f.update({f"{skia}/application/src/lib.rs": b""}))

    def summed():
        with open(copy / "crates/SHA256SUMS", "a", encoding="utf-8") as f:
            f.write(f"{'0' * 64}  stavro-graphics-host-{version}.crate\n")

    def documented():
        top = f"stavro-graphics-docs-{version}"
        edit_crate(copy / "docs" / f"{top}.tar.gz",
                   lambda f: f.update({f"{top}/stavro_application/index.html": b""}))

    dependency = b'\n[target."cfg(windows)".dev-dependencies.x]\nversion = "0.3"\npackage = "stavro-application"\n'
    locked = b'\n[[package]]\nname = "stavro-graphics-host"\nversion = "0.3.0"\n'
    cases = [
        ("a fourth .crate file", extra, f"stavro-application-{version}.crate is not in the SDK"),
        ("a dependency in a packaged manifest", line("Cargo.toml", dependency), "names stavro-application"),
        ("the adapter in a packaged lock file", line("Cargo.lock", locked), "names stavro-graphics-host"),
        ("a file of the companion in a crate", source, "application/src/lib.rs, which is not a file"),
        ("the adapter in SHA256SUMS", summed, "SHA256SUMS lists stavro-graphics-host"),
        ("the companion in the API reference", documented, "API reference has the crates stavro_application"),
    ]
    for what, change, expected in cases:
        shutil.rmtree(copy, ignore_errors=True)
        for part in ("crates", "docs"):
            shutil.copytree(dist / part, copy / part)
        change()
        found = dist_problems(copy, version, sources)
        if not any(expected in p for p in found):
            sys.exit(f"error: {what} went unnoticed: {found}")
        print(f"noticed: {what}")
    shutil.rmtree(copy)


if sys.argv[1:] not in ([], ["--self-test"]):
    sys.exit(__doc__)
files = git_files()
sources = crate_files(files)
manifest = tomllib.loads((repo / "Cargo.toml").read_text(encoding="utf-8"))
version = manifest["workspace"]["package"]["version"]
dist = repo / "dist/packages"

problems = tree_problems(repo) + dist_problems(dist, version, sources)
if problems:
    sys.exit("error: " + "\nerror: ".join(problems))
print(f"the SDK {version} is {', '.join(SDK)}: no other crate of this repository is in "
      "the shipped files or the dependency tree")
if sys.argv[1:]:
    tree_controls(files)
    dist_controls(dist, version, sources)
