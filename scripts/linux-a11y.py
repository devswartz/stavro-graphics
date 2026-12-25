#!/usr/bin/env python3
"""M11 accessibility check of the GTK 4 host, from outside the process.

    dbus-run-session -- xvfb-run -a python3 scripts/linux-a11y.py BIN OUT.json

Starts BIN (stavro-graphics-gtk) on the session's accessibility bus, finds
it through AT-SPI (python3-gi, gir1.2-atspi-2.0) the way a screen reader
does, walks its tree and asserts: the window "Stavro Graphics M0", the
named header bar and pen toolbar controls, the drawing area, and inside it
the headings, lyric lines, clickable words and text inputs. It then clicks a
word through its AT-SPI action and confirms the word becomes selected (a
real state change reported back over the bus). It waits for the tree and
the selection, not for a fixed time, so a busy machine passes too; negative
controls show that the same waits fail on a tree with a part missing and on
a word nobody clicked. Writes OUT.json and exits 1 on any failure.
"""
import json
import warnings
import subprocess
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

warnings.filterwarnings("ignore", category=DeprecationWarning)

APP = "stavro-graphics-gtk"
TITLE = "Stavro Graphics M0"
HEADER = ["Previous card", "Next card", "Main menu", "Zoom out", "Zoom in", "Undo", "Redo"]
TOOLBAR = ["Select", "Pen", "Highlighter", "Eraser", "Red pen", "Blue pen", "Black pen",
           "Green pen", "Smoothing", "Clear ink"]
WORD = "lamp"
BUTTONS = ("push button", "button", "toggle button")
TREE_TIMEOUT = 20  # give up on an unfinished tree, seconds (not a budget)
CONTROL_TIMEOUT = 1  # how long the negative controls look


def action_names(ai):
    # get_action_name is the non-localised id (GTK exposes widget actions
    # such as "node.click" under it); get_name may be empty.
    names = []
    for i in range(ai.get_n_actions()):
        n = ai.get_action_name(i) if hasattr(ai, "get_action_name") else ""
        names.append(n or ai.get_name(i) or "")
    return names


def info(a):
    try:
        ai = a.get_action_iface()
        actions = action_names(ai) if ai else []
    except Exception:  # noqa: BLE001
        actions = []
    states = a.get_state_set()
    try:
        e = a.get_extents(Atspi.CoordType.WINDOW)
        ext = [e.x, e.y, e.width, e.height]
    except Exception:  # noqa: BLE001
        ext = None
    return {
        "role": a.get_role_name(),
        "name": a.get_name() or "",
        "description": a.get_description() or "",
        "actions": actions,
        "selected": states.contains(Atspi.StateType.SELECTED),
        "showing": states.contains(Atspi.StateType.SHOWING),
        "extents": ext,
    }


def walk(a, out, path=(), depth=0):
    if a is None or depth > 30:
        return
    n = info(a)
    n["path"] = list(path)
    n["obj"] = a
    out.append(n)
    for i in range(a.get_child_count()):
        walk(a.get_child_at_index(i), out, path + (n["name"] or n["role"],), depth + 1)


def tree(app):
    """One walk. The bus gives up on a call the app is too busy to answer:
    the walk then ends early, and the checks find it incomplete."""
    out = []
    try:
        walk(app, out)
    except GLib.Error as e:
        print(f"a11y: walk ended after {len(out)} nodes: {e.message}")
    return out


def find_app(timeout):
    end = time.time() + timeout
    while time.time() < end:
        d = Atspi.get_desktop(0)
        for i in range(d.get_child_count()):
            c = d.get_child_at_index(i)
            if c is not None and c.get_name() == APP and c.get_child_count() > 0:
                return c
        time.sleep(0.1)
    return None


