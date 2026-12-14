# Opaque 1024x1024 RGB app icon (no alpha channel): paper, a five-line staff,
# a filled notehead with stem, in the demo's ink and accent colours.
import struct, sys, zlib
N = 1024
paper, ink, accent, desk = (250, 248, 242), (24, 24, 28), (178, 34, 52), (226, 224, 220)
px = [[desk] * N for _ in range(N)]
def rect(x0, y0, x1, y1, c):
    for y in range(max(0, y0), min(N, y1)):
        row = px[y]
        for x in range(max(0, x0), min(N, x1)):
            row[x] = c
rect(96, 96, 928, 928, paper)
top, gap = 352, 80
for i in range(5):
    y = top + i * gap
    rect(176, y - 6, 848, y + 6, ink)
# notehead: tilted ellipse centred on the third space, stem up on the right
cx, cy, a, b = 470, top + 2 * gap + gap // 2, 62, 42
import math
t = math.radians(-20)
for y in range(cy - 80, cy + 80):
    for x in range(cx - 90, cx + 90):
        dx, dy = x - cx, y - cy
        u = dx * math.cos(t) + dy * math.sin(t)
        v = -dx * math.sin(t) + dy * math.cos(t)
        if (u / a) ** 2 + (v / b) ** 2 <= 1:
            px[y][x] = ink
rect(cx + 50, cy - 300, cx + 64, cy - 8, ink)
rect(616, 240, 848, 264, accent)  # selection underline accent
raw = b"".join(b"\x00" + bytes(v for p in row for v in p) for row in px)
def chunk(t, d):
    c = t + d
    return struct.pack(">I", len(d)) + c + struct.pack(">I", zlib.crc32(c) & 0xFFFFFFFF)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 2, 0, 0, 0)) \
    + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
open(sys.argv[1], "wb").write(png)
