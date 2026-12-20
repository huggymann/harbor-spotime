#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Draw the launcher icons (icons/<size>/harbour-spotime.png): a blue rounded square with a music
note over a small sea line. Needs Pillow. Run from anywhere."""
import math
import os
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SIZES = (86, 108, 128, 172)
SCALE = 4  # draw big, then downscale for smooth edges


def draw(size):
    s = size * SCALE
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    pad = s * 0.04
    # deep-blue rounded square (not a circle, not green: nothing like Spotify's mark)
    d.rounded_rectangle((pad, pad, s - pad, s - pad), radius=s * 0.22, fill=(28, 74, 140, 255))
    white = (255, 255, 255, 255)
    # an eighth note: tilted head, stem, flag
    hx, hy, hr = s * 0.42, s * 0.60, s * 0.095
    d.ellipse((hx - hr * 1.25, hy - hr, hx + hr * 1.25, hy + hr), fill=white)
    stem_w = s * 0.045
    sx = hx + hr * 1.25 - stem_w
    d.rectangle((sx, s * 0.20, sx + stem_w, hy), fill=white)
    flag = [(sx + stem_w, s * 0.20), (sx + s * 0.20, s * 0.30), (sx + s * 0.17, s * 0.40),
            (sx + stem_w, s * 0.31)]
    d.polygon(flag, fill=white)
    # sea line
    pts = []
    for k in range(0, 101):
        x = s * 0.16 + k / 100 * s * 0.68
        y = s * 0.80 + math.sin(k / 100 * 4 * math.pi) * s * 0.025
        pts.append((x, y))
    d.line(pts, fill=(140, 200, 255, 255), width=int(s * 0.04))
    return img.resize((size, size), Image.LANCZOS)


for size in SIZES:
    out = os.path.join(ROOT, "icons", f"{size}x{size}")
    os.makedirs(out, exist_ok=True)
    draw(size).save(os.path.join(out, "harbour-spotime.png"))
    print(os.path.join(out, "harbour-spotime.png"))
