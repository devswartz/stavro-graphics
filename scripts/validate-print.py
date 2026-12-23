#!/usr/bin/env python3
"""Validate the M9 print exports with an independent reader (poppler).

usage: validate-print.py <dir> [<report.json>]

<dir> is what `stavro-graphics-demo --print-check <dir>` (or the web / macOS
equivalent) saved: m9-letter.pdf, m9-a4.pdf, the overlay PDFs and the PNGs.
For each paper: pdfinfo (one page, page size in points), pdffonts (every
font embedded and subset, or Type 3 glyph outlines), pdfimages (exactly the
two documented raster regions in the page PDF, none in the overlay),
pdftotext (the page's text survives), pdftoppm at 144 dpi against the
144 dpi PNG export, and the 100 mm rule measured in pdftoppm rasters at
300 dpi (page and overlay) and in every PNG export. Needs pdfinfo,
pdffonts, pdfimages, pdftotext and pdftoppm on PATH; pure Python
otherwise (zlib PNG reader). Writes the measurements as JSON to
<report.json> if given. Exit status is non-zero on any failed check; every
check prints a line.
"""
import json
import os
import re
import struct
import subprocess
import sys
import tempfile
import zlib

sys.stdout.reconfigure(encoding="utf-8", errors="replace")

PAPERS = {"letter": (612.0, 792.0), "a4": (595.2755905511812, 841.8897637795276)}
# SkPDF writes the page size with few significant digits (A4 comes out as
# 595.25 x 842): a quarter point, 0.09 mm.
MEDIA_TOL_PT = 0.25
# The page origin (content top-left) in points per paper, and the rule's
# place in content points (chart/src/page.rs).
ORIGIN = {"letter": (45.0, 36.0), "a4": (36.6377952755906, 60.9448818897638)}
RULE_X, RULE_Y, RULE_MM = 0.0, 70.0, 100.0
RULE_TOL_PX = 1.0
RASTER_IMAGES = 2  # photo shadow layer, masked photo layer (documented)
# poppler (splash) against Skia at the same 144 dpi: different
# rasterizers, so antialiased edges differ; whole elements must not.
PDF_VS_PNG = {
    "letter": {"mean": 2.0, "strong": 48, "strong_share": 0.015, "block": 4, "block_max": 110},
    # SkPDF quantises the page to a quarter point (288 dpi raster scale), so
    # A4's MediaBox is 595.25 x 842 and the content lands ~0.075 pt (0.03 mm)
    # off the PNG's: every antialiased edge shifts by a third of a pixel.
    "a4": {"mean": 3.0, "strong": 48, "strong_share": 0.03, "block": 4, "block_max": 110},
}
EXPECTED_TEXT = [
    "Stavro Graphics · annotated page",
    "Print at Actual size (100%).",
    "100 mm",
    "Lamp at the Window · verse",
    "Cantaré con júbilo, ¡qué alegría, Señor!",
    "Stems join the noteheads at the SMuFL anchors",
    "120 BPM",
    "Vector: text (embedded font subsets), notation, rules, paths and ink.",
]

failures = []
report = {}


def check(ok, line):
    print(("ok    " if ok else "FAIL  ") + line)
    if not ok:
        failures.append(line)
    return ok


def run(*args):
    return subprocess.run(args, check=True, capture_output=True, text=True, encoding="utf-8", errors="replace").stdout


def read_png(path):
    """(width, height, channels, rows of bytes, dpi or None) for 8-bit RGB/RGBA PNGs."""
    data = open(path, "rb").read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", path
    at, idat, dpi = 8, b"", None
    while at < len(data):
        n, kind = struct.unpack(">I4s", data[at : at + 8])
        body = data[at + 8 : at + 8 + n]
        if kind == b"IHDR":
            w, h, depth, ctype = struct.unpack(">IIBB", body[:10])
            assert depth == 8 and ctype in (2, 6), f"{path}: unsupported PNG {depth}/{ctype}"
            ch = 3 if ctype == 2 else 4
        elif kind == b"IDAT":
            idat += body
        elif kind == b"pHYs":
            x, y, unit = struct.unpack(">IIB", body)
            if unit == 1:
                dpi = (x * 0.0254, y * 0.0254)
        at += 12 + n
    raw = zlib.decompress(idat)
    stride = w * ch
    rows, prev, i = [], bytearray(stride), 0
    for _ in range(h):
        f = raw[i]
        line = bytearray(raw[i + 1 : i + 1 + stride])
        i += 1 + stride
        for x in range(stride):
            a = line[x - ch] if x >= ch else 0
            b = prev[x]
            c = prev[x - ch] if x >= ch else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + ((a + b) >> 1)) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(bytes(line))
        prev = line
    return w, h, ch, rows, dpi


