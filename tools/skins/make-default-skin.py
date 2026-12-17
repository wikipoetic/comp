"""Makes comp's built-in skin: Themes/comp/Skins/Default.

It is an ordinary osu!-style skin folder (skin.ini + pictures); comp
imports it like any .osk, so the skin editor always has a skin to edit.
Notes and receptors are white/grey so the editor's colours paint them
cleanly (the colour keeps the picture's shading).

    python tools/skins/make-default-skin.py
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

OUT = Path(__file__).resolve().parents[2] / "Themes" / "comp" / "Skins" / "Default"

W = 128          # column width in pixels (drawn 64 units wide)
NOTE_H = 44
RADIUS = 12
COLUMN = 30      # osu! units per column
HIT_POSITION = 410
# key picture: from the top of a note sitting on the hit line down to the
# bottom of the stage, so the receptor outline lines up with landing notes
KEY_H = round((480 - HIT_POSITION) * W / COLUMN) + NOTE_H
SS = 4           # supersampling


def canvas(w, h):
    return Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))


def done(img, w, h):
    return img.resize((w, h), Image.LANCZOS)


def note():
    img = canvas(W, NOTE_H)
    d = ImageDraw.Draw(img)
    m = 6 * SS
    box = (m, 2 * SS, W * SS - m, NOTE_H * SS - 2 * SS)
    d.rounded_rectangle(box, RADIUS * SS, fill=(214, 214, 214, 255))
    # lighter top half: a little depth that survives recolouring
    top = (box[0] + 3 * SS, box[1] + 3 * SS, box[2] - 3 * SS, box[1] + (box[3] - box[1]) // 2)
    d.rounded_rectangle(top, (RADIUS - 3) * SS, fill=(255, 255, 255, 255))
    return done(img, W, NOTE_H)


def body():
    img = canvas(W, 32)
    d = ImageDraw.Draw(img)
    m = 18 * SS
    d.rectangle((m, 0, W * SS - m, 32 * SS), fill=(190, 190, 190, 235))
    return done(img, W, 32)


def key(pressed):
    img = canvas(W, KEY_H)
    d = ImageDraw.Draw(img)
    m = 6 * SS
    box = (m, 2 * SS, W * SS - m, NOTE_H * SS - 2 * SS)
    if pressed:
        d.rounded_rectangle(box, RADIUS * SS, fill=(255, 255, 255, 150), outline=(255, 255, 255, 255), width=4 * SS)
        # soft column glow under the receptor
        glow = Image.new("RGBA", img.size, (0, 0, 0, 0))
        gd = ImageDraw.Draw(glow)
        gd.rectangle((m * 2, NOTE_H * SS, W * SS - m * 2, KEY_H * SS), fill=(255, 255, 255, 40))
        img = Image.alpha_composite(img, glow.filter(ImageFilter.GaussianBlur(10 * SS)))
    else:
        d.rounded_rectangle(box, RADIUS * SS, outline=(235, 235, 235, 230), width=4 * SS)
    return done(img, W, KEY_H)


def lighting():
    size = 64
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for r in range(size // 2, 0, -1):
        a = int(170 * (1 - r / (size / 2)) ** 1.6)
        d.ellipse((size / 2 - r, size / 2 - r, size / 2 + r, size / 2 + r), fill=(255, 255, 255, a))
    return img


SKIN_INI = """[General]
Name: Default
Author: comp

[comp]
ColorMode: snap
"""

MANIA = """
[Mania]
Keys: {keys}
ColumnWidth: {widths}
HitPosition: {hit}
"""


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    ini = SKIN_INI
    for keys in (4, 6, 7):
        ini += MANIA.format(keys=keys, widths=",".join([str(COLUMN)] * keys), hit=HIT_POSITION)
    (OUT / "skin.ini").write_text(ini, encoding="utf-8", newline="\r\n")
    n, b, k, kd = note(), body(), key(False), key(True)
    for sfx in ("1", "2", "S"):
        n.save(OUT / f"mania-note{sfx}.png")
        b.save(OUT / f"mania-note{sfx}L.png")
        k.save(OUT / f"mania-key{sfx}.png")
        kd.save(OUT / f"mania-key{sfx}D.png")
    light = lighting()
    light.save(OUT / "lightingN.png")
    light.save(OUT / "lightingL.png")
    print("wrote", OUT)


if __name__ == "__main__":
    main()
