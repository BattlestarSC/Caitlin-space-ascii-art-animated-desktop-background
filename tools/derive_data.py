#!/usr/bin/env python3
"""Derive the compact lookup rasters embedded in the Rust binary.

Run from the repository root with Python 3.10+ and Pillow:

    python3 -I tools/derive_data.py

It reuses quasar-ascii-earth/generate.py unchanged, so the land mask is
rasterized with exactly the same Pillow polygon code as the original artwork,
and the Moon albedo uses the same JPEG decode + ITU-R 601 luma conversion.
Outputs (lossless PNG, committed to the repository):

    data/land_mask.png     2160x1080, 1-bit, 255 = land (Natural Earth 110m)
    data/moon_albedo.png   1024x512, 8-bit grayscale (NASA SVS CGI Moon Kit 2019)

With --night-lights it also downloads NASA's Black Marble (VIIRS) through
NASA GIBS and writes

    data/night_lights.png  720x360, 8-bit grayscale city-light intensity
                           (used only by `mode = "real"`)

The red channel separates city lights (bright, saturated) from moonlit
land and snow (red <= ~45); everything at or below 55 is dropped, the rest
is box-averaged to 0.5 degrees and stretched so the brightest 0.5 % of lit
cells saturate.
"""
import importlib.util
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("generate", ROOT / "quasar-ascii-earth" / "generate.py")
gen = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gen)

from PIL import Image  # noqa: E402

out = ROOT / "data"
out.mkdir(exist_ok=True)
mask = gen.land_mask()
mask.convert("1").save(out / "land_mask.png", optimize=True)
albedo = Image.open(gen.DATA / "lroc_color_poles_1k.jpg").convert("L")
albedo.save(out / "moon_albedo.png", optimize=True)
print("wrote", out / "land_mask.png", mask.size)
print("wrote", out / "moon_albedo.png", albedo.size)

BLACK_MARBLE = (
    "https://gibs.earthdata.nasa.gov/wms/epsg4326/best/wms.cgi?SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap"
    "&LAYERS=VIIRS_Black_Marble&STYLES=&CRS=EPSG:4326&BBOX=-90,-180,90,180&WIDTH=2880&HEIGHT=1440&FORMAT=image/png"
)

if "--night-lights" in sys.argv[1:]:
    import io
    import urllib.request

    with urllib.request.urlopen(BLACK_MARBLE, timeout=180) as r:
        marble = Image.open(io.BytesIO(r.read())).convert("RGB")
    red = marble.getchannel("R").point(lambda v: 0 if v <= 55 else v - 55)
    small = red.resize((720, 360), Image.BOX)
    lit = sorted(v for v in small.getdata() if v > 0)
    top = lit[int(len(lit) * 0.995)] if lit else 1
    lights = small.point(lambda v: 0 if v == 0 else min(255, round(255 * (v / top) ** 0.6)))
    lights.save(out / "night_lights.png", optimize=True)
    print("wrote", out / "night_lights.png", lights.size)
sys.exit(0)