def rule_ticks(img, dpi, paper):
    """Darkness-weighted centres of the centimetre ticks, in a row 6.5 pt above the rule."""
    w, h, ch, rows, _ = img
    s = dpi / 72.0
    ox, oy = ORIGIN[paper]
    y = int((oy + RULE_Y - 6.5) * s)
    left = (ox + RULE_X - 3) * s
    right = (ox + RULE_X + RULE_MM / 25.4 * 72 + 3) * s
    row = rows[y]
    out, sm, ws = [], 0.0, 0.0
    for x in range(w):
        p = row[x * ch : x * ch + 3]
        d = 255 - min(p)
        if d > 12:
            sm += d * (x + 0.5)
            ws += d
        elif ws:
            out.append(sm / ws)
            sm = ws = 0.0
    if ws:
        out.append(sm / ws)
    return [t for t in out if left <= t <= right]


def measure_rule(img, dpi, paper, what):
    ticks = rule_ticks(img, dpi, paper)
    want = RULE_MM / 25.4 * dpi
    if not check(len(ticks) == 11, f"{what}: {len(ticks)} centimetre ticks at {dpi:g} dpi (want 11)"):
        return None
    got = ticks[-1] - ticks[0]
    check(abs(got - want) <= RULE_TOL_PX, f"{what}: rule {got:.2f} px = {got / dpi * 25.4:.3f} mm at {dpi:g} dpi (want {want:.2f} ± {RULE_TOL_PX})")
    return {"dpi": dpi, "px": got, "mm": got / dpi * 25.4}


