#!/usr/bin/env python3
"""Build the compiled SDK for this machine's target, into dist/packages/bundle.

    bundle.py

One .tar.gz for one exact compiler and one target: every .rlib that
stavro-graphics-sdk needs, the renderer's native libraries where the .rlib does
not hold them (Windows), the package in packaging/bundle that points Cargo at
them, and the licences. docs/PACKAGING.md says how to use it, and
packaging/bundle-consumer.py proves it.

The compiler is the one `cargo` runs, so set RUSTUP_TOOLCHAIN to choose.
Runs on Windows, macOS and Linux with Python 3.9 or later and Cargo.
"""

import collections
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tarfile

repo = pathlib.Path(__file__).resolve().parent.parent
template = repo / "packaging" / "bundle"
target_dir = repo / "target" / "bundle"
out = repo / "dist" / "packages" / "bundle"
home = pathlib.Path.home().resolve()
cargo_home = pathlib.Path(os.environ.get("CARGO_HOME", home / ".cargo")).resolve()


def run(*command, **kwargs):
    return subprocess.run(command, cwd=repo, check=True, stdout=subprocess.PIPE,
                          encoding="utf-8", **kwargs).stdout


def build(target, features):
    """Build the SDK; return its .rlib files, crates and native libraries."""
    flags = [
        # Cargo leaves the bitcode out, and a program with `lto = "fat"` needs it.
        "-Cembed-bitcode=yes",
        # Not the crates a program may build from the registry itself: the same
        # version with the same settings would have the same identity.
        "-Cmetadata=stavro-graphics-bundle",
        # The last match wins, so the outer folders come first.
        f"--remap-path-prefix={home}=/build/home",
        f"--remap-path-prefix={cargo_home}=/build/cargo",
        f"--remap-path-prefix={repo}=/build/stavro-graphics",
    ]
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags), CARGO_TARGET_DIR=str(target_dir))
    lines = run("cargo", "build", "--locked", "--release", "-p", "stavro-graphics-sdk", "--target", target,
                "--message-format=json-render-diagnostics",
                *(["--features", ",".join(features)] if features else []), env=env).splitlines()
    rlibs, crates, natives = [], [], []
    for message in map(json.loads, lines):
        if message["reason"] == "compiler-artifact":
            found = [pathlib.Path(f) for f in message["filenames"] if f.endswith(".rlib")]
            # Libraries of build scripts are for this machine, not the target.
            found = [f for f in found if target_dir / target in f.parents]
            if found:
                rlibs += found
                # Cargo leaves the name out when the package's folder has it.
                source, _, package = message["package_id"].rpartition("#")
                name, _, version = package.rpartition("@")
                crates.append(f"{name or source.rpartition('/')[2]} {version}")
        elif message["reason"] == "build-script-executed":
            for folder in message["linked_paths"]:
                folder = pathlib.Path(folder.partition("=")[2] or folder)
                for lib in message["linked_libs"]:
                    # A kind means that rustc has put the library in the .rlib,
                    # or that it is the system's.
                    file = folder / f"{lib}.lib"
                    if "=" not in lib and target_dir in file.parents and file.is_file():
                        natives.append(file)
    return rlibs, sorted(crates), natives


def leaks(folder):
    """Paths of this machine or of any user in the files under `folder`."""
    own = {str(p) for p in (home, cargo_home, repo)}
    own |= {p.replace("\\", "/") for p in own} | {p.replace("\\", "\\\\") for p in own}
    # The public CI of the prebuilt renderer left one path of its own in the
    # macOS library.
    pattern = re.compile(rb"(?!/Users/runner/work/rust-skia/)(?:" + b"|".join(
        [re.escape(p.encode()) for p in sorted(own)]
        + [rb"/(?:Users|home)/[\w.-]+/", rb"[A-Za-z]:[\\/]+Users[\\/]+[\w.-]+"]) + b")")
    assert pattern.search(b"x" + str(repo).encode()) and pattern.search(rb"C:\Users\someone\x")
    found = collections.Counter()
    for file in sorted(p for p in folder.rglob("*") if p.is_file()):
        found.update((file.name, m.group().decode("utf-8", "replace"))
                     for m in pattern.finditer(file.read_bytes()))
    return found


