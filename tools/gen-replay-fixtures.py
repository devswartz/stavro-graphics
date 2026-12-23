#!/usr/bin/env python3
"""Write the M1 replay fixtures in assets/replay/ (format: chart/src/replay.rs).

Coordinates are view units for an 816 x 640 view showing the chart laid out
768 wide at 100% (page origin at 24, 24). Times are milliseconds. Samples
between two 16 ms frames are the coalesced burst a host delivers together.
Run again after changing it; then regenerate the expected *.ink.json files
with `stavro-graphics-demo --replay-bless assets/replay`.
"""
import math
import os

OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "replay")


def f(v):
    s = f"{v:.3f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


class Script:
    def __init__(self, header):
        self.lines = [f"# {h}" for h in header]

    def comment(self, text):
        self.lines.append(f"# {text}")

    def ptr(self, id, kind, phase, x, y, ms, p=None, tilt=None, eraser=False):
        line = f"pointer {id} {kind} {phase} {f(x)} {f(y)} {f(ms)}"
        if p is not None:
            line += f" p={f(p)}"
        if tilt is not None:
            line += f" tilt={f(tilt[0])},{f(tilt[1])}"
        if eraser:
            line += " eraser"
        self.lines.append(line)

    def raw(self, line):
        self.lines.append(line)

    def write(self, name):
        with open(os.path.join(OUT, name), "w", newline="\n") as fh:
            fh.write("\n".join(self.lines) + "\n")


def pen():
    s = Script([
        "Pen path: pressure and tilt reported. Select tool, so only the pen inks.",
        "1. A fast circle: radius 120 in 120 ms (about 6300 units/s), a",
        "   240 Hz coalesced burst per 16 ms frame and predicted points after",
        "   each frame. Pressure follows the angle.",
        "2. A tap: down and up at one point, leaves a dot.",
        "3. A pressure ramp 0 -> 1 along a straight line.",
        "4. A stroke cancelled by the OS: leaves nothing.",
        "5. A stroke lifted outside the view (captured): kept, ends outside.",
        "6. Zoom to 125% (Z) and draw again: stored in page units.",
    ])
    cx, cy, r = 300.0, 380.0, 120.0
    t0 = 1000.0
    n = 60
    for i in range(n + 1):
        a = 2 * math.pi * i / n
        x, y = cx + r * math.cos(a), cy + r * math.sin(a)
        ms = t0 + i * 2.0
        p = 0.2 + 0.7 * (0.5 + 0.5 * math.sin(a))
        phase = "down" if i == 0 else ("up" if i == n else "move")
        s.ptr(2, "pen", phase, x, y, ms, p=p, tilt=(1.1, a % (2 * math.pi)))
        if i % 8 == 7 and i < n:
            # End of a frame: the OS's prediction of the next 2 samples.
            pts = []
            for k in (1, 2):
                b = 2 * math.pi * (i + k) / n
                pts.append(f"{f(cx + r * math.cos(b))},{f(cy + r * math.sin(b))}")
            s.raw(f"predict 2 {f(ms)} " + " ".join(pts))
    s.comment("tap")
    s.ptr(2, "pen", "down", 560, 300, 1300, p=0.6)
    s.ptr(2, "pen", "up", 560, 300, 1340, p=0.6)
    s.comment("pressure ramp")
    for i in range(21):
        phase = "down" if i == 0 else ("up" if i == 20 else "move")
        s.ptr(2, "pen", phase, 480 + 12 * i, 560, 1500 + 8 * i, p=i / 20)
    s.comment("cancelled by the OS")
    s.ptr(2, "pen", "down", 600, 420, 1800, p=0.5)
    s.ptr(2, "pen", "move", 620, 430, 1808, p=0.5)
    s.ptr(2, "pen", "cancel", 640, 440, 1816)
    s.comment("lifted outside the view: the captured stroke follows")
    for i, x in enumerate([700, 760, 800, 840, 900]):
        phase = "down" if i == 0 else ("up" if i == 4 else "move")
        s.ptr(2, "pen", phase, x, 200, 1900 + 8 * i, p=0.5)
    s.comment("125%: same page points")
    s.raw("key z 2100")
    for i in range(5):
        phase = "down" if i == 0 else ("up" if i == 4 else "move")
        s.ptr(2, "pen", phase, 100 + 20 * i, 120, 2200 + 8 * i, p=0.5)
    s.write("pen.txt")


