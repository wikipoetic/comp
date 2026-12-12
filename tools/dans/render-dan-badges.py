"""Renders mania-tracker's dan badge art (MIT) to PNGs comp can load.

Source: a mania-tracker checkout's public/images/dans/{reform,ln}. The SVG
badges use a small subset of SVG (absolute M/L/Q/Z paths, solid or linear
gradient fills, round-joined strokes, a drop-shadow filter), so they are
drawn here with Pillow at 4x and scaled down; the WebP badges are converted.
Every badge is written 256 px tall to Themes/comp/Graphics/dans/<set>/.

    python tools/dans/render-dan-badges.py <mania-tracker>/public/images/dans
"""
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

REPO = Path(__file__).resolve().parents[2]
OUT = REPO / "Themes" / "comp" / "Graphics" / "dans"
HEIGHT = 256
SS = 4  # supersampling
NS = "{http://www.w3.org/2000/svg}"


def color(hexstr, alpha=1.0):
    h = hexstr.lstrip("#")
    if len(h) == 3:
        h = "".join(c * 2 for c in h)
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), round(255 * alpha))


def subpaths(d, scale):
    """path data -> list of point lists (curves flattened)"""
    tokens = re.findall(r"[MLQZmlqz]|-?\d*\.?\d+(?:e-?\d+)?", d)
    out, cur, i, cmd = [], [], 0, None
    pos = (0.0, 0.0)
    start = pos

    def num():
        nonlocal i
        v = float(tokens[i]) * scale
        i += 1
        return v

    while i < len(tokens):
        t = tokens[i]
        if t.isalpha():
            cmd = t
            i += 1
            if cmd in "Zz":
                if cur:
                    out.append(cur)
                cur = []
                pos = start
                continue
        if cmd == "M":
            if cur:
                out.append(cur)
            pos = (num(), num())
            start = pos
            cur = [pos]
            cmd = "L"  # implicit lineto after moveto
        elif cmd == "L":
            pos = (num(), num())
            cur.append(pos)
        elif cmd == "Q":
            c = (num(), num())
            e = (num(), num())
            p0 = pos
            for k in range(1, 13):
                u = k / 12
                x = (1 - u) ** 2 * p0[0] + 2 * (1 - u) * u * c[0] + u * u * e[0]
                y = (1 - u) ** 2 * p0[1] + 2 * (1 - u) * u * c[1] + u * u * e[1]
                cur.append((x, y))
            pos = e
        else:
            raise ValueError(f"unsupported path command {cmd}")
    if cur:
        out.append(cur)
    return out


def fill_mask(size, polys):
    """even-odd fill of all subpaths"""
    mask = Image.new("1", size, 0)
    for p in polys:
        if len(p) < 3:
            continue
        m = Image.new("1", size, 0)
        ImageDraw.Draw(m).polygon(p, fill=1)
        mask = ImageChops.logical_xor(mask, m)
    return mask.convert("L")


def stroke_mask(size, polys, width):
    mask = Image.new("L", size, 0)
    d = ImageDraw.Draw(mask)
    r = width / 2
    for p in polys:
        pts = p + [p[0]]
        d.line(pts, fill=255, width=max(1, round(width)))
        for x, y in pts:  # round joins
            d.ellipse((x - r, y - r, x + r, y + r), fill=255)
    return mask


