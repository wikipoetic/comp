"""Generates comp's bitmap fonts from Inter (SIL OFL, tools/fonts/inter).

StepMania/Etterna fonts are texture pages plus an .ini: each page is a grid
of cells (here drawn at 2x, "doubleres"), a glyph's advance box is centred
in its cell with the baseline at Baseline*2, and the ini lists each page's
characters line by line and every glyph's advance at 1x.

comp's fonts use Rebirth's character pages (main, alt) so they cover the
same text, at Inter sizes matched to Rebirth's widths so existing layouts
keep fitting, plus stroke pages for outlined text. Rebirth's symbol pages
(icons and symbols Inter doesn't draw) are copied in unchanged.

    python tools/fonts/make-comp-fonts.py

Writes Themes/comp/Fonts/*.ini and *.png.
"""
import math
import re
import shutil
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

REPO = Path(__file__).resolve().parents[2]
INTER = REPO / "tools" / "fonts" / "inter"
REBIRTH = REPO / "Themes" / "Rebirth" / "Fonts"
OUT = REPO / "Themes" / "comp" / "Fonts"

# font families comp offers (Options > comp Appearance > Font). Each has a
# regular face for text and a heavier one for Menu Bold; variable fonts
# take a weight. Sizes are matched to Rebirth's letter widths per slot.
FAMILIES = [
    {"key": "inter", "name": "Inter", "dir": "inter", "regular": ("Inter-Medium.ttf", None), "bold": ("Inter-SemiBold.ttf", None)},
    {"key": "manrope", "name": "Manrope (clean)", "dir": "manrope", "regular": ("Manrope[wght].ttf", 500), "bold": ("Manrope[wght].ttf", 700)},
    {"key": "montserrat", "name": "Montserrat (bold)", "dir": "montserrat", "regular": ("Montserrat[wght].ttf", 700), "bold": ("Montserrat[wght].ttf", 800)},
    {"key": "jakarta", "name": "Plus Jakarta Sans (bold, clean)", "dir": "plusjakartasans", "regular": ("PlusJakartaSans[wght].ttf", 600), "bold": ("PlusJakartaSans[wght].ttf", 800)},
]

# slots: font file suffix, face, Rebirth font to match, stroke pages, copied sections
SLOTS = [
    ("24px", "regular", "_theFont 24px", True, ["symbol2", "symbol3"]),
    ("48px", "regular", "_theFont 48px", True, ["symbol2", "symbol3"]),
    ("menu 48px", "regular", "_open sans 48px", False, []),
    ("menu bold 48px", "bold", "_open sans Bold 48px", False, []),
]

# font-name redirects (the names the themes ask for) -> slot suffix
REDIRECTS = {
    "Common Normal": "24px",
    "Common Large": "48px",
    "Menu Normal": "menu 48px",
    "Menu Bold": "menu bold 48px",
}

PAGES = [("main", 15, 15), ("alt", 10, 10)]


def read_sections(path):
    """ini text -> {section: [lines]} keeping the order of lines."""
    sections, current = {}, None
    for line in path.read_text(encoding="utf-8").split("\n"):
        line = line.rstrip("\r")
        m = re.match(r"^\[(.+)\]$", line)
        if m:
            current = m.group(1)
            sections[current] = []
        elif current is not None:
            sections[current].append(line)
    return sections


def page_chars(lines):
    rows = {}
    for line in lines:
        m = re.match(r"^Line\s*(\d+)=(.*)$", line)
        if m:
            rows[int(m.group(1))] = m.group(2)
    return [rows[k] for k in sorted(rows)]


def load_face(family, face, px):
    file, weight = family[face]
    font = ImageFont.truetype(str(REPO / "tools" / "fonts" / family["dir"] / file), px)
    if weight is not None:
        font.set_variation_by_axes([weight])
    return font


def matched_size(family, face, source):
    """the size whose lowercase letters are as wide as Rebirth's font's"""
    sections = read_sections(REBIRTH / f"{source}.ini")
    chars = "".join(page_chars(sections["main"]))
    widths = {}
    for line in sections["main"]:
        m = re.match(r"^(\d+)=(\d+)$", line)
        if m:
            widths[int(m.group(1))] = int(m.group(2))
    target = sum(widths[chars.index(c)] for c in "abcdefghijklmnopqrstuvwxyz") / 26
    f = load_face(family, face, 100)
    adv = sum(f.getlength(c) for c in "abcdefghijklmnopqrstuvwxyz") / 26 / 100
    return max(8, round(target / adv * 0.97))


