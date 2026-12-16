#!/usr/bin/env python3
"""Validate a Stavro Graphics M0 print sheet by reopening it with poppler.

usage: validate-pdf.py <file.pdf> <placements.json>

`placements.json` is the single JSON line `stavro-graphics-demo --export-pdf`
prints (page size and the upper/lower sample regions in points). Needs
pdfinfo, pdffonts, pdftotext and pdftoppm on PATH. Exit status is non-zero
on any failed check; every check prints a line.
"""
import json
import subprocess
import sys
import unicodedata

# Check lines quote Korean and accented text; Windows pipes default to a legacy code page.
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
sys.stderr.reconfigure(encoding="utf-8", errors="replace")

CREAM = (255, 253, 248)
# Text the chart must contain, once per sample (so exactly twice per sheet).
# Words with fl/ff ligatures are avoided: poppler cannot map ligature glyphs
# back to text (see docs/KNOWN-GAPS.md).
EXPECTED = [
    "Lamp at the Window",
    "An original chart written for Stavro Graphics",
    "Sing it slowly at the start, as if the house were still asleep, and let the room grow on the second verse.",
    "Everyone joins on the chorus.",
    "Verse",
    "Chorus",
    "Morning light on the kitchen",
    "Cantaré con júbilo, ¡qué alegría, Señor!",
    "Sing it out, sing it loud and long,",
    "주님의 사랑 노래해",
    "Every road we walk comes back to the table, where the lamp is lit for all",
]
FONTS = ["NotoSans-Regular", "NotoSans-Bold", "NotoSansItalic-Italic", "NotoSansKR-Regular", "Bravura"]
SCALE = 2  # render at 144 dpi: two pixels per point

failures = []


def check(ok, what):
    print(("ok    " if ok else "FAIL  ") + what)
    if not ok:
        failures.append(what)


def run(*cmd):
    out = subprocess.run(cmd, capture_output=True)
    if out.returncode != 0:
        print(f"FAIL  {cmd[0]} exited {out.returncode}: {out.stderr.decode(errors='replace')}")
        sys.exit(1)
    return out.stdout


def ppm(pdf):
    data = run("pdftoppm", "-r", str(72 * SCALE), "-singlefile", pdf)
    fields, i = [], 0
    while len(fields) < 4:
        while data[i : i + 1].isspace():
            i += 1
        j = i
        while not data[j : j + 1].isspace():
            j += 1
        fields.append(data[i:j])
        i = j
    assert fields[0] == b"P6", fields
    return int(fields[1]), int(fields[2]), data[i + 1 :]


def count(img, region, pred):
    w, h, px = img
    x0, y0, rw, rh = (int(round(v * SCALE)) for v in region)
    n = 0
    for y in range(max(y0, 0), min(y0 + rh, h)):
        row = y * w * 3
        for x in range(max(x0, 0), min(x0 + rw, w)):
            i = row + x * 3
            n += pred(px[i], px[i + 1], px[i + 2])
    return n


def main(pdf, placements):
    plan = json.load(open(placements, encoding="utf-8"))
    info = run("pdfinfo", pdf).decode()
    check("Pages:           1" in info, "one page")
    check("612 x 792 pts (letter)" in info, "page is US Letter, 612 x 792 pt")

    fonts = run("pdffonts", pdf).decode().splitlines()[2:]
    for name in FONTS:
        rows = [f for f in fonts if name in f.split()[0]]
        check(bool(rows) and all(" yes " in r for r in rows), f"font {name} embedded")

    text = unicodedata.normalize("NFC", run("pdftotext", pdf, "-").decode())
    flat = " ".join(text.split())
    for phrase in EXPECTED:
        n = flat.count(phrase)
        check(n == 2, f"text {phrase!r} appears once per sample (found {n})")

    img = ppm(pdf)
    check((img[0], img[1]) == (612 * SCALE, 792 * SCALE), "raster size matches the page")
    upper, lower = plan["upper"], plan["lower"]
    paper = lambda r, g, b: abs(r - CREAM[0]) < 8 and abs(g - CREAM[1]) < 8 and abs(b - CREAM[2]) < 8
    white = lambda r, g, b: r > 250 and g > 250 and b > 250
    ink = lambda r, g, b: r < 120 and g < 120 and b < 130
    # The translucent highlight over cream paper is warm and light; the rule
    # (also warm) is much darker, so a high red channel separates them.
    highlight = lambda r, g, b: r > 225 and r - b > 45 and g < 235
    for name, region in (("upper", upper), ("lower", lower)):
        area = region[2] * region[3] * SCALE * SCALE
        p = count(img, region, paper)
        i = count(img, region, ink)
        check(p > 0.8 * area, f"{name} region is printed page ({p / area:.0%} paper)")
        check(i > 0.01 * area, f"{name} region has ink ({i} dark pixels)")
    hu, hl = count(img, upper, highlight), count(img, lower, highlight)
    check(hu == 0, f"no selection highlight in the upper region (found {hu})")
    check(hl > 500, f"selection highlight in the lower region ({hl} pixels)")
    # Nothing is printed outside the two samples (allowing 2 pt of antialiasing).
    pad = lambda r: (r[0] - 2, r[1] - 2, r[2] + 4, r[3] + 4)
    not_white = lambda r, g, b: not white(r, g, b)
    outside = count(img, (0, 0, 612, 792), not_white) - sum(
        count(img, pad(rg), not_white) for rg in (upper, lower)
    )
    check(outside == 0, f"nothing printed outside the samples ({outside} stray pixels)")

    if failures:
        print(f"{len(failures)} check(s) failed")
        sys.exit(1)
    print("PDF validation passed")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
