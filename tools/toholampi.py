"""Bake the Lestijoki valley with python3 -B tools/toholampi.py /tmp/toholampi."""
from pathlib import Path
import math
import struct
import sys

import numpy as np
from PIL import Image, ImageDraw

from valley import Area, CELL, SIDE, overpass, scenery, sparse, survey, terrain

AREA = Area(63.765, 24.24, 111460, 49360, Path("assets/toholampi"))
BOUNDS = "63.61,23.90,63.92,24.58"
ROADS = "trunk|primary|secondary|tertiary|residential|unclassified|trunk_link|primary_link"
WAYS = f"""[out:json][timeout:75];
(
  way[highway~"^({ROADS})$"]({BOUNDS});
  way[railway=rail]({BOUNDS});
  way[building]({BOUNDS});
  relation[building]({BOUNDS});
  way[waterway=river]({BOUNDS});
  node[place~"^(village|town|hamlet)$"]({BOUNDS});
);
out geom;"""
FIELDS = f"""[out:json][timeout:75];
(
  way[landuse~"^(farmland|meadow|farmyard)$"]({BOUNDS});
  node["generator:source"=wind]({BOUNDS});
);
out geom;"""


def cells(points):
    return [(round(x / CELL) + SIDE // 2, round(z / CELL) + SIDE // 2) for x, z in points]


def landmarks(ways, fields, land):
    river = Image.new("L", (SIDE, SIDE))
    bridges = bytearray()
    for way in ways:
        tags = way["tags"]
        if tags.get("waterway") == "river" and tags.get("name") == "Lestijoki":
            # Make the narrow reaches continuous, including under the bridges.
            ImageDraw.Draw(river).line(cells(map(AREA.point, way["geometry"])), 1, 3)
        if tags.get("bridge") == "yes" and "highway" in tags:
            a, b = [AREA.point(way["geometry"][i]) for i in (0, -1)]
            if max(map(abs, a + b)) < 12500 and math.dist(a, b) > 30:
                bridges.extend(struct.pack("<hhhh", *map(round, a + b)))
    land[np.asarray(river) > 0] = 80
    (AREA.out / "bridges.bin").write_bytes(bridges)

    crops = Image.new("L", (SIDE, SIDE))
    turbines = bytearray()
    for item in fields:
        if item["tags"].get("generator:source") == "wind":
            x, z = map(round, AREA.point(item))
            if max(abs(x), abs(z)) < 14500:
                turbines.extend(struct.pack("<hh", x, z))
        elif item["tags"].get("landuse") in ("farmland", "meadow"):
            pts = cells(map(AREA.point, item["geometry"]))
            # Vary crop colour by parcel and leave a green margin.
            ImageDraw.Draw(crops).polygon(pts, fill=84 + item["id"] % 30, outline=122)
    sparse(AREA.out / "fields.bin", np.asarray(crops))
    (AREA.out / "turbines.bin").write_bytes(turbines)


if __name__ == "__main__":
    cache = Path(sys.argv[1])
    cache.mkdir(parents=True, exist_ok=True)
    AREA.out.mkdir(exist_ok=True)
    h, land = survey(AREA, cache)
    ways = overpass(cache, "toholampi-osm.json", WAYS)
    fields = overpass(cache, "toholampi-fields.json", FIELDS)
    landmarks(ways, fields, land)
    # The game's single water plane is at the town's river level. Follow the
    # drop downstream and the rise upstream near the edges of the scenery.
    z = (np.arange(SIDE) - SIDE // 2) * CELL
    datum = np.interp(z, [-16000, -13500, -11000, 8000, 12000, 16384], [39, 44, 75, 75, 87, 98])
    terrain(AREA, h - datum[:, None], land, [
        (-6500, 48, 3500, 0.8, 360, 1540),
        (5300, 21, 7150, 1.2, 170, 390),
        (-6650, 22, -7000, -0.8, 170, 390),
    ])
    scenery(AREA, [p for p in ways if p["tags"].get("name") != "Toholammin kirkko"])
