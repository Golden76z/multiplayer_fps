#!/usr/bin/env python3
"""Render maps/*.maze to top-down PNGs in preview/ for visual sanity-checking.

Usage:  python tools/preview_maps.py
Requires Pillow:  pip install pillow
"""
import glob
import os
import re

from PIL import Image, ImageDraw

CELL = 8
WALL = (58, 63, 75)      # buildings
FLOOR = (232, 224, 207)  # streets
SPAWN = (214, 69, 80)    # spawn points
BG = (24, 26, 32)


def parse(path):
    rows = []
    for line in open(path, encoding="utf-8"):
        m = re.match(r'\s*"([#.S]+)",?\s*$', line)
        if m:
            rows.append(m.group(1))
    return rows


def render(path, outdir):
    rows = parse(path)
    if not rows:
        print("skip (no rows):", path)
        return
    h, w = len(rows), len(rows[0])
    pad, title = 16, 28
    img = Image.new("RGB", (w * CELL + 2 * pad, h * CELL + 2 * pad + title), BG)
    d = ImageDraw.Draw(img)
    name = os.path.splitext(os.path.basename(path))[0]
    d.text((pad, 8), f"{name}  -  Rouen / Place Saint-Marc  ({w}x{h})", fill=(230, 230, 230))
    oy = pad + title
    for r, row in enumerate(rows):
        for c, ch in enumerate(row):
            x, y = pad + c * CELL, oy + r * CELL
            if ch == "#":
                d.rectangle([x, y, x + CELL - 1, y + CELL - 1], fill=WALL)
            else:
                d.rectangle([x, y, x + CELL - 1, y + CELL - 1], fill=FLOOR)
                if ch == "S":
                    cx, cy = x + CELL // 2, y + CELL // 2
                    d.ellipse([cx - 3, cy - 3, cx + 3, cy + 3], fill=SPAWN)
    out = os.path.join(outdir, name + ".png")
    img.save(out)
    print("wrote", out, f"{w}x{h}")


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    outdir = os.path.join(root, "preview")
    os.makedirs(outdir, exist_ok=True)
    for f in sorted(glob.glob(os.path.join(root, "maps", "level*.maze"))):
        render(f, outdir)


if __name__ == "__main__":
    main()
