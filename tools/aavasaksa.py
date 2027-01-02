"""Bake Ylitornio and Aavasaksa. Run from the repository root with numpy and Pillow.

python3 tools/aavasaksa.py /tmp/valley
The directory caches the source tiles and Overpass response. See CREDITS.md.
"""
from pathlib import Path
import sys

from valley import Area, overpass, scenery, survey, terrain

AREA = Area(66.335, 23.625, 111510, 44790, Path("assets/aavasaksa"))
BOUNDS = "66.21,23.36,66.46,23.99"
ROADS = "trunk|primary|secondary|tertiary|residential|unclassified|trunk_link|primary_link"
QUERY = f"""[out:json][timeout:60];
(
  way[highway~"^({ROADS})$"]({BOUNDS});
  way[railway=rail]({BOUNDS});
  way[building]({BOUNDS});
  relation[building]({BOUNDS});
);
out geom;"""


if __name__ == "__main__":
    cache = Path(sys.argv[1])
    cache.mkdir(parents=True, exist_ok=True)
    AREA.out.mkdir(exist_ok=True)
    h, land = survey(AREA, cache, legacy=True)
    terrain(AREA, h - 45, land, [(-2100, 10, 4680, 1.35, 360, 1540)])
    scenery(AREA, overpass(cache, "av-osm.json", QUERY))