def compare(a, b, what, t):
    aw, ah, ach, ar, _ = a
    bw, bh, bch, br, _ = b
    if not check((aw, ah) == (bw, bh), f"{what}: sizes {aw}x{ah} and {bw}x{bh}"):
        return None
    k = t["block"]
    total = strong = 0
    bsum = [[0.0] * (aw // k + 1) for _ in range((ah // k) + 1)]
    for y in range(ah):
        ra, rb = ar[y], br[y]
        brow = bsum[y // k]
        for x in range(aw):
            m = 0
            for c in range(3):
                d = ra[x * ach + c] - rb[x * bch + c]
                if d < 0:
                    d = -d
                total += d
                if d > m:
                    m = d
            if m > t["strong"]:
                strong += 1
            brow[x // k] += (ra[x * ach] + ra[x * ach + 1] + ra[x * ach + 2]) - (rb[x * bch] + rb[x * bch + 1] + rb[x * bch + 2])
    mean = total / (aw * ah * 3)
    share = strong / (aw * ah)
    bmax = max(abs(v) for row in bsum[: ah // k] for v in row[: aw // k]) / (3 * k * k)
    check(mean <= t["mean"], f"{what}: mean |Δ| {mean:.3f} (limit {t['mean']})")
    check(share <= t["strong_share"], f"{what}: {share * 100:.3f}% pixels differ by more than {t['strong']} (limit {t['strong_share'] * 100}%)")
    check(bmax <= t["block_max"], f"{what}: largest {k}x{k} block mean difference {bmax:.1f} (limit {t['block_max']})")
    return {"mean_abs_diff": mean, "strong_share": share, "block_max": bmax, "tolerance": t}


def pdf_facts(pdf, paper, images_expected):
    r = {}
    info = run("pdfinfo", pdf)
    pages = int(re.search(r"^Pages:\s+(\d+)", info, re.M).group(1))
    check(pages == 1, f"{os.path.basename(pdf)}: {pages} page(s)")
    m = re.search(r"^Page size:\s+([\d.]+) x ([\d.]+) pts", info, re.M)
    size = (float(m.group(1)), float(m.group(2)))
    want = PAPERS[paper]
    check(all(abs(a - b) <= MEDIA_TOL_PT for a, b in zip(size, want)),
          f"{os.path.basename(pdf)}: page {size[0]:g} x {size[1]:g} pt = {size[0] / 72 * 25.4:.2f} x {size[1] / 72 * 25.4:.2f} mm (want {want[0]:.2f} x {want[1]:.2f} ± {MEDIA_TOL_PT})")
    fonts = []
    for line in run("pdffonts", pdf).splitlines()[2:]:
        cols = line.split()
        # name, type (1-2 words), encoding, emb, sub, uni, id, gen
        name, emb, sub = cols[0], cols[-5], cols[-4]
        kind = " ".join(cols[1:-6])
        fonts.append({"name": name, "type": kind, "emb": emb, "sub": sub})
        ok = emb == "yes" and (sub == "yes" or kind == "Type 3")
        check(ok, f"{os.path.basename(pdf)}: font {name} ({kind}) embedded={emb} subset={sub}")
    check(len(fonts) > 0, f"{os.path.basename(pdf)}: {len(fonts)} fonts")
    imgs = []
    for line in run("pdfimages", "-list", pdf).splitlines()[2:]:
        c = line.split()
        imgs.append({"type": c[2], "px": [int(c[3]), int(c[4])], "ppi": [int(c[12]), int(c[13])]})
    images = [i for i in imgs if i["type"] == "image"]
    masks = [i for i in imgs if i["type"] == "smask"]
    check(len(images) == images_expected, f"{os.path.basename(pdf)}: {len(images)} raster image(s) {[i['px'] for i in images]} at {[i['ppi'] for i in images]} ppi, {len(masks)} soft mask(s) (want {images_expected})")
    r.update(pages=pages, page_pt=size, fonts=fonts, images=imgs)
    return r


def main():
    if len(sys.argv) not in (2, 3):
        print(__doc__)
        sys.exit(2)
    d = sys.argv[1]
    tmp = tempfile.mkdtemp()
    for paper in PAPERS:
        page = os.path.join(d, f"m9-{paper}.pdf")
        overlay = os.path.join(d, f"m9-overlay-{paper}.pdf")
        pr = report.setdefault(paper, {})
        pr["page_pdf"] = pdf_facts(page, paper, RASTER_IMAGES)
        pr["overlay_pdf"] = pdf_facts(overlay, paper, 0)
        text = run("pdftotext", "-layout", page, "-")
        flat = " ".join(text.split())
        for t in EXPECTED_TEXT:
            check(" ".join(t.split()) in flat, f"m9-{paper}.pdf: text {t!r}")
        # The rule in the PDF, rasterized by poppler at 300 dpi.
        for name, pdf in (("page", page), ("overlay", overlay)):
            out = os.path.join(tmp, f"{paper}-{name}-300")
            run("pdftoppm", "-r", "300", "-png", "-singlefile", pdf, out)
            pr[f"{name}_pdf_rule_300"] = measure_rule(read_png(out + ".png"), 300.0, paper, f"m9-{'overlay-' if name == 'overlay' else ''}{paper}.pdf via pdftoppm")
        # The PNG exports, and the PDF against the 144 dpi one.
        pngs = sorted(f for f in os.listdir(d) if re.fullmatch(rf"m9-{paper}-(\d+)dpi\.png", f))
        check(len(pngs) > 0, f"{paper}: {len(pngs)} PNG export(s)")
        for f in pngs:
            dpi = float(re.fullmatch(rf"m9-{paper}-(\d+)dpi\.png", f).group(1))
            img = read_png(os.path.join(d, f))
            want = tuple(round(v / 72 * dpi) for v in PAPERS[paper])
            check((img[0], img[1]) == want, f"{f}: {img[0]}x{img[1]} px (want {want[0]}x{want[1]})")
            check(img[4] is not None and abs(img[4][0] - dpi) < 0.05 and abs(img[4][1] - dpi) < 0.05, f"{f}: pHYs states {img[4]} dpi")
            pr[f"png_{int(dpi)}_rule"] = measure_rule(img, dpi, paper, f)
            if dpi == 144:
                out = os.path.join(tmp, f"{paper}-page-144")
                run("pdftoppm", "-r", "144", "-png", "-singlefile", page, out)
                pr["pdf_vs_png_144"] = compare(read_png(out + ".png"), img, f"m9-{paper}.pdf (pdftoppm 144 dpi) vs {f}", PDF_VS_PNG[paper])
    if len(sys.argv) == 3:
        with open(sys.argv[2], "w", encoding="utf-8") as fh:
            json.dump({"pass": not failures, "failures": failures, "papers": report}, fh, indent=1)
    if failures:
        print(f"{len(failures)} check(s) failed")
        sys.exit(1)
    print("all print checks passed")


main()
