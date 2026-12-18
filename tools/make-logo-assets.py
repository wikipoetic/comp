# comp: makes the logo, window/exe icons and the loading banner from
# Docs/comp/assets/comp_logo_red.webp.  python tools/make-logo-assets.py <repo> <scratch dir>
import sys
from PIL import Image, ImageDraw, ImageFont, ImageFilter, ImageChops
repo, out = sys.argv[1], sys.argv[2]
src = Image.open(repo + "/Docs/comp/assets/comp_logo_red.webp").convert("RGB")
S = src.size[0]
# the "c" with a little of its glow: for small icons
crop = src.crop((320, 270, 980, 930))

def fit(im, n): return im.resize((n, n), Image.LANCZOS)

fit(src, 1024).save(repo + "/Docs/comp/assets/comp_logo_red_1024.png")
fit(crop, 64).save(repo + "/Themes/comp/Graphics/Common window icon.png")
icons = [fit(src if n >= 128 else crop, n) for n in (256, 128, 64, 48, 32, 24, 16)]
icons[0].save(repo + "/src/archutils/Win32/comp.ico", sizes=[(i.size[0], i.size[0]) for i in icons], append_images=icons[1:])

# loading banner, drawn at 4x then scaled down to the old banner's size
W, H, K = 512, 143, 4
w, h = W * K, H * K
bg = Image.new("RGB", (w, h), (0, 0, 0))
# faint red lanes with streaks, like the logo's playfield
lanes = Image.new("RGB", (w, h), (0, 0, 0))
d = ImageDraw.Draw(lanes)
xs = list(range(h + 30 * K, w, 52 * K))
for i, x in enumerate(xs):
    d.line([(x, 0), (x - 6 * K, h)], fill=(34, 6, 8), width=K)
    # a note's streak: bright at its bottom, fading upward
    cx = x + 26 * K
    bottom = ((i * 53) % 110 + 20) * K
    for yy in range(max(0, bottom - 70 * K), bottom):
        t = 1 - (bottom - yy) / (70 * K)
        d.line([(cx - 9 * K, yy), (cx + 9 * K, yy)], fill=(int(90 * t * t), 0, int(6 * t)))
lanes = lanes.filter(ImageFilter.GaussianBlur((2.5 * K, 0)))
lanes = lanes.filter(ImageFilter.GaussianBlur(1.5 * K))
bg = ImageChops.add(bg, lanes)
# the logo on the left, fading into the banner on its right edge
logo = fit(src.crop((30, 30, S - 30, S - 30)), h)  # without the red frame
mask = Image.new("L", (h, h), 255)
md = ImageDraw.Draw(mask)
for x in range(h):
    v = 255 if x < h * 0.72 else int(255 * (1 - (x - h * 0.72) / (h * 0.28)))
    md.line([(x, 0), (x, h)], fill=v)
bg.paste(logo, (0, 0), mask)
# wordmark with a red glow, and the tagline
font = ImageFont.truetype(repo + "/tools/fonts/inter/Inter-SemiBold.ttf", 78 * K)
tag = ImageFont.truetype(repo + "/tools/fonts/inter/Inter-Medium.ttf", 13 * K)
tx = h + 22 * K
text = Image.new("L", (w, h), 0)
td = ImageDraw.Draw(text)

td.text((tx, 70 * K), "comp", font=font, anchor="ls", fill=255)
import random
random.seed(7)
gl = text.copy()
for _ in range(4):
    y0 = random.randint(16 * K, 70 * K); hh = random.randint(1 * K, 2 * K)
    band = text.crop((0, y0, w, y0 + hh))
    gl.paste(Image.new("L", (w, hh), 0), (0, y0))
    gl.paste(band, (random.choice([-1, 1]) * random.randint(2 * K, 5 * K), y0))
text = gl
glow = text.filter(ImageFilter.GaussianBlur(9 * K))
bg = Image.composite(Image.new("RGB", (w, h), (230, 20, 30)), bg, glow.point(lambda v: int(v * 0.85)))
grad = Image.new("RGB", (w, h))
gd = ImageDraw.Draw(grad)
for y in range(h):
    t = y / h
    gd.line([(0, y), (w, y)], fill=(255, int(70 - 50 * t), int(70 - 50 * t)))
bg = Image.composite(grad, bg, text)
td2 = ImageDraw.Draw(bg)

td2.text((tx + 4 * K, 94 * K), " ".join("UNTIL FAILURE"), font=tag, anchor="ls", fill=(205, 170, 172))
# the loading window writes its progress at the bottom left: a dark strip
shade = Image.new("L", (w, h), 0)
sd = ImageDraw.Draw(shade)
for y in range(102 * K, h):
    sd.line([(0, y), (w, y)], fill=int(215 * min(1, (y - 102 * K) / (14 * K))))
bg = Image.composite(Image.new("RGB", (w, h), (0, 0, 0)), bg, shade)
small = bg.resize((W, H), Image.LANCZOS)
small.save(repo + "/Data/splash.png")
small.save(repo + "/Themes/comp/Graphics/Common splash.png")
bg.resize((W * 2, H * 2), Image.LANCZOS).save(out + "/splash_2x.png")

# installer (NSIS) pictures: welcome/finish side panel 164x314, header 150x57
inst = repo + "/tools/installer/"
side = Image.new("RGB", (164, 314), (0, 0, 0))
side.paste(fit(src, 164), (0, 40))
side.save(inst + "welcome.bmp")
head = Image.new("RGB", (150, 57), (0, 0, 0))
head.paste(fit(crop, 57), (93, 0))
head.save(inst + "header.bmp")
