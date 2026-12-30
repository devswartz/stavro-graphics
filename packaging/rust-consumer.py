#!/usr/bin/env python3
"""Build and run packaging/consumers/rust from the packaged crates alone.

    rust-consumer.py CRATES_DIR WORK_DIR

CRATES_DIR holds the .crate files with their SHA256SUMS (packaging/crates.sh).
They are checked and unpacked into WORK_DIR, which must be outside this
repository, next to a copy of the consumer. Until the crates are on crates.io,
`[patch.crates-io]` stands in for the registry; the consumer itself names only
versions.

Then the consumer's tests/host_paths.rs is compiled: it names every public path
that stavro-graphics-host had in packaging/api-baseline (host-paths.py checks
that list), here against the packaged adapter. As a negative control, each
re-export in turn is taken out of the unpacked adapter, and that has to fail.

Runs on Windows, macOS and Linux with Python 3.9 or later and Cargo.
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
crates, work = (pathlib.Path(a).resolve() for a in sys.argv[1:3])
if here.parent in work.parents or work == here.parent:
    sys.exit(f"error: {work} is inside this repository, so it proves nothing")
subprocess.run([sys.executable, "-I", str(here / "identity.py"), "check", str(crates)], check=True)

shutil.rmtree(work, ignore_errors=True)
consumer = work / "consumer"
shutil.copytree(here / "consumers" / "rust", consumer)
packages = work / "packages"
packages.mkdir()

patch = ["[patch.crates-io]"]
for file in sorted(crates.glob("*.crate")):
    with tarfile.open(file) as tar:
        for member in tar.getmembers():
            path = pathlib.PurePosixPath(member.name)
            if not member.isfile() or path.is_absolute() or path.parts[0] != file.stem or ".." in path.parts:
                sys.exit(f"error: {file.name} has an unexpected entry {member.name}")
        safe = {"filter": "data"} if hasattr(tarfile, "data_filter") else {}
        tar.extractall(packages, **safe)
    name = file.stem.rsplit("-", 1)[0]
    patch.append(f"{name} = {{ path = {json.dumps((packages / file.stem).as_posix())} }}")
# The three library crates, and stavro-application because the host needs it.
if len(patch) != 5:
    sys.exit(f"error: expected four .crate files in {crates}, found {len(patch) - 1}")
(consumer / ".cargo").mkdir()
(consumer / ".cargo" / "config.toml").write_text("\n".join(patch) + "\n", encoding="utf-8")


def cargo(*args, check=True, **kwargs):
    env = dict(os.environ)
    # Nothing built for the workspace may leak in.
    env["CARGO_TARGET_DIR"] = str(work / "target")
    return subprocess.run(["cargo", *args], cwd=consumer, env=env, check=check, **kwargs)


metadata = cargo("metadata", "--format-version=1", stdout=subprocess.PIPE).stdout
ours = [p for p in json.loads(metadata)["packages"] if p["name"].startswith("stavro-")]
for package in ours:
    manifest = pathlib.Path(package["manifest_path"]).resolve()
    print(f"{package['name']} {package['version']}: {manifest.relative_to(work).as_posix()}")
if len(ours) != 5:
    sys.exit(f"error: expected the consumer and four packages, found {len(ours)}")
cargo("run", "--quiet")

paths = ("check", "--quiet", "--test", "host_paths")
cargo(*paths)
adapter = next(packages.glob("stavro-graphics-host-*")) / "src" / "lib.rs"
real = adapter.read_text(encoding="utf-8")
exports = re.findall(r"^pub use stavro_application::\{([^}]*)\};", real, re.M)
names = [n.strip() for group in exports for n in group.split(",") if n.strip()]
# The baseline's names. If the adapter gains some, say so here.
if sorted(names) != sorted("area pointers session DrawingArea Hooks PointerRouter Session Stats".split()):
    sys.exit(f"error: the adapter re-exports {names}, which the negative control does not expect")
for name in names:
    without = re.sub(r"^pub use .*$", lambda m: re.sub(rf"\b{name}\b,?", "", m[0]), real, flags=re.M)
    adapter.write_text(without, encoding="utf-8")
    run = cargo(*paths, check=False, stderr=subprocess.PIPE, text=True, encoding="utf-8")
    # The missing name has to be the reason, not something else.
    if run.returncode == 0 or not re.search(rf"cannot find .*`{name}`|could not find `{name}`", run.stderr):
        sys.exit(f"error: removing {name} from the adapter went unnoticed:\n{run.stderr}")
adapter.write_text(real, encoding="utf-8")

# check-api.sh does not compare hand-written trait implementations, so
# host_paths.rs has to notice one that is gone or asks for more.
area = next(packages.glob("stavro-application-*")) / "src" / "area.rs"
code = area.read_text(encoding="utf-8")
head, body = "impl<V> Default for Hooks<V> {", "    fn default() -> Self {"
if code.count(f"{head}\n{body}\n") != 1:
    sys.exit("error: the implementation of Default for Hooks is not where the negative control expects it")
for what, new, reason in (
    # An ordinary function in its place, so that the crate itself still builds.
    ("removing", f"impl<V> Hooks<V> {{\n    pub{body[3:]}\n", r"Hooks<V>: (std::default::)?Default` is not satisfied"),
    ("tightening", f"impl<V: View> Default for Hooks<V> {{\n{body}\n", r"V: .*View` is not satisfied"),
):
    area.write_text(code.replace(f"{head}\n{body}\n", new), encoding="utf-8")
    run = cargo(*paths, check=False, stderr=subprocess.PIPE, text=True, encoding="utf-8")
    if run.returncode == 0 or "host_paths.rs" not in run.stderr or not re.search(reason, run.stderr):
        sys.exit(f"error: {what} Default for Hooks went unnoticed:\n{run.stderr}")
area.write_text(code, encoding="utf-8")
cargo(*paths)
print("removing or tightening Default for Hooks is noticed")
print(f"the packaged adapter has every baseline path; removing any of {', '.join(names)} is noticed")