def judge(nodes):
    """The checks of one walk of the tree: [(name, ok, detail)]."""
    checks = []

    def check(name, ok, detail):
        checks.append((name, bool(ok), detail))

    frames = [n for n in nodes if n["role"] == "frame"]
    check("window", any(n["name"] == TITLE for n in frames), {"frames": [n["name"] for n in frames]})

    def named(name, roles):
        return [n for n in nodes if n["name"] == name and n["role"] in roles]

    missing = [c for c in HEADER if not named(c, BUTTONS)]
    check("header_bar_controls", not missing, {"expected": HEADER, "missing": missing})
    toolbar = [n for n in nodes if n["role"] == "tool bar" and n["name"] == "Pen settings"]
    in_bar = [n for n in nodes if n["path"][:len(toolbar[0]["path"]) + 1] == toolbar[0]["path"] + ["Pen settings"]] if toolbar else []
    missing = [c for c in TOOLBAR if not any(n["name"] == c and n["role"] in BUTTONS for n in in_bar)]
    check("pen_toolbar_controls", bool(toolbar) and not missing,
          {"toolbar": bool(toolbar), "expected": TOOLBAR, "missing": missing})
    combos = [n for n in nodes if n["role"] == "combo box"]
    check("dropdowns_named", len(combos) >= 2 and all(n["name"] for n in combos),
          {"combo_boxes": [{"name": n["name"], "description": n["description"]} for n in combos]})
    unnamed = [n["path"] + [n["role"]] for n in nodes
               if n["role"] in BUTTONS and not n["name"]]
    check("every_button_named", not unnamed, {"unnamed": unnamed})

    area = [n for n in nodes if n["name"] == "Drawing area"]
    check("drawing_area", bool(area), {"found": [n["role"] for n in area]})
    inside = [n for n in nodes if area and "Drawing area" in n["path"]]
    heads = [n["name"] for n in inside if n["role"] == "heading"]
    check("headings", len(heads) >= 3 and all(heads), {"headings": heads})
    words = [n for n in inside if n["role"] in BUTTONS and "node.click" in n["actions"]]
    lines = [n for n in inside if n["role"] in ("grouping", "panel")
             and any(w["path"][-1] == n["name"] and w["path"][:-1] == n["path"] for w in words)]
    check("lyric_lines", len(lines) >= 5, {"lines": [n["name"] for n in lines]})
    check("clickable_words", len(words) >= 30 and any(w["name"] == WORD for w in words),
          {"count": len(words), "first": [w["name"] for w in words[:8]]})
    texts = [n for n in inside if n["role"] in ("text", "entry") and "node.focus" in n["actions"]]
    check("text_inputs", len(texts) >= 1, {"inputs": [n["name"] for n in texts]})
    sized = [w for w in words if w["extents"] and w["extents"][2] > 0 and w["extents"][3] > 0]
    check("word_bounds", len(sized) == len(words) and bool(words),
          {"with_bounds": len(sized), "words": len(words),
           "example": next((w["extents"] for w in words if w["name"] == WORD), None)})
    return checks


def drawn(nodes):
    """The nodes inside the drawing area."""
    return [n for n in nodes if "Drawing area" in n["path"]]


def word_node(nodes):
    return next((n for n in drawn(nodes)
                 if n["name"] == WORD and n["role"] in BUTTONS and "node.click" in n["actions"]), None)


def wait_for_tree(take, timeout):
    """Walk the tree with `take` until one walk passes every check, or until
    `timeout`; returns the last walk and its checks either way. The window
    fills its tree in over its first frames, which take as long as the
    machine needs, so a walk that finds it unfinished is taken again. One
    walk must hold everything: passes are not collected across walks."""
    end = time.monotonic() + timeout
    while True:
        nodes = take()
        checks = judge(nodes)
        if all(ok for _, ok, _ in checks) or time.monotonic() > end:
            return nodes, checks
        time.sleep(0.1)


def without(nodes, name):
    """The walk as if the node `name` and everything in it were missing."""
    return [n for n in nodes if n["name"] != name and name not in n["path"]]


def selected(app):
    """Whether WORD is selected now (None: it is not in the tree)."""
    t = word_node(tree(app))
    return t["selected"] if t else None


def wait_selected(app, timeout):
    end = time.monotonic() + timeout
    while True:
        now = selected(app)
        if now or time.monotonic() > end:
            return now
        time.sleep(0.1)


def main():
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    binary, out_path = sys.argv[1], sys.argv[2]
    checks = []

    def check(name, ok, detail):
        checks.append({"name": name, "pass": bool(ok), "detail": detail})
        print(("PASS " if ok else "FAIL ") + name + ": " + json.dumps(detail, ensure_ascii=False))

    proc = subprocess.Popen([binary])
    try:
        app = find_app(20)
        check("app_on_accessibility_bus", app is not None, {"name": APP})
        if app is None:
            raise SystemExit
        nodes, found = wait_for_tree(lambda: tree(app), TREE_TIMEOUT)
        for c in found:
            check(*c)
        # Negative controls: the wait must not pass a tree that never gets
        # its drawing area, or one button, however long it looks.
        for gone, fails in (("Drawing area", "drawing_area"), ("Zoom in", "header_bar_controls")):
            _, broken = wait_for_tree(lambda: without(tree(app), gone), CONTROL_TIMEOUT)
            failed = [name for name, ok, _ in broken if not ok]
            check("control_missing_" + fails, fails in failed, {"without": gone, "failed": failed})

        target = word_node(nodes)
        # Negative control: unclicked, the same wait sees no selection.
        before = wait_selected(app, CONTROL_TIMEOUT) if target else None
        clicked = False
        after = None
        if target:
            ai = target["obj"].get_action_iface()
            idx = action_names(ai).index("node.click")
            clicked = bool(ai.do_action(idx))
            after = wait_selected(app, 5)
        check("click_word_changes_state", clicked and before is False and after is True,
              {"word": WORD, "action": "node.click", "selected_before": before,
               "selected_after": after, "action_returned": clicked})
        summary = {"nodes": len(nodes), "area_nodes": len(drawn(nodes))}
    except SystemExit:
        summary = {}
    finally:
        proc.terminate()
        try:
            proc.wait(5)
        except subprocess.TimeoutExpired:
            proc.kill()
    ok = bool(checks) and all(c["pass"] for c in checks)
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump({"check": "a11y", "target": "linux-gtk4 AT-SPI", "pass": ok,
                   "failures": [c["name"] for c in checks if not c["pass"]],
                   "summary": summary, "checks": checks},
                  f, indent=1, ensure_ascii=False)
    print(f"a11y: wrote {out_path} ({'PASS' if ok else 'FAIL'})")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