def gradient(size, bbox, grad):
    x0, y0, x1, y1 = bbox
    w, h = max(1.0, x1 - x0), max(1.0, y1 - y0)
    pct = lambda v: float(v.rstrip("%")) / 100 if v.endswith("%") else float(v)
    gx1 = x0 + pct(grad.get("x1", "0%")) * w
    gy1 = y0 + pct(grad.get("y1", "0%")) * h
    gx2 = x0 + pct(grad.get("x2", "100%")) * w
    gy2 = y0 + pct(grad.get("y2", "0%")) * h
    stops = [(float(s.get("offset")), color(s.get("stop-color"), float(s.get("stop-opacity", 1)))) for s in grad.iter(NS + "stop")]
    # a 1-D ramp, then each pixel picks its spot along the gradient vector
    ramp = []
    for k in range(1024):
        t = k / 1023
        a = max([s for s in stops if s[0] <= t], key=lambda s: s[0], default=stops[0])
        b = min([s for s in stops if s[0] >= t], key=lambda s: s[0], default=stops[-1])
        f = 0 if b[0] == a[0] else (t - a[0]) / (b[0] - a[0])
        ramp.append(tuple(round(a[1][c] + (b[1][c] - a[1][c]) * f) for c in range(4)))
    vx, vy = gx2 - gx1, gy2 - gy1
    length2 = vx * vx + vy * vy or 1.0
    # work at reduced resolution, it's smooth anyway
    small = (max(1, size[0] // 4), max(1, size[1] // 4))
    img = Image.new("RGBA", small)
    px = img.load()
    for yy in range(small[1]):
        y = yy * 4 + 2
        for xx in range(small[0]):
            x = xx * 4 + 2
            t = ((x - gx1) * vx + (y - gy1) * vy) / length2
            px[xx, yy] = ramp[min(1023, max(0, int(t * 1023)))]
    return img.resize(size, Image.BILINEAR)


def render_svg(svg_path: Path, out: Path):
    root = ET.parse(svg_path).getroot()
    vb = [float(v) for v in root.get("viewBox").split()]
    scale = HEIGHT * SS / vb[3]
    size = (round(vb[2] * scale), HEIGHT * SS)
    grads = {g.get("id"): g for g in root.iter(NS + "linearGradient")}
    shadows = {}
    for f in root.iter(NS + "filter"):
        ds = f.find(NS + "feDropShadow")
        if ds is not None:
            shadows[f.get("id")] = ds

    canvas = Image.new("RGBA", size, (0, 0, 0, 0))

    def draw_group(elements, target):
        for el in elements:
            tag = el.tag.replace(NS, "")
            if tag == "g":
                layer = Image.new("RGBA", size, (0, 0, 0, 0))
                draw_group(list(el), layer)
                apply(el, layer, target)
            elif tag == "path":
                layer = Image.new("RGBA", size, (0, 0, 0, 0))
                polys = subpaths(el.get("d"), scale)
                xs = [x for p in polys for x, _ in p]
                ys = [y for p in polys for _, y in p]
                bbox = (min(xs), min(ys), max(xs), max(ys))
                fill = el.get("fill", "#000")
                if fill != "none":
                    m = fill_mask(size, polys)
                    if fill.startswith("url("):
                        paint = gradient(size, bbox, grads[fill[5:-1]])
                    else:
                        paint = Image.new("RGBA", size, color(fill))
                    layer.paste(paint, (0, 0), m)
                stroke = el.get("stroke")
                if stroke and stroke != "none":
                    m = stroke_mask(size, polys, float(el.get("stroke-width", 1)) * scale)
                    layer.paste(Image.new("RGBA", size, color(stroke)), (0, 0), m)
                apply(el, layer, target)

    def apply(el, layer, target):
        f = el.get("filter")
        if f and f.startswith("url("):
            ds = shadows.get(f[5:-1])
            if ds is not None:
                alpha = layer.getchannel("A")
                blur = alpha.filter(ImageFilter.GaussianBlur(float(ds.get("stdDeviation", 0)) * scale))
                op = float(ds.get("flood-opacity", 1))
                shadow = Image.new("RGBA", size, color(ds.get("flood-color", "#000")))
                shadow.putalpha(blur.point(lambda v: round(v * op)))
                moved = Image.new("RGBA", size, (0, 0, 0, 0))
                moved.paste(shadow, (round(float(ds.get("dx", 0)) * scale), round(float(ds.get("dy", 0)) * scale)))
                target.alpha_composite(moved)
        target.alpha_composite(layer)

    draw_group(list(root), canvas)
    canvas.resize((max(1, size[0] // SS), HEIGHT), Image.LANCZOS).save(out, optimize=True)


def main():
    src = Path(sys.argv[1])
    for group in ("reform", "ln"):
        (OUT / group).mkdir(parents=True, exist_ok=True)
        for f in sorted((src / group).iterdir()):
            out = OUT / group / (f.stem + ".png")
            if f.suffix == ".svg":
                render_svg(f, out)
            elif f.suffix == ".webp":
                im = Image.open(f).convert("RGBA")
                im.resize((max(1, round(im.width * HEIGHT / im.height)), HEIGHT), Image.LANCZOS).save(out, optimize=True)
            else:
                continue
            print(out.relative_to(REPO))


if __name__ == "__main__":
    main()
