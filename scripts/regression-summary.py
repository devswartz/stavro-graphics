#!/usr/bin/env python3
"""Pass/fail summary of the M11 regression check for the CI step summary.

Usage: regression-summary.py [PATH ...]

Each PATH is a JSON file or a directory searched recursively for
``*.json`` (default: the current directory). A file whose top-level object
has ``"check": "regression"`` (written by ``stavro-graphics-demo
--regression-check DIR`` as ``regression-<os>.json``) contributes one row per
suite, with one column per OS. Any other JSON object carrying a boolean
``"pass"`` (a native host's own result, e.g. an embedding check) is listed
as a host result. Other JSON files are ignored.

The markdown goes to stdout and is appended to ``$GITHUB_STEP_SUMMARY`` when
that is set. The exit status is 1 if any suite or host result failed, or if
no regression report was found at all (a missing report is a failure, not
a pass), 2 on a malformed regression report, and 0 otherwise.
"""

import json
import os
import sys


def find_json(paths):
    for p in paths:
        if os.path.isdir(p):
            for root, dirs, files in os.walk(p):
                dirs.sort()
                for f in sorted(files):
                    if f.endswith(".json"):
                        yield os.path.join(root, f)
        else:
            yield p


def load(path):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError) as e:
        print(f"regression-summary: skipping {path}: {e}", file=sys.stderr)
        return None


def cell(text):
    return str(text).replace("|", "\\|").replace("\n", " ")


def short(text, limit=200):
    text = cell(text)
    return text if len(text) <= limit else text[:limit] + "…"


def main(argv):
    paths = argv[1:] or ["."]
    reports = []  # (label, report)
    hosts = []  # (label, pass, detail, path)
    for path in find_json(paths):
        data = load(path)
        if not isinstance(data, dict):
            continue
        if data.get("check") == "regression":
            if not isinstance(data.get("suites"), list):
                print(f"regression-summary: {path}: no suites list", file=sys.stderr)
                return 2
            label = f"{data.get('os', '?')}"
            if data.get("arch"):
                label += f" {data['arch']}"
            reports.append((label, data))
        elif isinstance(data.get("pass"), bool):
            label = " ".join(
                str(data[k]) for k in ("check", "target", "os") if data.get(k)
            ) or os.path.basename(path)
            detail = data.get("failures") or data.get("error") or ""
            if isinstance(detail, list):
                detail = "; ".join(str(d) for d in detail)
            hosts.append((label, data["pass"], detail, path))

    failed = False
    out = ["## M11 regression check", ""]
    if not reports:
        out.append("**FAIL: no regression report (regression-<os>.json) was found.**")
        failed = True
    else:
        reports.sort(key=lambda r: r[0])
        suites = []
        for _, r in reports:
            for row in r["suites"]:
                if row.get("suite") not in suites:
                    suites.append(row.get("suite"))
        out.append("| Suite | " + " | ".join(cell(l) for l, _ in reports) + " |")
        out.append("| --- |" + " :---: |" * len(reports))
        for s in suites:
            cells = []
            for _, r in reports:
                row = next((x for x in r["suites"] if x.get("suite") == s), None)
                if row is None:
                    cells.append("**missing**")
                    failed = True
                elif row.get("pass") is True:
                    cells.append(f"pass ({row.get('seconds', 0):.1f} s)")
                else:
                    cells.append("**FAIL**")
                    failed = True
            milestone = next(
                (x.get("milestone") for _, r in reports for x in r["suites"]
                 if x.get("suite") == s),
                "",
            )
            out.append(f"| {cell(s)} {cell(milestone)} | " + " | ".join(cells) + " |")
        out.append("")
        for label, r in reports:
            if r.get("pass") is not True:
                failed = True
            for row in r["suites"]:
                if row.get("pass") is not True:
                    out.append(
                        f"- **{cell(label)} {cell(row.get('suite'))}**: "
                        f"{short(row.get('detail', ''))}"
                    )
    if hosts:
        out += ["", "### Host results", "", "| Result | Pass | Detail |", "| --- | :---: | --- |"]
        for label, ok, detail, _ in hosts:
            failed |= not ok
            out.append(
                f"| {cell(label)} | {'pass' if ok else '**FAIL**'} | {short(detail)} |"
            )
    out += ["", "**All pass.**" if not failed else "**FAILED.**", ""]
    text = "\n".join(out)
    print(text)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as f:
            f.write(text + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
