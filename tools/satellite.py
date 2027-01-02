"""Bake the two Finnish summer albedo maps. Requires Rasterio, Pillow and NumPy."""
from pathlib import Path
import sys

import numpy as np
from PIL import Image
import rasterio
from rasterio.transform import from_origin
from rasterio.warp import reproject, Resampling
from rasterio.windows import Window

from aavasaksa import AREA as TORNE
from toholampi import AREA as LESTI
from valley import CELL, SIDE


def band(cache, area, scene, window, name):
    # These Element 84 COGs store harmonized surface reflectance (DN / 10,000).
    tile, date = scene.split("_")[1:3]
    path = cache / f"{scene}-{name}.tif"
    if not path.exists():
        code = {"red": "B04", "green": "B03", "blue": "B02"}[name]
        url = ("https://sentinel-cogs.s3.us-west-2.amazonaws.com/sentinel-s2-l2a-cogs/"
               f"{tile[:2]}/{tile[2]}/{tile[3:]}/{date[:4]}/{int(date[4:6])}/{scene}/{code}.tif")
        with rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR"), rasterio.open(url) as src:
            data = src.read(1, window=window)
            with rasterio.open(path, "w", driver="GTiff", width=window.width, height=window.height,
                               count=1, dtype=data.dtype, crs=src.crs, transform=src.window_transform(window)) as out:
                out.write(data, 1)

    # Area.point puts the town origin at the centre of pixel (1024, 1024).
    dx, dy = CELL / area.east, CELL / area.north
    half = SIDE / 2 + 0.5
    grid = from_origin(area.lon - half * dx, area.lat + half * dy, dx, dy)
    result = np.empty((SIDE, SIDE), dtype=np.float32)
    with rasterio.open(path) as src:
        reproject(rasterio.band(src, 1), result, dst_transform=grid, dst_crs="EPSG:4326",
                  dst_nodata=np.nan, resampling=Resampling.cubic)
    if not np.isfinite(result).all():
        raise ValueError(f"{scene} does not cover {area.out}")
    return result / 10000


def bake(cache, area, scene, x, y):
    window = Window(x, y, 3700, 3700)
    rgb = np.stack([band(cache, area, scene, window, name) for name in ("red", "green", "blue")], axis=-1)
    # Recover local contrast lost in the 10 m to 16 m resampling. Limit the
    # correction so roofs, sand bars and deep shadows don't acquire halos.
    luma = rgb @ np.array([0.25, 0.65, 0.10], dtype=np.float32)
    padded = np.pad(luma, 2, mode="edge")
    local = sum(padded[y:y + SIDE, x:x + SIDE] for x in range(5) for y in range(5)) / 25
    contrast = np.clip((luma - local) / (local + 0.018), -0.26, 0.30)
    rgb *= 1 + contrast[:, :, None] * 0.85
    # Compensate for the game's warm daylight and bound specular highlights.
    rgb = np.clip(rgb * [1.38, 1.56, 1.39], 0.009, 0.26)
    srgb = 1.055 * rgb ** (1 / 2.4) - 0.055
    image = Image.fromarray(np.rint(srgb * 255).astype("uint8"))
    image.save(area.out / "summer.jpg", quality=94, subsampling=0)


if __name__ == "__main__":
    cache = Path(sys.argv[1])
    cache.mkdir(parents=True, exist_ok=True)
    bake(cache, LESTI, "S2A_34VFR_20210629_1_L2A", 4100, 600)
    bake(cache, TORNE, "S2A_34WFU_20210702_4_L2A", 0, 2200)
