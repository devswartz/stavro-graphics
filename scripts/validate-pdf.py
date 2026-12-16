#!/usr/bin/env python3
"""Validate a Stavro Graphics print sheet by reopening it with poppler.

usage: validate-pdf.py <file.pdf> <placements.json>

Page 1 is the M0 sheet; page 2 is the M4 path gallery, which must be vector
(no images) and match assets/reference/m4-gallery.png within the tolerances
below. Page 3 is the M5 image board: it must hold images with soft masks
(/SMask: the photo's masks, fades and shadows) and match
assets/reference/m5-board.png. `placements.json` is the single JSON line `stavro-graphics-demo
--export-pdf` prints (page size, the upper/lower sample regions and the
gallery and board regions in points). Needs pdfinfo, pdffonts, pdftotext, pdftoppm and
pdfimages on PATH. Exit status is non-zero
on any failed check; every check prints a line.
"""
import json
import os
import struct
import subprocess
import sys
import unicodedata
import zlib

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
# Page 2 (M4 gallery): titles it must contain, and the comparison with the
# Skia raster reference. The PDF goes through poppler's own rasterizer and
# font hinting, so text and antialiased edges differ by a few levels; a
# missing or moved shape changes thousands of pixels. Measured on Linux
# (poppler 25): mean 1.8, strong share 1.3%.
GALLERY_TEXT = [
    "M4 · Vector paths", "Shapes and arcs", "Bézier curves", "Fill rules",
    "Joins, caps, dashes", "Gradients", "Rotation", "Nested transforms and clips",
    "M0 glyphs, slur and crescendo", "Plan",
]
REFERENCE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "reference", "m4-gallery.png")
GALLERY_MEAN = 4.0  # mean absolute channel difference, 0-255
GALLERY_STRONG = 48  # a pixel differs strongly when any channel differs by more
GALLERY_STRONG_SHARE = 0.04

# Page 3 (M5 board): text it must contain (the board title is checked in
# parts: "offscreen" is set with an ff ligature poppler cannot map back).
BOARD_TEXT = [
    "M5 · Images and", "Photo: crop, scale, mask, fade", "Evening light over still water",
    "translucent text over a masked, faded photo", "Image mask, blend, gradients, shadows",
    "Cached page: moving layer (Y), thumbnail, annotations (W)", "Evening Hymn",
]
BOARD_REFERENCE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "reference", "m5-board.png")
BOARD_DPI = 96  # the reference is the board at 4/3 pixels per unit (point)
# Masked and shadowed layers are rasterized by SkPDF (at its raster DPI) and
# resampled by poppler, and the photo is resampled once more, so soft edges
# and image detail differ by a few levels; a missing mask, fade or shadow
# changes far more. Measured on Linux (poppler 25): see the check line.
BOARD_MEAN = 4.0
BOARD_STRONG_SHARE = 0.03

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


def ppm(pdf, *args):
    return ppm_bytes(run("pdftoppm", "-r", str(72 * SCALE), "-singlefile", *args, pdf))


def png_rgb(path):
    """Decode an 8-bit RGB/RGBA non-interlaced PNG to (w, h, RGB bytes)."""
    data = open(path, "rb").read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", path
    i, idat = 8, b""
    while i < len(data):
        n, kind = struct.unpack(">I4s", data[i : i + 8])
        body = data[i + 8 : i + 8 + n]
        if kind == b"IHDR":
            w, h, depth, color, _, _, interlace = struct.unpack(">IIBBBBB", body)
            assert depth == 8 and color in (2, 6) and interlace == 0, (depth, color, interlace)
        elif kind == b"IDAT":
            idat += body
        i += 12 + n
    bpp = 4 if color == 6 else 3
    raw, stride = zlib.decompress(idat), w * bpp
    out, prev, pos = bytearray(), bytearray(stride), 0
    for _ in range(h):
        f, line = raw[pos], bytearray(raw[pos + 1 : pos + 1 + stride])
        pos += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                c = prev[x - bpp] if x >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        if bpp == 4:
            for x in range(0, stride, 4):
                out += line[x : x + 3]
        else:
            out += line
    return w, h, bytes(out)


