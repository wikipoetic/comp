"""Draws comp's achievement badge shapes (white, tinted in game per tier).

    python tools/badges/make-badges.py
Writes Themes/comp/Graphics/comp badge.png and comp badge locked.png.
"""
import math
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageChops

OUT = Path(__file__).resolve().parents[2] / "Themes" / "comp" / "Graphics"
S = 512  # drawn big, scaled to 256


def hexagon(cx, cy, r, rot=-90):
    return [(cx + r * math.cos(math.radians(60 * i + rot)), cy + r * math.sin(math.radians(60 * i + rot))) for i in range(6)]


def shape_mask(r, round_px):
    m = Image.new("L", (S, S), 0)
    ImageDraw.Draw(m).polygon(hexagon(S / 2, S / 2, r), fill=255)
    # rounded corners: blur and threshold
    m = m.filter(ImageFilter.GaussianBlur(round_px)).point(lambda v: 255 if v > 128 else 0)
    return m.filter(ImageFilter.GaussianBlur(1.2))


def vgrad(top, bottom):
    g = Image.new("L", (1, S))
    for y in range(S):
        g.putpixel((0, y), int(top + (bottom - top) * y / (S - 1)))
    return g.resize((S, S))


def badge():
    outer = shape_mask(236, 14)
    inner = shape_mask(196, 12)
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    # rim: bright metal gradient
    rim = Image.merge("RGBA", [vgrad(255, 170)] * 3 + [outer])
    img.alpha_composite(rim)
    # a thin dark groove between rim and face
    groove = shape_mask(204, 12)
    img.alpha_composite(Image.merge("RGBA", [Image.new("L", (S, S), 70)] * 3 + [groove]))
    # face: softer gradient, tint applies on top in game
    face = Image.merge("RGBA", [vgrad(235, 160)] * 3 + [inner])
    img.alpha_composite(face)
    # gloss on the upper half of the face
    gloss = Image.new("L", (S, S), 0)
    ImageDraw.Draw(gloss).ellipse((S * 0.12, -S * 0.42, S * 0.88, S * 0.5), fill=70)
    gloss = ImageChops.multiply(gloss, inner).filter(ImageFilter.GaussianBlur(6))
    img.alpha_composite(Image.merge("RGBA", [Image.new("L", (S, S), 255)] * 3 + [gloss]))
    # soft drop shadow below
    shadow = outer.filter(ImageFilter.GaussianBlur(14)).point(lambda v: int(v * 0.45))
    base = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    base.paste(Image.merge("RGBA", [Image.new("L", (S, S), 0)] * 3 + [shadow]), (0, 10))
    base.alpha_composite(img)
    return base.resize((256, 256), Image.LANCZOS)


def locked():
    outer = shape_mask(236, 14)
    inner = shape_mask(214, 12)
    ring = ImageChops.subtract(outer, inner)
    img = Image.merge("RGBA", [Image.new("L", (S, S), 255)] * 3 + [ring])
    fill = Image.merge("RGBA", [Image.new("L", (S, S), 255)] * 3 + [inner.point(lambda v: int(v * 0.12))])
    img.alpha_composite(fill)
    return img.resize((256, 256), Image.LANCZOS)


badge().save(OUT / "comp badge.png", optimize=True)
locked().save(OUT / "comp badge locked.png", optimize=True)
print("ok")
