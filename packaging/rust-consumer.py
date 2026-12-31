#!/usr/bin/env python3
"""Build and run packaging/consumers/rust from the SDK's .crate files alone.

    rust-consumer.py CRATES_DIR WORK_DIR

CRATES_DIR holds the .crate files with their SHA256SUMS (packaging/crates.sh).
They are checked and unpacked into WORK_DIR, which must be outside this
repository, next to a copy of the consumer. Until the crates are on crates.io,
`[patch.crates-io]` stands in for the registry; the consumer itself names only
a version of stavro-graphics-sdk. The same source is built for the CPU and, where
a prebuilt renderer has it, with the feature `gl`; and a program that uses the
test support without its feature must not build.

Runs on Windows, macOS and Linux with Python 3.9 or later and Cargo.
"""

import json
import os
import pathlib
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
if len(patch) != 4:
    sys.exit(f"error: expected three .crate files in {crates}, found {len(patch) - 1}")
(consumer / ".cargo").mkdir()
(consumer / ".cargo" / "config.toml").write_text("\n".join(patch) + "\n", encoding="utf-8")


def cargo(*args, **kwargs):
    env = dict(os.environ)
    # Nothing built for the workspace may leak in.
    env["CARGO_TARGET_DIR"] = str(work / "target")
    return subprocess.run(["cargo", *args], cwd=consumer, env=env, check=True, **kwargs)


metadata = cargo("metadata", "--format-version=1", stdout=subprocess.PIPE).stdout
ours = [p for p in json.loads(metadata)["packages"] if p["name"].startswith("stavro-")]
for package in ours:
    manifest = pathlib.Path(package["manifest_path"]).resolve()
    print(f"{package['name']} {package['version']}: {manifest.relative_to(work).as_posix()}")
if len(ours) != 4:
    sys.exit(f"error: expected the consumer and three packages, found {len(ours)}")
cargo("run", "--quiet")
if sys.platform != "darwin":  # macOS would build the renderer from source
    cargo("run", "--quiet", "--features", "gl")

# Test support stays off unless it is asked for.
(consumer / "src" / "bin").mkdir()
(consumer / "src" / "bin" / "recorder.rs").write_text(
    "fn main() { let _ = stavro_graphics_sdk::recording::Surface::default(); }\n", encoding="utf-8")
try:
    cargo("build", "--quiet", "--bin", "recorder", stderr=subprocess.PIPE, encoding="utf-8")
except subprocess.CalledProcessError as error:
    if "recording" not in error.stderr or "E0433" not in error.stderr:
        sys.exit(f"error: the recorder's program failed for another reason:\n{error.stderr}")
else:
    sys.exit("error: the packaged SDK has the test recorder in its default API")
cargo("build", "--quiet", "--bin", "recorder", "--features", "stavro-graphics-sdk/test-support")
print("the recorder needs the feature test-support")