def render_font(name, family, face, size, source, stroke, copy_sections):
    font = load_face(family, face, size * 2)
    ascent, descent = font.getmetrics()
    sections = read_sections(REBIRTH / f"{source}.ini")
    common = "\n".join(sections["common"])
    line_spacing = int(re.search(r"LineSpacing=(\d+)", common).group(1))

    stroke_px = max(2, round(size * 2 / 12)) if stroke else 0
    pad = 2 + stroke_px
    h_bbox = font.getbbox("H", anchor="ls")
    cap = -h_bbox[1]
    cell_h = ascent + descent + pad * 2
    cell_h += cell_h % 2
    baseline2 = pad + ascent

    all_chars = "".join("".join(page_chars(sections[p])) for p, _, _ in PAGES)
    max_adv = max(font.getlength(c) for c in all_chars if c.strip())
    cell_w = math.ceil(max_adv) + pad * 2 + 2
    cell_w += cell_w % 2

    ini = [
        "[common]",
        f"Baseline={baseline2 // 2}",
        f"Top={(baseline2 - cap) // 2}",
        f"LineSpacing={line_spacing}",
        "DrawExtraPixelsLeft=1",
        "DrawExtraPixelsRight=1",
        "AdvanceExtraPixels=0",
        "",
    ]
    for page, cols, rows in PAGES:
        lines = page_chars(sections[page])
        chars = "".join(lines)
        images = {"": Image.new("RGBA", (cols * cell_w, rows * cell_h), (255, 255, 255, 0))}
        if stroke:
            images["-stroke"] = Image.new("RGBA", images[""].size, (255, 255, 255, 0))
        widths = []
        for i, ch in enumerate(chars):
            r, c = divmod(i, cols)
            adv = font.getlength(ch)
            widths.append(max(1, round(adv / 2)))
            x = c * cell_w + (cell_w - adv) / 2
            y = r * cell_h + baseline2
            ImageDraw.Draw(images[""]).text((x, y), ch, font=font, anchor="ls", fill=(255, 255, 255, 255))
            if stroke:
                ImageDraw.Draw(images["-stroke"]).text(
                    (x, y), ch, font=font, anchor="ls", fill=(255, 255, 255, 255),
                    stroke_width=stroke_px, stroke_fill=(255, 255, 255, 255))
        for suffix, img in images.items():
            img.save(OUT / f"{name} [{page}{suffix}] {cols}x{rows} (doubleres).png", optimize=True)
        ini.append(f"[{page}]")
        for n, text in enumerate(lines):
            ini.append(f"Line {n}={text}")
        ini.append("")
        for n, w in enumerate(widths):
            ini.append(f"{n}={w}")
        ini.append("")

    # Rebirth's symbol pages, unchanged (same 1x scale)
    for section in copy_sections:
        ini.append(f"[{section}]")
        ini.extend(sections[section])
        for png in REBIRTH.glob(f"{source} [{section}*"):
            shutil.copyfile(png, OUT / png.name.replace(source, name, 1))
    (OUT / f"{name}.ini").write_text("\n".join(ini).rstrip("\n") + "\n", encoding="utf-8")
    print(f"{name}: {family['name']} {face} {size}px, cell {cell_w}x{cell_h} (2x)")


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.glob("_comp *"):
        old.unlink()
    for family in FAMILIES:
        for suffix, face, source, stroke, copies in SLOTS:
            size = matched_size(family, face, source)
            render_font(f"_comp {family['key']} {suffix}", family, face, size, source, stroke, copies)
        shutil.copyfile(REPO / "tools" / "fonts" / family["dir"] / ("LICENSE.txt" if family["key"] == "inter" else "OFL.txt"),
                        OUT / f"{family['name'].split(' ')[0]}-OFL.txt")
    # the default family; comp rewrites these when the player picks another
    for alias, suffix in REDIRECTS.items():
        (OUT / f"{alias}.redir").write_text(f"_comp inter {suffix}", encoding="utf-8")
    old = OUT / "Inter-OFL.txt"


if __name__ == "__main__":
    main()