def check_gallery(pdf, plan):
    """Page 2: vector only, its titles as text, the reference look, and
    nothing outside the gallery region."""
    images = run("pdfimages", "-list", "-f", "2", "-l", "2", pdf).decode().splitlines()[2:]
    check(not [r for r in images if r.strip()], f"page 2 has no images ({len(images)} listed): paths are vectors")
    text = " ".join(unicodedata.normalize("NFC", run("pdftotext", "-f", "2", "-l", "2", pdf, "-").decode()).split())
    for phrase in GALLERY_TEXT:
        check(phrase in text, f"page 2 text {phrase!r}")
    x, y, w, h = plan["gallery"]
    s = plan["gallery_scale"]
    ref = png_rgb(REFERENCE)
    check((ref[0], ref[1]) == (round(w / s), round(h / s)), f"reference is {ref[0]} x {ref[1]}, gallery {w / s} x {h / s} units")
    # Render at 72/s dpi so one gallery unit is one pixel, cropped to the card.
    data = run("pdftoppm", "-f", "2", "-l", "2", "-singlefile", "-r", repr(72 / s),
               "-x", str(round(x / s)), "-y", str(round(y / s)), "-W", str(ref[0]), "-H", str(ref[1]), pdf)
    got = ppm_bytes(data)
    check((got[0], got[1]) == (ref[0], ref[1]), f"page 2 crop is {got[0]} x {got[1]}")
    a, b = got[2], ref[2]
    total = strong = 0
    for i in range(0, min(len(a), len(b)), 3):
        d0, d1, d2 = abs(a[i] - b[i]), abs(a[i + 1] - b[i + 1]), abs(a[i + 2] - b[i + 2])
        total += d0 + d1 + d2
        strong += max(d0, d1, d2) > GALLERY_STRONG
    n = ref[0] * ref[1]
    mean, share = total / (3 * n), strong / n
    check(mean <= GALLERY_MEAN, f"page 2 gallery vs reference: mean difference {mean:.2f} (max {GALLERY_MEAN})")
    check(share <= GALLERY_STRONG_SHARE, f"page 2 gallery vs reference: {share:.2%} strongly differing pixels (max {GALLERY_STRONG_SHARE:.0%})")
    img = ppm(pdf, "-f", "2", "-l", "2")
    white = lambda r, g, b: r > 250 and g > 250 and b > 250
    not_white = lambda r, g, b: not white(r, g, b)
    pad = (x - 2, y - 2, w + 4, h + 4)
    outside = count(img, (0, 0, 612, 792), not_white) - count(img, pad, not_white)
    check(outside == 0, f"page 2: nothing printed outside the gallery ({outside} stray pixels)")
    inside = count(img, (x, y, w, h), lambda r, g, b: r < 120 and g < 120 and b < 130)
    check(inside > 0.01 * w * h * SCALE * SCALE, f"page 2 gallery has ink ({inside} dark pixels)")


def check_board(pdf, plan):
    """Page 3: images with soft masks, its labels as text, the reference
    look, and nothing outside the board region."""
    rows = [r.split() for r in run("pdfimages", "-list", "-f", "3", "-l", "3", pdf).decode().splitlines()[2:] if r.strip()]
    kinds = [r[2] for r in rows]
    check(kinds.count("image") >= 2, f"page 3 has images ({kinds.count('image')})")
    check(kinds.count("smask") >= 2, f"page 3 has soft masks (/SMask: {kinds.count('smask')})")
    text = " ".join(unicodedata.normalize("NFC", run("pdftotext", "-f", "3", "-l", "3", pdf, "-").decode()).split())
    for phrase in BOARD_TEXT:
        check(phrase in text, f"page 3 text {phrase!r}")
    x, y, w, h = plan["board"]
    k = BOARD_DPI / 72
    ref = png_rgb(BOARD_REFERENCE)
    check((ref[0], ref[1]) == (round(w * k), round(h * k)), f"reference is {ref[0]} x {ref[1]}, board {w * k} x {h * k} px")
    data = run("pdftoppm", "-f", "3", "-l", "3", "-singlefile", "-r", str(BOARD_DPI),
               "-x", str(round(x * k)), "-y", str(round(y * k)), "-W", str(ref[0]), "-H", str(ref[1]), pdf)
    got = ppm_bytes(data)
    check((got[0], got[1]) == (ref[0], ref[1]), f"page 3 crop is {got[0]} x {got[1]}")
    a, b = got[2], ref[2]
    total = strong = 0
    for i in range(0, min(len(a), len(b)), 3):
        d0, d1, d2 = abs(a[i] - b[i]), abs(a[i + 1] - b[i + 1]), abs(a[i + 2] - b[i + 2])
        total += d0 + d1 + d2
        strong += max(d0, d1, d2) > GALLERY_STRONG
    n = ref[0] * ref[1]
    mean, share = total / (3 * n), strong / n
    check(mean <= BOARD_MEAN, f"page 3 board vs reference: mean difference {mean:.2f} (max {BOARD_MEAN})")
    check(share <= BOARD_STRONG_SHARE, f"page 3 board vs reference: {share:.2%} strongly differing pixels (max {BOARD_STRONG_SHARE:.0%})")
    img = ppm(pdf, "-f", "3", "-l", "3")
    white = lambda r, g, b: r > 250 and g > 250 and b > 250
    not_white = lambda r, g, b: not white(r, g, b)
    outside = count(img, (0, 0, 612, 792), not_white) - count(img, (x - 2, y - 2, w + 4, h + 4), not_white)
    check(outside == 0, f"page 3: nothing printed outside the board ({outside} stray pixels)")


def ppm_bytes(data):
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
    check("Pages:           3" in info, "three pages (M0 sheet, M4 gallery, M5 board)")
    check("612 x 792 pts (letter)" in info, "page is US Letter, 612 x 792 pt")

    fonts = run("pdffonts", pdf).decode().splitlines()[2:]
    for name in FONTS:
        rows = [f for f in fonts if name in f.split()[0]]
        check(bool(rows) and all(" yes " in r for r in rows), f"font {name} embedded")

    text = unicodedata.normalize("NFC", run("pdftotext", "-f", "1", "-l", "1", pdf, "-").decode())
    flat = " ".join(text.split())
    for phrase in EXPECTED:
        n = flat.count(phrase)
        check(n == 2, f"text {phrase!r} appears once per sample (found {n})")

    img = ppm(pdf, "-f", "1", "-l", "1")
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

    check_gallery(pdf, plan)
    check_board(pdf, plan)

    if failures:
        print(f"{len(failures)} check(s) failed")
        sys.exit(1)
    print("PDF validation passed")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