def main():
    compiler = run("rustc", "--version").strip()
    target = re.search(r"^host: (.+)$", run("rustc", "-vV"), re.M).group(1)
    release = compiler.split()[1]
    version = re.search(r'^\[workspace\.package\][^\[]*?^version = "(.+?)"',
                        (repo / "Cargo.toml").read_text(encoding="utf-8"), re.M | re.S).group(1)
    # macOS would build the renderer from source for `gl`.
    features = [] if "apple" in target else ["gl"]
    rlibs, crates, natives = build(target, features)
    if len(rlibs) != len(crates) or not any("stavro_graphics_sdk" in f.name for f in rlibs):
        sys.exit(f"error: unexpected libraries: {rlibs}")
    own = {c.split()[0] for c in crates if c.startswith("stavro-")}
    if own != {"stavro-graphics", "stavro-graphics-skia", "stavro-graphics-sdk"}:
        sys.exit(f"error: unexpected crates of this repository: {sorted(own)}")
    if "windows" in target and not natives:
        sys.exit("error: the renderer's .lib files were not found")

    name = f"stavro-graphics-sdk-{version}-rustc-{release}"
    shutil.rmtree(out, ignore_errors=True)
    folder = out / name
    lib = folder / "lib" / target
    lib.mkdir(parents=True)
    for file in rlibs + natives:
        if (lib / file.name).exists():
            sys.exit(f"error: two libraries are called {file.name}")
        shutil.copyfile(file, lib / file.name)
    commit = run("git", "rev-parse", "HEAD").strip()
    facts = [f"sdk={version}", f"rustc={compiler}", f"target={target}", f"features={','.join(features)}",
             f"commit={commit}", *(f"crate={c}" for c in crates)]
    (lib / "bundle.txt").write_bytes(("\n".join(facts) + "\n").encode())
    (folder / "src").mkdir()
    shutil.copyfile(template / "lib.rs", folder / "src" / "lib.rs")
    for file in ("build.rs", "README.md"):
        shutil.copyfile(template / file, folder / file)
    manifest = (template / "Cargo.toml.in").read_text(encoding="utf-8").replace("@VERSION@", version)
    (folder / "Cargo.toml").write_bytes(manifest.encode())
    for file in ("LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES"):
        shutil.copyfile(repo / file, folder / file)
    fonts = repo / "skia" / "assets" / "fonts"
    for notice in fonts.rglob("OFL.txt"):
        (folder / "fonts" / notice.parent.relative_to(fonts)).mkdir(parents=True)
        shutil.copyfile(notice, folder / "fonts" / notice.relative_to(fonts))

    found = leaks(folder)
    if found:
        sys.exit("error: paths of a user or of this machine in the bundle:\n" + "\n".join(
            f"  {file}: {path} ({count} times)" for (file, path), count in sorted(found.items())[:40]))

    archive = f"{name}-{target}.tar.gz"
    with tarfile.open(out / archive, "w:gz") as tar:
        for file in sorted(p for p in folder.rglob("*") if p.is_file()):
            info = tar.gettarinfo(file, f"{name}/{file.relative_to(folder).as_posix()}")
            info.uid = info.gid = 0
            info.uname = info.gname = ""
            info.mode = 0o644
            with open(file, "rb") as f:
                tar.addfile(info, f)
    unpacked = sum(p.stat().st_size for p in folder.rglob("*") if p.is_file())
    shutil.rmtree(folder)
    subprocess.run([sys.executable, "-I", str(repo / "packaging" / "identity.py"), "write", str(out),
                    "--version", version, "--tool", "rustc --version", "--tool", "cargo --version",
                    f"stavro-graphics-sdk={archive}"], cwd=repo, check=True)
    print(f"{archive}: {(out / archive).stat().st_size / 1e6:.1f} MB, unpacked {unpacked / 1e6:.1f} MB, "
          f"{len(rlibs)} .rlib and {len(natives)} .lib files, no local paths")


main()
