"""Offline terrain and scenery tools for the Finnish maps. Requires NumPy and Pillow."""
from dataclasses import dataclass
import json
import math
from pathlib import Path
import struct
import urllib.parse
import urllib.request

import numpy as np
from PIL import Image, ImageDraw

SIDE = 2048
CELL = 16

@dataclass(frozen=True)
class Area:
    lat: float
    lon: float
    north: float  # metres per degree
    east: float
    out: Path

    def point(self, p):
        return (p["lon"] - self.lon) * self.east, (self.lat - p["lat"]) * self.north


def source(folder, name, url):
    path = folder / name
    if not path.exists():
        agent = "MuminaDogfight-map-builder/1.0 (https://github.com/Swamper420/mumina-dogfight)"
        request = urllib.request.Request(url, headers={"User-Agent": agent})
        with urllib.request.urlopen(request, timeout=120) as response:
            path.write_bytes(response.read())
    return path


def heights(path, h):
    # Same predictor as pack_heights in tools/src/main.rs, rounded to half metres.
    samples = (np.rint(h * 2).astype(np.int32) + 400) * 10
    delta = np.diff(np.diff(samples, axis=0, prepend=0), axis=1, prepend=0)
    folded = (delta << 1) ^ (delta >> 31)
    path.write_bytes(folded.astype('u1').tobytes() + (folded >> 8).astype('u1').tobytes())


def overpass(cache, name, query):
    url = "https://overpass-api.de/api/interpreter?" + urllib.parse.urlencode({"data": query})
    result = json.loads(source(cache, name, url).read_bytes())
    if "remark" in result:
        raise ValueError(result["remark"])
    return result["elements"]


def survey(area, cache, legacy=False):
    """Sample all longitude tiles touched by the square, joining DEMs before interpolation."""
    coord = (np.arange(SIDE) - SIDE // 2) * CELL
    lat, lon = area.lat - coord / area.north, area.lon + coord / area.east
    south = math.floor(lat.min())
    assert lat.max() < south + 1
    west, east = math.floor(lon.min()), math.floor(lon.max())
    tiles = []
    for x in range(west, east + 1):
        tile = f"Copernicus_DSM_COG_10_N{south}_00_E{x:03}_00_DEM"
        name = "av-dem.tif" if legacy else tile + ".tif"
        path = source(cache, name, f"https://copernicus-dem-30m.s3.amazonaws.com/{tile}/{tile}.tif")
        with Image.open(path) as image:
            tiles.append(np.asarray(image))
    src = np.hstack(tiles)
    # Copernicus samples are points. Interpolate the grid before cutting banks.
    u, v = (lon - west) * tiles[0].shape[1], (south + 1 - lat) * src.shape[0]
    i, j = u.astype(int), v.astype(int)
    fx, fy = u - i, (v - j)[:, None]
    cols = src[:, i] * (1 - fx) + src[:, i + 1] * fx
    h = cols[j] * (1 - fy) + cols[j + 1] * fy

    # WorldCover tiles each span three degrees. Read one at a time.
    Image.MAX_IMAGE_PIXELS = 36000**2
    y = south - south % 3
    land = np.empty((SIDE, SIDE), dtype=np.uint8)
    for x in range(west - west % 3, east + 1, 3):
        tile = f"ESA_WorldCover_10m_2021_v200_N{y}E{x:03}_Map.tif"
        name = "av-cover.tif" if legacy else tile
        path = source(cache, name, "https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/" + tile)
        mask = (lon >= x) & (lon < x + 3)
        u = ((lon[mask] - x) * 12000).astype(int)
        v = ((y + 3 - lat) * 12000).astype(int)
        with Image.open(path) as image:
            assert image.size == (36000, 36000)
            cells = np.asarray(image.crop((u.min(), v.min(), u.max() + 1, v.max() + 1)))
        land[:, mask] = cells[np.ix_(v - v.min(), u - u.min())]
    return h, land


def terrain(area, h, land, pads):
    """Grade the runways and depots. Each pad gives x, y, z, turn, half width and half length."""
    water = land == 80
    river = water & (h < 12)
    h = np.maximum(2, h)
    h[river] = -5
    kind = np.select([land == 10, water, land == 40], [1, 2, 3], 0).astype('u1')
    coord = (np.arange(SIDE) - SIDE // 2) * CELL
    for px, height, pz, turn, wide, long in pads:
        x, z = coord - px, coord[:, None] - pz
        c, s = math.cos(turn), math.sin(turn)
        edge = np.maximum(abs(x * c - z * s) - wide, abs(x * s + z * c) - long)
        t = np.clip(edge / min(wide, 280), 0, 1)
        h = height + (h - height) * t * t * (3 - 2 * t)
        kind[edge < 0] = 0
    heights(area.out / "land.bin", h)
    heights(area.out / "land-small.bin", h[::4, ::4])
    # Two bits per cell. Open land, woods, water, crops.
    packed = sum(kind[:, k::4] << (2 * k) for k in range(4))
    (area.out / "cover.bin").write_bytes(packed.tobytes())


def scenery(area, ways):
    # Rasterise narrow lines at 4 m, then average to keep tracks continuous.
    roads = Image.new("L", (SIDE * 4, SIDE * 4))
    draw = ImageDraw.Draw(roads)
    houses = []
    for way in ways:
        if way["type"] != "way" or "waterway" in way["tags"]:
            continue
        tags = way["tags"]
        pts = [area.point(p) for p in way["geometry"]]
        if "building" not in tags:
            width = {"trunk": 6, "primary": 6, "secondary": 5, "tertiary": 4}.get(tags.get("highway"), 3)
            offset = SIDE * 2 + 2
            line = [(round(x / 4) + offset, round(z / 4) + offset) for x, z in pts]
            draw.line(line, 255, width)
            continue
        if len(pts) < 4:
            continue
        # Orient boxes to each building's longest wall and thin out small sheds.
        dx, dz = max(((u - x, v - z) for (x, z), (u, v) in zip(pts, pts[1:])), key=lambda d: math.hypot(*d))
        yaw = math.atan2(-dz, dx)
        c, s = math.cos(yaw), math.sin(yaw)
        a, b = zip(*[(x * c - z * s, x * s + z * c) for x, z in pts])
        w, d = max(a) - min(a), max(b) - min(b)
        x, z = (min(a) + max(a)) / 2, (min(b) + max(b)) / 2
        x, z = round(x * c + z * s), round(z * c - x * s)
        if max(abs(x), abs(z)) > 14000 or w * d < 80 or min(w, d) < 1:
            continue
        floors = tags.get("building:levels", "")
        high = int(floors) * 3 + 2 if floors.isdigit() else (9 if w * d > 350 else 5)
        houses.append(struct.pack("<hhBBBB", x, z, min(255, round(w)), min(255, round(d)),
                                  min(60, high), round(yaw * 128 / math.pi) % 256))
    (area.out / "houses.bin").write_bytes(b"".join(houses))
    road = np.asarray(roads.resize((SIDE, SIDE), Image.Resampling.BOX))
    sparse(area.out / "roads.bin", road)
    print(len(houses), "buildings")


def sparse(path, mask):
    # For sparse masks, store the distance from the
    # last non-empty cell in the low 24 bits and coverage in the high byte.
    data = mask.ravel()
    cells = np.flatnonzero(data)
    steps = np.diff(cells, prepend=0).astype("<u4")
    steps |= data[cells].astype("<u4") << 24
    path.write_bytes(steps.tobytes())
