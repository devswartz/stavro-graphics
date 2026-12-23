#!/usr/bin/env python3
"""Pack the built web host as an npm tarball in dist/packages/npm.

Needs dist/web/site (scripts/web.sh build), npm, and emcc on PATH for the
identity file. Nothing is published.
"""

import json
import pathlib
import shutil
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parent.parent
site = root / "dist/web/site"
template = root / "packaging/npm"
stage = root / "dist/web/npm"
out = root / "dist/packages/npm"

version = subprocess.run([root / "packaging/version.sh"], capture_output=True, text=True, check=True).stdout.strip()


def between(text, start, end):
    """The part of index.html from `start` up to `end`; both must be there once."""
    if text.count(start) != 1 or text.count(end) != 1:
        sys.exit(f"error: web/static/index.html no longer has one {start!r} and one {end!r}")
    return text[text.index(start) : text.index(end)]


for folder in (stage, out):
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
for name in ("index.js", "index.d.ts", "README.md"):
    shutil.copy(template / name, stage)
manifest = json.loads((template / "package.json").read_text(encoding="utf-8"))
manifest["version"] = version
(stage / "package.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")

dist = stage / "dist"
dist.mkdir()
for name in ("app.js", "stavro-graphics-web.js", "stavro_graphics_web.wasm"):
    shutil.copy(site / name, dist)
shutil.copytree(site / "fonts", dist / "fonts")
for name in ("LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES"):
    shutil.copy(site / name, stage)

# The page's own controls and styles, so there is one copy to maintain.
page = (site / "index.html").read_text(encoding="utf-8")
styles = between(page, "  /* The toolbar is built", "  footer {")
box = (
    ".stavro-graphics { display: flex; flex-direction: column; height: 100%; "
    "font: 13px/1.4 system-ui, sans-serif; color: #20272f; background: #e2e0dc; }\n"
    ".stavro-graphics #status { padding: 4px 12px; }\n"
    ".stavro-graphics #status.error { color: #b22234; font-weight: 600; }\n"
    ".stavro-graphics #toolbar[hidden] { display: none; }\n"
)
forced = "@media (forced-colors: active) { .area:focus-within { outline-color: Highlight; } }\n"
if forced.strip() not in page:
    sys.exit("error: the forced-colors rule in web/static/index.html changed")
(dist / "stavro-graphics-web.css").write_text(box + styles + forced, encoding="utf-8")
status = '<span id="status" role="status">Loading…</span>'
if status not in page:
    sys.exit("error: the status element in web/static/index.html changed")
body = status + "\n" + between(page, '<div id="toolbar"', "<footer>")
(dist / "markup.js").write_text(f"export const markup = {json.dumps(body)};\n", encoding="utf-8")

npm = shutil.which("npm") or sys.exit("error: npm is not on PATH")
packed = subprocess.run(
    [npm, "pack", "--json", "--pack-destination", out], cwd=stage, capture_output=True, text=True, check=True
)
report = json.loads(packed.stdout)
report = report[0] if isinstance(report, list) else next(iter(report.values()))
files = {f["path"] for f in report["files"]}
needed = {"index.js", "index.d.ts", "README.md", "LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES"}
needed |= {f"dist/{p.relative_to(dist).as_posix()}" for p in dist.rglob("*") if p.is_file()}
if missing := needed - files:
    sys.exit(f"error: the tarball lacks {sorted(missing)}")
tools = ["rustc --version", "emcc --version", "node --version"]
subprocess.run(
    [sys.executable, "-I", root / "packaging/identity.py", "write", out, "--version", version]
    + [a for t in tools for a in ("--tool", t)]
    + [f"{manifest['name']}={report['filename']}"],
    cwd=root,
    check=True,
)
