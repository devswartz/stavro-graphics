#!/usr/bin/env python3
"""Generate assets/images/lake.png, the M5 demo photo.

A procedural landscape (sky, sun, hills, pines, a lake with reflections and
a little grain) drawn from numbers only, so the asset has no third-party
license: it is part of this repository. Deterministic: the same numpy
version writes the same bytes. Needs numpy and Pillow.

    python3 tools/gen-m5-photo.py assets/images/lake.png
"""
import sys

import numpy as np
from PIL import Image

W, H = 480, 320
HORIZON = 196
rng = np.random.default_rng(1505)

y, x = np.mgrid[0:H, 0:W].astype(np.float64)
img = np.zeros((H, W, 3))

# Sky: warm near the horizon, deep blue above.
t = np.clip(y / HORIZON, 0, 1)[..., None]
top = np.array([38, 78, 140.0])
low = np.array([246, 190, 132.0])
img[:] = top * (1 - t**1.4) + low * t**1.4

# Sun with a soft glow.
sx, sy = 330, 150
d = np.hypot(x - sx, y - sy)
glow = np.exp(-((d / 70) ** 2))[..., None]
img = img * (1 - 0.6 * glow) + np.array([255, 226, 170.0]) * 0.6 * glow
img[d < 20] = [255, 244, 214]

# Clouds: sums of soft blobs.
for _ in range(14):
    cx, cy = rng.uniform(0, W), rng.uniform(20, 120)
    rx, ry = rng.uniform(30, 80), rng.uniform(6, 14)
    a = np.exp(-(((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2))[..., None] * 0.5
    img = img * (1 - a) + np.array([250, 236, 228.0]) * a


def ridge(base, amp, freqs, phase):
    xs = np.arange(W, dtype=np.float64)
    h = np.full(W, float(base))
    for i, f in enumerate(freqs):
        h += amp / (i + 1) * np.sin(xs * f + phase * (i + 1))
    return h


def fill_below(h, color, shade):
    mask = y >= h[None, :]
    depth = np.clip((y - h[None, :]) / 60, 0, 1)[..., None]
    c = np.array(color, dtype=np.float64) * (1 - shade * depth)
    img[mask & (y < HORIZON)] = c[mask & (y < HORIZON)]


fill_below(ridge(150, 18, [0.011, 0.027, 0.06], 0.4), [118, 112, 150], 0.25)
fill_below(ridge(168, 14, [0.017, 0.041, 0.09], 1.7), [72, 92, 96], 0.35)

# Pines on the near shore.
for _ in range(38):
    px = rng.uniform(0, W)
    ph = rng.uniform(18, 46)
    base = HORIZON - rng.uniform(0, 4)
    inside = (y <= base) & (y >= base - ph) & (np.abs(x - px) <= (y - (base - ph)) * 0.28)
    img[inside] = [28 + rng.uniform(0, 12), 52 + rng.uniform(0, 14), 40]

# Lake: mirror the scene above the horizon, darken and ripple it.
for row in range(HORIZON, H):
    k = row - HORIZON
    src = HORIZON - 1 - k
    if src < 0:
        src = 0
    shift = (np.sin(np.arange(W) * 0.05 + k * 0.7) * (1 + k * 0.04)).astype(int)
    cols = np.clip(np.arange(W) + shift, 0, W - 1)
    fade = 0.55 + 0.25 * (k / (H - HORIZON))
    img[row] = img[src, cols] * (1 - fade) + np.array([26, 48, 72.0]) * fade
# A glint line under the sun.
glint = (np.abs(x - sx) < 14 - (y - HORIZON) * 0.08) & (y > HORIZON) & ((y.astype(int) % 5) < 2)
img[glint] = img[glint] * 0.4 + np.array([255, 230, 180.0]) * 0.6

# Fine grain.
img += rng.normal(0, 2.2, img.shape)
out = np.clip(np.round(img), 0, 255).astype(np.uint8)
Image.fromarray(out, "RGB").save(sys.argv[1], optimize=True)
