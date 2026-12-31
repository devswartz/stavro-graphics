#!/usr/bin/env python3
"""Fail if the renderer behind the SDK shows in the SDK's public API.

    check-backend.py [--self-test]

Reads rustdoc's JSON for the three SDK crates, with the feature `gl`, and
fails if

- a public item, signature or re-export of any of them uses a type of a crate
  outside the SDK and the standard library, or has "skia" in its name;
- `stavro-graphics-sdk` does not re-export exactly the renderer's public items;
- `recording` (feature `test-support`) or `backend` (feature `_backend-access`)
  is there without its feature.

--self-test puts backend names back in a copy and fails unless each one is
reported. Needs Cargo and the Rust version packages.yml pins for this job, or
one with the same JSON format.
"""

import json
import os
import pathlib
import shutil
import subprocess
import sys

CRATES = {"stavro-graphics": [], "stavro-graphics-skia": ["gl"], "stavro-graphics-sdk": ["gl"]}
ALLOWED = {"std", "core", "alloc"} | {c.replace("-", "_") for c in CRATES}
repo = pathlib.Path(__file__).resolve().parent.parent
target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", repo / "target")).resolve() / "api-json"


def listing(root, crate):
    env = dict(os.environ, RUSTC_BOOTSTRAP="1", CARGO_TARGET_DIR=str(target))
    subprocess.run(["cargo", "rustdoc", "--quiet", "--locked", "--lib", "-p", crate,
                    "--features", ",".join(CRATES[crate]),
                    "--", "-Zunstable-options", "--output-format=json", "--cap-lints=allow"],
                   cwd=root, env=env, check=True)
    return json.loads((target / "doc" / f"{crate.replace('-', '_')}.json").read_text(encoding="utf-8"))


def references(node):
    """Every item ID that a type, bound or re-export in `node` names."""
    if isinstance(node, dict):
        if "id" in node and ("path" in node or "source" in node):
            yield node["id"], node.get("path") or node["source"]
        for value in node.values():
            yield from references(value)
    elif isinstance(node, list):
        for value in node:
            yield from references(value)


def root_items(doc):
    """The names at the crate's root and, for re-exports, their sources."""
    items = {}
    for i in doc["index"][str(doc["root"])]["inner"]["module"]["items"]:
        item = doc["index"][str(i)]
        use = item["inner"].get("use")
        if use and use["is_glob"]:
            items[use["source"] + "::*"] = use["source"]
        else:
            items[use["name"] if use else item["name"]] = use["source"] if use else None
    return items


def problems(root):
    found, roots = [], {}
    for crate in CRATES:
        doc = listing(root, crate)
        roots[crate] = root_items(doc)
        for item in doc["index"].values():
            name = item["name"] or next((v.get("name") for v in item["inner"].values()
                                         if isinstance(v, dict)), None) or "an impl"
            # The root module has the crate's own name.
            if item["id"] != doc["root"] and "skia" in str(name).lower():
                found.append(f"{crate}: the name {name}")
            for ref, path in references(item["inner"]):
                summary = doc["paths"].get(str(ref))
                # A re-exported crate or a stripped item has no summary.
                origin = summary["path"][0] if summary else path.split("::")[0]
                if summary or "::" in path or "use" in item["inner"]:
                    if origin not in ALLOWED | {"crate", "self", "super", "fonts"} and \
                            str(ref) not in doc["index"]:
                        found.append(f"{crate}: {name} uses {path} of {origin}")
        for hidden in ("recording", "backend"):
            if hidden in roots[crate]:
                found.append(f"{crate}: the module {hidden} is there by default")
    ours, theirs = roots["stavro-graphics-sdk"], set(roots["stavro-graphics-skia"])
    listed = {n for n, source in ours.items() if source and source.startswith("stavro_graphics_skia::")}
    found += [f"stavro-graphics-sdk does not re-export {n}" for n in sorted(theirs - listed)]
    found += [f"stavro-graphics-sdk has the unexpected item {n}"
              for n in sorted(set(ours) - listed - {"stavro_graphics::*"})]
    return sorted(set(found)), sum(map(len, roots.values()))


def self_test():
    copy = target / "copy"
    shutil.rmtree(copy, ignore_errors=True)
    out = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--",
                          ".", ":!:proofs"], cwd=repo, check=True, stdout=subprocess.PIPE, encoding="utf-8")
    for f in out.stdout.split("\0"):
        if f and (repo / f).is_file():
            (copy / f).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(repo / f, copy / f)
    with open(copy / "skia/src/lib.rs", "a", encoding="utf-8") as f:
        f.write("\npub use skia_safe;\npub use skia_safe::Path as Outline;\n"
                "pub struct SkiaThing;\nimpl RasterSurface {\n"
                "    pub fn canvas(&mut self) -> Option<&skia_safe::Canvas> { None }\n}\n")
    with open(copy / "sdk/src/lib.rs", "a", encoding="utf-8") as f:
        f.write("\npub use stavro_graphics_skia::SkiaThing;\n")
    manifest = copy / "Cargo.toml"
    text = manifest.read_text(encoding="utf-8")
    assert "\ntest-support = []\n" in text
    manifest.write_text(text.replace("\ntest-support = []\n",
                                     '\ntest-support = []\ndefault = ["test-support"]\n'), encoding="utf-8")
    found, _ = problems(copy)
    for expected in ("stavro-graphics-skia: skia_safe uses skia_safe", "stavro-graphics-skia: Outline uses",
                     "stavro-graphics-skia: canvas uses", "stavro-graphics-skia: the name SkiaThing",
                     "stavro-graphics-sdk: the name SkiaThing", "does not re-export Outline",
                     "stavro-graphics: the module recording"):
        if not any(expected in p for p in found):
            sys.exit(f"error: went unnoticed: {expected}\nreported: {found}")
        print(f"noticed: {expected}")
    shutil.rmtree(copy)


if sys.argv[1:] not in ([], ["--self-test"]):
    sys.exit(__doc__)
if sys.argv[1:]:
    self_test()
else:
    found, count = problems(repo)
    if found:
        sys.exit("error: " + "\nerror: ".join(found))
    print(f"{count} items at the roots of {', '.join(CRATES)}: no backend type, path or name")
