#!/usr/bin/env python3
"""Switch ONE target in apple/project.yml to manual signing, for CI only.

The TestFlight job signs with one long-lived Apple Distribution identity and
an App Store provisioning profile (docs/APPLE.md, "TestFlight signing").
Those settings must reach the app target only: passed on the xcodebuild
command line they would also land on the Swift package targets, which reject
a provisioning profile. So the job rewrites the target's settings in the
XcodeGen spec on the runner, before `xcodegen generate`. Nothing is committed.

    scripts/ci-manual-signing.py apple/project.yml StavroGraphicsM0iPad \
        TEAMID "Profile Name"

Plain text editing (no PyYAML on the runner): the target block is found under
`targets:`, its `CODE_SIGN_STYLE: Automatic` line becomes Manual and the
identity, team and profile lines are added beside it. Exits non-zero, with a
message, if the spec does not have exactly the expected shape.
"""
import sys


def patch(text, target, team, profile):
    lines = text.splitlines(keepends=True)
    try:
        start = lines.index("targets:\n")
    except ValueError:
        raise SystemExit("ci-manual-signing: no top-level 'targets:' in the spec")
    head = f"  {target}:\n"
    try:
        t0 = lines.index(head, start)
    except ValueError:
        raise SystemExit(f"ci-manual-signing: target {target} not under targets:")
    t1 = t0 + 1
    while t1 < len(lines) and (lines[t1].startswith("   ") or lines[t1].strip() == ""):
        t1 += 1
    style = [i for i in range(t0, t1) if lines[i].strip() == "CODE_SIGN_STYLE: Automatic"]
    if len(style) != 1:
        raise SystemExit(
            f"ci-manual-signing: expected one 'CODE_SIGN_STYLE: Automatic' in {target}, found {len(style)}"
        )
    for i in range(t0, t1):
        for key in ("DEVELOPMENT_TEAM:", "CODE_SIGN_IDENTITY", "PROVISIONING_PROFILE_SPECIFIER:"):
            if lines[i].strip().startswith(key):
                raise SystemExit(f"ci-manual-signing: {target} already sets {key}")
    i = style[0]
    indent = lines[i][: len(lines[i]) - len(lines[i].lstrip())]
    q = lambda s: '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'
    lines[i : i + 1] = [
        f"{indent}CODE_SIGN_STYLE: Manual\n",
        f"{indent}DEVELOPMENT_TEAM: {q(team)}\n",
        f'{indent}"CODE_SIGN_IDENTITY[sdk=iphoneos*]": "Apple Distribution"\n',
        f"{indent}PROVISIONING_PROFILE_SPECIFIER: {q(profile)}\n",
    ]
    return "".join(lines)


def self_test():
    spec = (
        "name: X\ntargets:\n  App:\n    type: application\n    settings:\n      base:\n"
        "        PRODUCT_BUNDLE_IDENTIFIER: a.b\n        CODE_SIGN_STYLE: Automatic\n"
        "  Mac:\n    settings:\n      base:\n        CODE_SIGN_STYLE: Automatic\n"
        "schemes:\n  App:\n    build: {}\n"
    )
    out = patch(spec, "App", "T1", 'P "x"')
    assert "        CODE_SIGN_STYLE: Manual\n        DEVELOPMENT_TEAM: \"T1\"\n" in out, out
    assert 'PROVISIONING_PROFILE_SPECIFIER: "P \\"x\\""' in out, out
    assert out.count("CODE_SIGN_STYLE: Automatic") == 1, "the other target must stay automatic"
    for bad in (spec.replace("targets:", "targetz:"), spec.replace("  App:\n    type", "  Ap:\n    type")):
        try:
            patch(bad, "App", "T", "P")
        except SystemExit:
            pass
        else:
            raise AssertionError("malformed spec accepted")
    print("ci-manual-signing self-test: ok")


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
        sys.exit(0)
    if len(sys.argv) != 5:
        raise SystemExit(__doc__)
    path, target, team, profile = sys.argv[1:]
    with open(path, encoding="utf-8") as f:
        text = f.read()
    with open(path, "w", encoding="utf-8") as f:
        f.write(patch(text, target, team, profile))