def mouse():
    s = Script([
        "No-pen path (mouse): no pressure, uniform width. Uses the native",
        "controls: pen tool, colour, width, highlighter, eraser, undo.",
        "1. Pen stroke that leaves the view on the left and comes back.",
        "2. A click without moving: a dot.",
        "3. A stroke interrupted by focus loss (blur): cancelled.",
        "4. Highlighter stroke (under the text).",
        "5. Eraser across stroke 1, undo, redo, undo.",
        "6. Select tool: a click selects a word (M0 behaviour), a drag pans.",
    ])
    s.raw("control pen 10")
    s.raw("control color 24,84,160 11")
    s.raw("control width 4 12")
    xs = [200, 120, 40, -30, -80, -30, 60, 150, 240]
    for i, x in enumerate(xs):
        phase = "down" if i == 0 else ("up" if i == len(xs) - 1 else "move")
        s.ptr(0, "mouse", phase, x, 300 + 10 * i, 100 + 8 * i)
    s.comment("click: dot")
    s.ptr(0, "mouse", "down", 400, 500, 300)
    s.ptr(0, "mouse", "up", 400, 500, 380)
    s.comment("focus loss mid-stroke")
    s.ptr(0, "mouse", "down", 500, 500, 400)
    s.ptr(0, "mouse", "move", 540, 510, 408)
    s.raw("blur 420")
    s.ptr(0, "mouse", "move", 560, 520, 430)
    s.ptr(0, "mouse", "up", 560, 520, 440)
    s.comment("highlighter")
    s.raw("control highlighter 500")
    for i in range(6):
        phase = "down" if i == 0 else ("up" if i == 5 else "move")
        s.ptr(0, "mouse", phase, 60 + 40 * i, 150, 510 + 8 * i)
    s.comment("eraser across stroke 1, then undo/redo")
    s.raw("control eraser 600")
    for i in range(5):
        phase = "down" if i == 0 else ("up" if i == 4 else "move")
        s.ptr(0, "mouse", phase, 160 + 5 * i, 280 + 15 * i, 610 + 8 * i)
    s.raw("control undo 700")
    s.raw("control redo 701")
    s.raw("control undo 702")
    s.comment("select tool: drag pans, click is M0 selection")
    s.raw("control select 800")
    s.ptr(0, "mouse", "down", 600, 600, 810)
    s.ptr(0, "mouse", "move", 610, 600, 818)
    s.ptr(0, "mouse", "move", 620, 604, 826)
    s.ptr(0, "mouse", "up", 620, 604, 834)
    s.write("mouse.txt")


def touch():
    s = Script([
        "Touch path: no pressure. Pen tool selected.",
        "1. One-finger stroke: inks.",
        "2. A second finger lands mid-stroke: the stroke is dropped (a gesture).",
        "3. A finger is inking when the pen lands: the finger was a palm.",
        "4. After a pen was seen, touch no longer inks (palm rejection); a",
        "   one-finger drag pans instead.",
    ])
    s.raw("control pen 10")
    for i in range(6):
        phase = "down" if i == 0 else ("up" if i == 5 else "move")
        s.ptr(11, "touch", phase, 150 + 20 * i, 450, 100 + 8 * i)
    s.comment("second contact")
    s.ptr(12, "touch", "down", 150, 520, 200)
    s.ptr(12, "touch", "move", 170, 522, 208)
    s.ptr(13, "touch", "down", 300, 520, 212)
    s.ptr(12, "touch", "move", 190, 524, 216)
    s.ptr(13, "touch", "move", 320, 522, 216)
    s.ptr(12, "touch", "up", 200, 524, 224)
    s.ptr(13, "touch", "up", 330, 522, 224)
    s.comment("palm while the pen lands")
    s.ptr(14, "touch", "down", 500, 560, 300)
    s.ptr(14, "touch", "move", 505, 562, 308)
    s.ptr(3, "pen", "down", 450, 400, 310, p=0.4)
    s.ptr(14, "touch", "move", 510, 564, 314)
    s.ptr(3, "pen", "move", 480, 410, 318, p=0.6)
    s.ptr(3, "pen", "up", 500, 420, 326, p=0.6)
    s.ptr(14, "touch", "up", 512, 566, 330)
    s.comment("palm rule: touch now pans")
    s.ptr(15, "touch", "down", 400, 300, 400)
    s.ptr(15, "touch", "move", 410, 300, 408)
    s.ptr(15, "touch", "move", 420, 310, 416)
    s.ptr(15, "touch", "up", 420, 310, 424)
    s.write("touch.txt")


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    pen()
    mouse()
    touch()
