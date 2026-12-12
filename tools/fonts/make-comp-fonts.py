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

# comp font name, Inter face, size at 1x, Rebirth font to take pages from,
# stroke pages, Rebirth sections to copy unchanged
FONTS = [
    ("_comp inter 24px", "Inter-Medium.ttf", 20, "_theFont 24px", True, ["symbol2", "symbol3"]),
    ("_comp inter 48px", "Inter-Medium.ttf", 38, "_theFont 48px", True, ["symbol2", "symbol3"]),
    ("_comp inter menu 48px", "Inter-Medium.ttf", 46, "_open sans 48px", False, []),
    ("_comp inter menu bold 48px", "Inter-SemiBold.ttf", 49, "_open sans Bold 48px", False, []),
]

# font-name redirects (the names the themes ask for)
REDIRECTS = {
    "Common Normal": "_comp inter 24px",
    "Common Large": "_comp inter 48px",
    "Menu Normal": "_comp inter menu 48px",
    "Menu Bold": "_comp inter menu bold 48px",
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


def render_font(name, face, size, source, stroke, copy_sections):
    font = ImageFont.truetype(str(INTER / face), size * 2)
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
    print(f"{name}: Inter {face} {size}px, cell {cell_w}x{cell_h} (2x)")


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.glob("_comp inter*"):
        old.unlink()
    for args in FONTS:
        render_font(*args)
    for alias, target in REDIRECTS.items():
        (OUT / f"{alias}.redir").write_text(target, encoding="utf-8")
    shutil.copyfile(INTER / "LICENSE.txt", OUT / "Inter-OFL.txt")


if __name__ == "__main__":
    main()
