#!/usr/bin/env python3
"""Draws the disk image's window background: background.png and background@2x.png.

Run after a change here (needs Pillow); the pictures are committed, so building a .dmg does not.
Light, because Finder writes the icons' names in black over a picture.
"""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
FONTS = HERE.parent.parent / "assets" / "fonts"
# The window's content, in points; settings.py places the icons on it.
W, H = 660, 408
# A player's Finder may show its tab, path and status bars in this window too (all off by default):
# they take about 124 points with the title bar's, so nothing is drawn below H - 124.
ICON_Y = 106
PAPER, AMBER, INK, DIM = (244, 241, 236), (255, 154, 77), (38, 36, 40), (112, 107, 102)
OVERSAMPLE = 4


def draw(scale: int) -> Image.Image:
    k = scale * OVERSAMPLE
    picture = Image.new("RGB", (W * k, H * k), PAPER)
    d = ImageDraw.Draw(picture)

    # The arrow from the app to the Applications folder: a rounded shaft and a rounded head.
    def stroke(points, width):
        d.line([(x * k, y * k) for x, y in points], fill=AMBER, width=width * k, joint="curve")
        for x, y in points:
            r = width * k / 2
            d.ellipse([x * k - r, y * k - r, x * k + r, y * k + r], fill=AMBER)

    stroke([(282, ICON_Y), (374, ICON_Y)], 8)
    stroke([(354, ICON_Y - 20), (376, ICON_Y), (354, ICON_Y + 20)], 8)

    def line(y, text, face, size, colour):
        font = ImageFont.truetype(str(FONTS / face), size * k)
        d.text((W * k / 2, y * k), text, font=font, fill=colour, anchor="mm")

    line(220, "Drag Mors onto Applications", "Onest-semibold.ttf", 17, INK)
    line(248, "If macOS blocks the first start, open System Settings →", "Onest-regular.ttf", 12, DIM)
    line(265, "Privacy & Security and press Open Anyway.", "Onest-regular.ttf", 12, DIM)
    return picture.resize((W * scale, H * scale), Image.LANCZOS)


if __name__ == "__main__":
    draw(1).save(HERE / "background.png", optimize=True)
    draw(2).save(HERE / "background@2x.png", optimize=True)
