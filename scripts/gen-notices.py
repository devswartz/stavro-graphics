#!/usr/bin/env python3
"""Regenerate THIRD-PARTY-NOTICES, which every downloadable archive carries.

    cargo install cargo-about --features cli --locked
    python3 scripts/gen-notices.py

Run it after any dependency change and commit the result. Rust crates come from
cargo-about (scripts/notices/about.toml) over the packages that are shipped;
Skia and the libraries built into it come from the licence files inside the
skia-bindings crate.
"""
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
# Not listed: the uniffi-bindgen CLI, which is only a build tool.
SHIPPED = ["demo", "gtk", "web", "ffi"]
FIRST_PARTY = "stavro-"
SKIA = [
    ("Skia", "LICENSE"),
    ("Expat", "third_party/externals/expat/expat/COPYING"),
    ("FreeType (used under the FreeType License)", "third_party/externals/freetype/docs/FTL.TXT"),
    ("HarfBuzz", "third_party/externals/harfbuzz/COPYING"),
    ("ICU", "third_party/externals/icu/LICENSE"),
    ("libjpeg-turbo", "third_party/externals/libjpeg-turbo/LICENSE.md"),
    ("libpng", "third_party/externals/libpng/LICENSE"),
    ("libwebp", "third_party/externals/libwebp/COPYING"),
    ("Wuffs", "third_party/externals/wuffs/LICENSE"),
    ("zlib", "third_party/externals/zlib/LICENSE"),
]


def run(*args):
    return subprocess.run(args, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def clean(text):
    return "\n".join(line.rstrip() for line in text.replace("\r", "").strip("\n").split("\n"))


def section(title):
    return f"\n{'=' * 78}\n{title}\n{'=' * 78}\n\n"


def main():
    crates = {}  # (licence id, text) -> {"name version url"}
    for package in SHIPPED:
        data = json.loads(run("cargo", "about", "generate", "--format", "json", "--fail", "--locked",
                              "-c", "scripts/notices/about.toml", "-m", f"{package}/Cargo.toml"))
        for licence in data["licenses"]:
            for user in licence["used_by"]:
                c = user["crate"]
                if c["name"].startswith(FIRST_PARTY):
                    continue
                url = c.get("repository") or f"https://crates.io/crates/{c['name']}"
                crates.setdefault((licence["id"], clean(licence["text"])), set()).add(
                    f"{c['name']} {c['version']} ({url})")

    meta = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked"))
    bindings = [p for p in meta["packages"] if p["name"] == "skia-bindings"]
    if len(bindings) != 1:
        sys.exit("expected exactly one skia-bindings package")
    skia = pathlib.Path(bindings[0]["manifest_path"]).parent / "skia"

    out = [
        "THIRD-PARTY NOTICES\n\n"
        "Stavro Graphics itself is MIT OR Apache-2.0 (LICENSE-MIT, LICENSE-APACHE).\n"
        "Its builds contain the third-party software below. The list covers every\n"
        "platform, so a given build may not contain all of it. The licences of the\n"
        "bundled fonts are the OFL.txt files in the fonts folder.\n\n"
        "The UniFFI crates (in the macOS and iPad apps) are under the Mozilla Public\n"
        "License 2.0. They are used unmodified; their source is at the addresses\n"
        "listed with them and on https://crates.io.\n\n"
        "The builds also contain the Rust standard library (MIT OR Apache-2.0,\n"
        "https://github.com/rust-lang/rust).\n\n"
        "This software is based in part on the work of the Independent JPEG Group.\n"
    ]
    out.append(section("Skia and the libraries built into it"))
    out.append(f"Skia {bindings[0]['metadata']['skia']}, built by https://github.com/rust-skia/rust-skia.\n"
               "Portions of this software are copyright (c) The FreeType Project\n"
               "(https://freetype.org). All rights reserved.\n")
    for name, path in SKIA:
        out.append(f"\n---- {name} ----\n\n{clean((skia / path).read_text(errors='replace'))}\n")
    out.append(section("Emscripten runtime (web build only)"))
    out.append(clean((ROOT / "scripts/notices/emscripten-LICENSE.txt").read_text()) + "\n")
    out.append(section("Rust crates"))
    for (ident, text), users in sorted(crates.items(), key=lambda kv: (kv[0][0], sorted(kv[1]))):
        out.append(f"\n---- {ident} ----\nUsed by:\n" + "".join(f"  {u}\n" for u in sorted(users)) + f"\n{text}\n")
    (ROOT / "THIRD-PARTY-NOTICES").write_text("".join(out))


if __name__ == "__main__":
    main()
