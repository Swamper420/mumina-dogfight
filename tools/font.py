"""Distance fields of the letters: fonts -> assets/font.bin."""
import struct, sys
import numpy as np
from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw, ImageFont
from scipy.ndimage import distance_transform_edt as edt

OUT, FONTS = sys.argv[1], sys.argv[2:]
EM, BIG, SPREAD, WIDTH = 40, 6, 5, 1024
WANT = [*range(32, 127), *range(160, 384), *range(0x391, 0x3CA), *range(0x410, 0x450), 0x2013, 0x2014, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2026, 0x20AC]
glyphs, fonts = [], []
for path in FONTS:
    cmap = TTFont(path).getBestCmap()
    f = ImageFont.truetype(path, EM * BIG)
    up, down = f.getmetrics()
    mine = []
    for c in WANT:
        if c not in cmap: continue
        ch = chr(c)
        x0, y0, x1, y1 = f.getbbox(ch)
        adv = f.getlength(ch) / BIG / EM
        if x1 <= x0 or y1 <= y0:
            mine.append([c, None, 0, 0, adv]); continue
        w, h = (x1 - x0) // BIG + 2 + 2 * SPREAD, (y1 - y0) // BIG + 2 + 2 * SPREAD
        im = Image.new("L", (w * BIG, h * BIG))
        ImageDraw.Draw(im).text((SPREAD * BIG - x0, SPREAD * BIG - y0), ch, font=f, fill=255)
        a = np.asarray(im) > 127
        d = (edt(a) - edt(~a)) / BIG
        d = d.reshape(h, BIG, w, BIG).mean((1, 3))
        px = np.clip(d / SPREAD * 127 + 128, 0, 255).astype("u1")
        mine.append([c, px, x0 / BIG / EM - SPREAD / EM, (y0 - up) / BIG / EM - SPREAD / EM, adv])
    fonts.append(mine)
order = sorted((g for f in fonts for g in f if g[1] is not None), key=lambda g: -g[1].shape[0])
x = y = row = 0
place = {}
for g in order:
    h, w = g[1].shape
    if x + w > WIDTH: x, y, row = 0, y + row, 0
    place[id(g)] = (x, y); x += w; row = max(row, h)
height = -(-(y + row) // 64) * 64
atlas = np.zeros((height, WIDTH), "u1")
with open(OUT, "wb") as f:
    f.write(struct.pack("<HHH", WIDTH, height, len(fonts)))
    for mine in fonts:
        f.write(struct.pack("<H", len(mine)))
        for g in mine:
            c, px, ox, oy, adv = g
            x, y = place.get(id(g), (0, 0)); h, w = px.shape if px is not None else (0, 0)
            if px is not None: atlas[y:y + h, x:x + w] = px
            # Size in atlas pixels; offsets from the baseline and the step in ems.
            f.write(struct.pack("<IHHHHfff", c, x, y, w, h, ox, oy, adv))
    f.write(atlas.tobytes())
print(WIDTH, height, [len(m) for m in fonts])
