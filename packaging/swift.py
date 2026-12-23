#!/usr/bin/env python3
"""Pack the Swift package in dist/packages/swift. Nothing is published.

Needs the XCFramework (scripts/apple-xcframework.sh, macOS only) and swift.

StavroGraphicsKit-V.zip               the package with the XCFramework inside:
                                      unzip it and depend on it by path
StavroGraphicsRust-V.xcframework.zip  the binary target on its own, for a
                                      release's downloads
StavroGraphicsKit-V-source.zip        the package without the binary; its
                                      Package.swift names the release download
                                      and its checksum. This is the content of
                                      a Git repository SwiftPM can depend on.
"""

import pathlib
import re
import shutil
import subprocess
import sys
import zipfile

root = pathlib.Path(__file__).resolve().parent.parent
kit = root / "apple/StavroGraphicsKit"
framework = kit / "Frameworks/StavroGraphicsRust.xcframework"
out = root / "dist/packages/swift"
RELEASES = "https://github.com/devswartz/stavro-graphics/releases/download"
LOCAL = '.binaryTarget(name: "StavroGraphicsRust", path: "Frameworks/StavroGraphicsRust.xcframework"),'


def run(*command, **kwargs):
    return subprocess.run(command, check=True, text=True, stdout=subprocess.PIPE, **kwargs).stdout.strip()


def pack(path, entries):
    """A zip of (name, file) entries. Fixed times: equal content, equal hash."""
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as z:
        for name, file in sorted(entries):
            info = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o100644 << 16
            info.file_size = file.stat().st_size
            with open(file, "rb") as source, z.open(info, "w") as target:
                shutil.copyfileobj(source, target, 1 << 20)


def tree(folder, prefix):
    return [(f"{prefix}/{p.relative_to(folder).as_posix()}", p) for p in folder.rglob("*") if p.is_file()]


if not (framework / "Info.plist").is_file():
    sys.exit(f"error: {framework.relative_to(root)} is missing; run scripts/apple-xcframework.sh")
if any(p.is_symlink() for p in framework.rglob("*")):
    sys.exit("error: the XCFramework contains symbolic links, which these zips do not keep")

version = run(root / "packaging/version.sh")
name = f"StavroGraphicsKit-{version}"
shutil.rmtree(out, ignore_errors=True)
out.mkdir(parents=True)
stage = root / "target/swift-package"
shutil.rmtree(stage, ignore_errors=True)
stage.mkdir(parents=True)

# The tests stay in this repository, so their targets leave the manifest.
manifest = (kit / "Package.swift").read_text(encoding="utf-8")
manifest, tests = re.subn(r"^ *\.testTarget\(.*\),\n", "", manifest, flags=re.M)
if tests != 2 or "testTarget" in manifest or manifest.count(LOCAL) != 1:
    sys.exit("error: apple/StavroGraphicsKit/Package.swift changed; update packaging/swift.py")

binary = out / f"StavroGraphicsRust-{version}.xcframework.zip"
pack(binary, tree(framework, framework.name))
checksum = run("swift", "package", "compute-checksum", str(binary), cwd=kit)
remote = f"""\
.binaryTarget(
        name: "StavroGraphicsRust",
        url: "{RELEASES}/v{version}/{binary.name}",
        checksum: "{checksum}"
    ),"""

shared = tree(kit / "Sources", "Sources")
shared += [(n, root / n) for n in ("LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES")]
shared += [("README.md", root / "packaging/swift-README.md")]
fonts = root / "skia/assets/fonts"
shared += [(f"Fonts/{p.relative_to(fonts).as_posix()}", p) for p in fonts.rglob("*.txt")]
for suffix, text, extra in (
    ("", manifest, tree(framework, f"Frameworks/{framework.name}")),
    ("-source", manifest.replace(LOCAL, remote), []),
):
    file = stage / f"Package{suffix}.swift"
    file.write_text(text, encoding="utf-8")
    entries = shared + extra + [("Package.swift", file)]
    pack(out / f"{name}{suffix}.zip", [(f"{name}/{n}", p) for n, p in entries])

tools = ["swift --version", "rustc --version"]
if sys.platform == "darwin":
    tools.append("xcodebuild -version")
subprocess.run(
    [sys.executable, "-I", root / "packaging/identity.py", "write", out, "--version", version]
    + [a for t in tools for a in ("--tool", t)]
    + [f"StavroGraphicsKit={name}.zip", f"StavroGraphicsRust={binary.name}"]
    + [f"StavroGraphicsKit={name}-source.zip"],
    cwd=root,
    check=True,
)
