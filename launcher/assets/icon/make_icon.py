"""Mors' app icon ("E2"): a single amber "M" in Unbounded Bold on graphite, the
same at every size. "MO / RS" (RS amber) stays the wordmark; `icon(px, small=False)` still draws it. macOS template: a 824 px rounded
square on a 1024 canvas. Run: python3 make_icon.py OUT_DIR  ->  OUT_DIR/Mors.iconset + PNG masters."""
import os, sys
from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
FONT = os.path.join(HERE, "..", "fonts", "Unbounded-Bold.ttf")
BG, INK, AMBER = (12, 12, 14), (236, 235, 232), (255, 154, 77)
SS = 4  # drawn 4x, brought down


def letters(d, cx, baseline, text, size, fill, spacing):
    """`text` centred on cx, its baseline at `baseline`, with tracking `spacing` (in em)."""
    f = ImageFont.truetype(FONT, size)
    widths = [f.getlength(c) for c in text]
    total = sum(widths) + spacing * size * (len(text) - 1)
    x = cx - total / 2
    for c, w in zip(text, widths):
        d.text((x, baseline), c, font=f, fill=fill, anchor="ls")
        x += w + spacing * size


def icon(px, small):
    n = 1024 * SS
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    body, off = 824 * SS, 100 * SS
    # A soft shadow under the plate, as macOS icons have.
    shadow = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    ImageDraw.Draw(shadow).rounded_rectangle((off, off + 12 * SS, off + body, off + body + 12 * SS), 185 * SS, fill=(0, 0, 0, 110))
    img.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(14 * SS)))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((off, off, off + body, off + body), 185 * SS, fill=BG)
    u = body / 100  # the drafts' 100-unit square
    cx = off + body / 2
    if small:
        letters(d, cx, off + 72 * u, "M", int(60 * u), AMBER, 0)
    else:
        letters(d, cx, off + 47 * u, "MO", int(35 * u), INK, -0.03)
        letters(d, cx, off + 83 * u, "RS", int(35 * u), AMBER, -0.03)
    return img.resize((px, px), Image.LANCZOS)


def full_icon(px):
    """The same icon for Windows: the plate fills the square (no macOS margin, no shadow)."""
    n = 1024 * SS
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((0, 0, n - 1, n - 1), 205 * SS, fill=BG)
    letters(d, n / 2, 72 * n / 100, "M", int(60 * n / 100), AMBER, 0)
    return img.resize((px, px), Image.LANCZOS)


def windows(out):
    """mors.ico (the launcher's .exe) and the game window's icon, which Mors itself sets."""
    sizes = (16, 20, 24, 32, 40, 48, 64, 128, 256)
    images = [full_icon(px) for px in sizes]
    images[-1].save(os.path.join(out, "mors.ico"), sizes=[(px, px) for px in sizes], append_images=images[:-1])
    full_icon(64).save(os.path.join(HERE, "..", "..", "..", "mod", "assets", "mors", "textures", "window_icon.png"))


def main(out):
    os.makedirs(out, exist_ok=True)
    s = os.path.join(out, "Mors.iconset")
    os.makedirs(s, exist_ok=True)
    for base in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            px = base * scale
            name = f"icon_{base}x{base}{'@2x' if scale == 2 else ''}.png"
            icon(px, small=True).save(os.path.join(s, name))
    icon(1024, True).save(os.path.join(out, "mors-icon-1024.png"))
    icon(1024, False).save(os.path.join(out, "mors-wordmark-1024.png"))
    windows(out)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else HERE)
