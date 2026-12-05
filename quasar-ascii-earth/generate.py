#!/usr/bin/env python3
"""One-shot, offline Quasar Earth/Moon ASCII renderer. Requires Pillow only.

The final raster is a solid background plus ImageDraw.text calls. Geography,
clouds and lunar albedo are sampled into a character/color grid first; no map,
photograph, gradient, polygon, circle or painted pixel layer reaches the PNG.
"""
from __future__ import annotations

import argparse
import hashlib
import html
import json
import math
import random
import subprocess
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont, __version__ as PILLOW_VERSION

ROOT = Path(__file__).resolve().parent
DATA = ROOT / "data"
HEX = {
    "crust": "0F0E14", "mantle": "14131A", "base": "191820",
    "surface": "23212C", "border": "3F3D50", "muted": "9D99AD",
    "subtext": "BAB6C6", "text": "E4E0E9", "bright": "F3F1F6",
    "red": "FD8DA8", "orange": "F69C56", "yellow": "DCCD77",
    "green": "A6DA64", "cyan": "78D3E3", "blue": "88AFFD",
    "purple": "BEA0FE", "pink": "FB89CD",
}
COLORS = {k: tuple(int(v[i:i + 2], 16) for i in (0, 2, 4)) for k, v in HEX.items()}
BG = COLORS["crust"]
ALPHABET = " .,:;-~=+*oxX%#@"
STEM = "quasar-earth-moon"


def clamp(v, lo=0.0, hi=1.0):
    return min(hi, max(lo, v))


def smoothstep(lo, hi, x):
    t = clamp((x - lo) / (hi - lo))
    return t * t * (3.0 - 2.0 * t)


def mix(a, b, t):
    t = clamp(t)
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def unit(v):
    n = math.sqrt(dot(v, v))
    return tuple(x / n for x in v)


# Parallel illumination in camera coordinates: right, up, towards the viewer.
# Identical for Earth, cloud tops, atmosphere and Moon. Aesthetic, not an ephemeris.
SUN = unit((-0.55, 0.24, 0.65))


def hash_noise(x, y, seed=0):
    n = (x * 374761393 + y * 668265263 + seed * 1442695041) & 0xFFFFFFFF
    n = ((n ^ (n >> 13)) * 1274126177) & 0xFFFFFFFF
    n ^= n >> 16
    return (n & 0xFFFFFFFF) / 4294967295.0


def noise(x, y, seed):
    ix, iy = math.floor(x), math.floor(y)
    fx, fy = x - ix, y - iy
    fx, fy = fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy)
    a = hash_noise(ix, iy, seed)
    b = hash_noise(ix + 1, iy, seed)
    c = hash_noise(ix, iy + 1, seed)
    d = hash_noise(ix + 1, iy + 1, seed)
    return (a + (b - a) * fx) * (1 - fy) + (c + (d - c) * fx) * fy


def fbm(x, y, seed):
    return (noise(x, y, seed) * 0.52 + noise(x * 2.03, y * 2.03, seed + 1) * 0.27
            + noise(x * 4.07, y * 4.07, seed + 2) * 0.14
            + noise(x * 8.11, y * 8.11, seed + 3) * 0.07)


def camera_basis(lon_degrees, lat_degrees):
    lon, lat = math.radians(lon_degrees), math.radians(lat_degrees)
    center = (math.cos(lat) * math.cos(lon), math.cos(lat) * math.sin(lon), math.sin(lat))
    east = (-math.sin(lon), math.cos(lon), 0.0)
    north = (-math.sin(lat) * math.cos(lon), -math.sin(lat) * math.sin(lon), math.cos(lat))
    return east, north, center


def lonlat(normal, basis):
    east, north, center = basis
    world = tuple(normal[0] * east[i] + normal[1] * north[i] + normal[2] * center[i] for i in range(3))
    return math.degrees(math.atan2(world[1], world[0])), math.degrees(math.asin(clamp(world[2], -1, 1)))


def polygons(geojson):
    for feature in geojson["features"]:
        geom = feature["geometry"]
        if geom["type"] == "Polygon":
            yield geom["coordinates"]
        elif geom["type"] == "MultiPolygon":
            yield from geom["coordinates"]
        else:
            raise ValueError("Expected polygon data, got " + geom["type"])


def land_mask():
    # This intermediate mask only answers geographic queries; it is never
    # composited into the final artwork. Major lakes are subtracted separately.
    mask = Image.new("L", (2160, 1080), 0)
    draw = ImageDraw.Draw(mask)
    def ring(points):
        return [((lon + 180) / 360 * (mask.width - 1), (90 - lat) / 180 * (mask.height - 1)) for lon, lat, *_ in points]
    land = json.loads((DATA / "ne_110m_land.geojson").read_text())
    lakes = json.loads((DATA / "ne_110m_lakes.geojson").read_text())
    for polygon in polygons(land):
        draw.polygon(ring(polygon[0]), fill=255)
        for hole in polygon[1:]:
            draw.polygon(ring(hole), fill=0)
    for polygon in polygons(lakes):
        draw.polygon(ring(polygon[0]), fill=0)
        for island in polygon[1:]:
            draw.polygon(ring(island), fill=255)
    return mask


def sample(image, lon, lat):
    x = (lon + 180.0) / 360.0 * (image.width - 1)
    y = (90.0 - lat) / 180.0 * (image.height - 1)
    return image.getpixel((round(clamp(x, 0, image.width - 1)), round(clamp(y, 0, image.height - 1))))


def cloud_cover(lon, lat, seed, amount):
    # Procedural broken cloud bands and two vortex-like systems. These are not
    # observations or a claim about the weather on any particular date.
    x = lon / 32.0
    y = lat / 21.0
    x += 0.52 * math.sin(math.radians(lat * 4.5))
    y += 0.23 * math.sin(math.radians(lon * 3.0))
    for cx, cy, strength in ((-1.8, 1.5, 2.4), (-0.3, -1.7, -1.9)):
        dx, dy = x - cx, y - cy
        r2 = dx * dx + dy * dy
        angle = strength * math.exp(-r2 / 1.2)
        x, y = cx + dx * math.cos(angle) - dy * math.sin(angle), cy + dx * math.sin(angle) + dy * math.cos(angle)
    n = fbm(x * 2.5, y * 3.1, seed + 400)
    # Tropical and midlatitude belts; the dry subtropics get fewer clouds.
    belt = 0.05 * math.exp(-((abs(lat) - 48) / 17) ** 2)
    belt += 0.025 * math.exp(-(lat / 10) ** 2)
    return smoothstep(0.55 - amount * 0.06, 0.76 - amount * 0.06, n + belt) * amount


def surface_color(lon, lat, is_land, detail):
    if not is_land:
        return mix(mix(COLORS["blue"], COLORS["border"], 0.25), COLORS["cyan"], detail * 0.30)
    # Schematic climate coloring, not a topographic or vegetation dataset.
    dry = (-19 < lon < 55 and 14 < lat < 33) or (110 < lon < 150 and -35 < lat < -18)
    dry = dry or (-77 < lon < -67 and -29 < lat < -17)
    if lat < -64 or (lat > 59 and -73 < lon < -12):
        return mix(COLORS["text"], COLORS["cyan"], 0.12)
    if dry:
        return mix(COLORS["yellow"], COLORS["orange"], detail * 0.12)
    if abs(lat) > 60:
        return mix(COLORS["green"], COLORS["subtext"], 0.50)
    return mix(COLORS["green"], COLORS["cyan"], 0.10 + 0.16 * detail)


def earth_cell(normal, mask, basis, seed, cloud_amount, jitter):
    lon, lat = lonlat(normal, basis)
    land = sample(mask, lon, lat) > 127
    detail = fbm(lon / 13, lat / 13, seed + 710)
    base = surface_color(lon, lat, land, detail)
    light = dot(normal, SUN)
    day = smoothstep(-0.035, 0.055, light)
    lambert = max(0.0, light) ** 0.60
    luminance = 0.085 + 0.90 * lambert
    color = mix(BG, base, luminance)
    if light < 0:
        color = mix(BG, mix(base, COLORS["purple"], 0.48), 0.08 if land else 0.055)
    cloud = cloud_cover(lon, lat, seed, cloud_amount)
    if cloud > 0.03:
        cloud_rgb = mix(COLORS["text"], COLORS["cyan"], 0.045)
        cloud_rgb = mix(BG, cloud_rgb, 0.10 + 0.86 * lambert)
        color = mix(color, cloud_rgb, cloud * 0.91)
    # A thin scattering rim, still only one character per grid cell.
    rim = (1.0 - normal[2]) ** 7 * day
    color = mix(color, mix(BG, COLORS["cyan"], 0.49), rim * 0.46)
    density = (0.20 + 0.56 * lambert + (0.09 if land else 0) + cloud * 0.24)
    density += (detail - 0.5) * 0.11 + (jitter - 0.5) * 0.10
    if light < 0:
        density = 0.12 + (0.11 if land else 0.02) + cloud * 0.06
    glyph = ALPHABET[round(clamp(density, 0.07, 1) * (len(ALPHABET) - 1))]
    return glyph, color


def moon_cell(normal, albedo, basis, jitter):
    lon, lat = lonlat(normal, basis)
    reflectance = sample(albedo, lon, lat) / 255.0
    # Stretch the albedo range so mare/highland contrast survives ASCII sampling.
    value = clamp((reflectance - 0.30) / 0.32)
    light = max(0.0, dot(normal, SUN)) ** 0.60
    gray = mix(COLORS["muted"], COLORS["text"], value)
    gray = mix(gray, COLORS["purple"], 0.11)
    color = mix(BG, gray, 0.045 + 0.94 * light * (0.32 + 0.68 * value))
    density = 0.13 + 0.78 * light * (0.25 + 0.75 * value) + (jitter - 0.5) * 0.06
    return ALPHABET[round(clamp(density) * (len(ALPHABET) - 1))], color


def resolve_font(requested):
    if requested:
        font = Path(requested).expanduser()
        if not font.is_file():
            raise ValueError("Font file does not exist: " + str(font))
        return font.resolve()
    for path in ("/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
                 "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono-Bold.ttf",
                 "/usr/share/fonts/dejavu/DejaVuSansMono-Bold.ttf"):
        if Path(path).is_file():
            return Path(path)
    try:
        # No shell, downloads, installation or arbitrary command evaluation.
        found = subprocess.run(["fc-match", "DejaVu Sans Mono:style=Bold", "--format=%{file}"],
                               check=True, capture_output=True, text=True, timeout=5).stdout.strip()
        if Path(found).is_file():
            return Path(found)
    except (OSError, subprocess.SubprocessError):
        pass
    raise ValueError("No font found. Supply --font /path/to/a/monospaced-font.ttf")


def build_scene(args, font_path):
    font = ImageFont.truetype(str(font_path), args.font_size)
    widths = [font.getlength(c) for c in "MiW.0@ "]
    if max(widths) - min(widths) > 0.05:
        raise ValueError("The supplied font is not monospaced.")
    cw = math.ceil(widths[0])
    ch = sum(font.getmetrics())
    cols, rows = args.width // cw, args.height // ch
    if cols < 100 or rows < 50:
        raise ValueError("Grid is too small; reduce the font size or increase image dimensions.")
    ox, oy = (args.width - cols * cw) // 2, (args.height - rows * ch) // 2
    mask = land_mask()
    albedo = Image.open(DATA / "lroc_color_poles_1k.jpg").convert("L")
    basis = camera_basis(args.longitude, args.latitude)
    moon_basis = camera_basis(0.0, 5.0)
    er = args.height * 0.365
    ex, ey = args.width * 0.275, args.height * 0.560
    mr = er * 0.273
    mx, my = args.width * 0.800, args.height * 0.210
    rng = random.Random(args.seed)
    stars = {}
    for _ in range(round(cols * rows * 0.0040)):
        col, row = rng.randrange(cols), rng.randrange(rows)
        px, py = ox + (col + 0.5) * cw, oy + (row + 0.5) * ch
        # Clear right-hand column, aligned with the accompanying lock config.
        if args.width * .58 < px < args.width * .84 and args.height * .33 < py < args.height * .72:
            continue
        bright = rng.random()
        glyph = "." if bright < .76 else "+" if bright < .94 else "*"
        hue = rng.choice(("text", "subtext", "purple", "cyan", "yellow"))
        stars[(col, row)] = (glyph, mix(BG, COLORS[hue], 0.22 + bright * 0.48))
    palette, palette_map = ["#" + HEX["crust"]], {BG: 0}
    lines, color_rows = [], []
    counts = {"earth": 0, "moon": 0, "atmosphere": 0, "stars": 0}
    for row in range(rows):
        chars, indices = [], []
        for col in range(cols):
            px, py = ox + (col + 0.5) * cw, oy + (row + 0.5) * ch
            u, v = (px - ex) / er, (ey - py) / er
            r2 = u * u + v * v
            mu, mv = (px - mx) / mr, (my - py) / mr
            mr2 = mu * mu + mv * mv
            jitter = hash_noise(col, row, args.seed + 900)
            if r2 <= 1.0:
                normal = (u, v, math.sqrt(max(0.0, 1.0 - r2)))
                glyph, color = earth_cell(normal, mask, basis, args.seed, args.cloud_amount, jitter)
                counts["earth"] += 1
            elif r2 < 1.025 ** 2:
                tangent = unit((u, v, 0.02))
                glow = max(0, dot(tangent, SUN))
                glyph, color = ".", mix(BG, COLORS["cyan"], 0.07 + glow * .28)
                counts["atmosphere"] += 1
            elif mr2 <= 1.0:
                normal = (mu, mv, math.sqrt(max(0.0, 1.0 - mr2)))
                glyph, color = moon_cell(normal, albedo, moon_basis, jitter)
                counts["moon"] += 1
            elif (col, row) in stars:
                glyph, color = stars[(col, row)]
                counts["stars"] += 1
            else:
                glyph, color = " ", BG
            # Small quantization keeps the ANSI/HTML exports compact while all
            # colors remain shades/mixes of the declared Quasar palette.
            if color != BG:
                color = tuple(round(c / 3) * 3 for c in color)
            if color not in palette_map:
                palette_map[color] = len(palette)
                palette.append("#" + "".join(f"{c:02X}" for c in color))
            chars.append(glyph)
            indices.append(palette_map[color])
        lines.append("".join(chars))
        color_rows.append(indices)
    scene = {
        "format": "quasar-ascii-grid-v1", "width": args.width, "height": args.height,
        "background": "#" + HEX["crust"], "cell_width": cw, "cell_height": ch,
        "origin_x": ox, "origin_y": oy, "columns": cols, "row_count": rows,
        "font_size": args.font_size, "font_name": font.getname(),
        "font_weight": 700 if "bold" in font.getname()[1].lower() else 400,
        "font_sha256": hashlib.sha256(font_path.read_bytes()).hexdigest(),
        "pillow_version": PILLOW_VERSION, "seed": args.seed,
        "earth_longitude": args.longitude, "earth_latitude": args.latitude,
        "sun_camera_direction": SUN, "cloud_amount": args.cloud_amount,
        "earth_center": [ex, ey], "earth_radius": er,
        "moon_center": [mx, my], "moon_radius": mr,
        "controls_column": "70% of monitor width; see hyprlock.conf",
        "quasar_palette": {k: "#" + v for k, v in HEX.items()},
        "counts": counts, "palette": palette, "rows": lines, "colors": color_rows,
    }
    return scene, font


def validate_scene(scene):
    assert len(scene["rows"]) == scene["row_count"] == len(scene["colors"])
    for line, row in zip(scene["rows"], scene["colors"]):
        assert len(line) == len(row) == scene["columns"]
        assert all(32 <= ord(c) <= 126 for c in line), "Non-ASCII visible character"
        assert all(0 <= i < len(scene["palette"]) for i in row)


def render_png(scene, font, destination):
    """This is the complete final rendering path: background + ASCII text."""
    image = Image.new("RGB", (scene["width"], scene["height"]), scene["background"])
    draw = ImageDraw.Draw(image)
    cw, ch = scene["cell_width"], scene["cell_height"]
    advance = font.getlength("M")
    inset = (cw - advance) / 2
    for row, (line, colors) in enumerate(zip(scene["rows"], scene["colors"])):
        y = scene["origin_y"] + row * ch
        for col, (glyph, color_id) in enumerate(zip(line, colors)):
            if glyph != " ":
                x = scene["origin_x"] + col * cw + inset
                draw.text((x, y), glyph, font=font, fill=scene["palette"][color_id], anchor="la")
    image.save(destination, optimize=True)


def rgb_escape(value, background=False):
    rgb = [int(value[i:i + 2], 16) for i in (1, 3, 5)]
    return f"\x1b[{48 if background else 38};2;{rgb[0]};{rgb[1]};{rgb[2]}m"


def export_text(scene, directory):
    (directory / f"{STEM}.txt").write_text("\n".join(scene["rows"]) + "\n", encoding="ascii")
    ansi = []
    bg = rgb_escape(scene["background"], background=True)
    for line, colors in zip(scene["rows"], scene["colors"]):
        ansi.append(bg)
        previous = None
        for glyph, color_id in zip(line, colors):
            if color_id != previous and glyph != " ":
                ansi.append(rgb_escape(scene["palette"][color_id]))
                previous = color_id
            ansi.append(glyph)
        ansi.append("\x1b[0m\n")
    (directory / f"{STEM}.ansi").write_text("".join(ansi), encoding="ascii")
    (directory / f"{STEM}.json").write_text(json.dumps(scene, separators=(",", ":")) + "\n")
    # One span per colored glyph, not a raster image. Empty runs are width-only
    # spans, preserving the exact grid even if browser font metrics differ.
    body = []
    for line, colors in zip(scene["rows"], scene["colors"]):
        body.append('<div class="row">')
        blanks = 0
        for glyph, color_id in zip(line, colors):
            if glyph == " ":
                blanks += 1
                continue
            if blanks:
                body.append(f'<span style="width:{blanks * scene["cell_width"]}px"></span>')
                blanks = 0
            body.append(f'<span style="color:{scene["palette"][color_id]}">{html.escape(glyph)}</span>')
        if blanks:
            body.append(f'<span style="width:{blanks * scene["cell_width"]}px"></span>')
        body.append('</div>')
    doc = f'''<!doctype html>
<html lang="en"><meta charset="utf-8"><title>Quasar ASCII Earth and Moon</title>
<style>
html,body {{ margin:0;background:{scene["background"]}; }}
.canvas {{ width:{scene["width"]}px;height:{scene["height"]}px;overflow:hidden; }}
.grid {{ padding:{scene["origin_y"]}px 0 0 {scene["origin_x"]}px; }}
.row {{ height:{scene["cell_height"]}px;line-height:{scene["cell_height"]}px;white-space:nowrap;
font:{scene["font_weight"]} {scene["font_size"]}px/{scene["cell_height"]}px "DejaVu Sans Mono",monospace;font-variant-ligatures:none; }}
.row span {{ display:inline-block;width:{scene["cell_width"]}px;height:{scene["cell_height"]}px;text-align:center;vertical-align:top; }}
</style><div class="canvas"><div class="grid">{''.join(body)}</div></div></html>'''
    (directory / f"{STEM}.html").write_text(doc)


def parse_args():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--output-dir", type=Path, default=Path("output"))
    p.add_argument("--width", type=int, default=3840)
    p.add_argument("--height", type=int, default=2160)
    p.add_argument("--font", help="Path to a monospaced TTF or OTF file")
    p.add_argument("--font-size", type=int, default=14)
    p.add_argument("--longitude", type=float, default=-30.0, help="Earth view center, degrees east")
    p.add_argument("--latitude", type=float, default=20.0, help="Earth view center, degrees north")
    p.add_argument("--cloud-amount", type=float, default=0.80, help="0 disables procedural clouds; range 0..1")
    p.add_argument("--seed", type=int, default=20261111)
    p.add_argument("--force", action="store_true", help="Replace existing named outputs in output-dir")
    args = p.parse_args()
    if not (1280 <= args.width <= 7680 and 720 <= args.height <= 4320):
        p.error("Image dimensions must be 1280..7680 by 720..4320")
    if not (8 <= args.font_size <= 40):
        p.error("Font size must be 8..40")
    if not (-180 <= args.longitude <= 180 and -90 <= args.latitude <= 90):
        p.error("Longitude/latitude outside valid ranges")
    if not 0 <= args.cloud_amount <= 1:
        p.error("Cloud amount must be in 0..1")
    return args


def main():
    args = parse_args()
    directory = args.output_dir.expanduser()
    outputs = [directory / f"{STEM}.{ext}" for ext in ("png", "txt", "ansi", "json", "html")]
    if not args.force and any(p.exists() for p in outputs):
        raise SystemExit("An output already exists. Choose another --output-dir or explicitly use --force.")
    font_path = resolve_font(args.font)
    scene, font = build_scene(args, font_path)
    validate_scene(scene)
    directory.mkdir(parents=True, exist_ok=True)
    render_png(scene, font, directory / f"{STEM}.png")
    export_text(scene, directory)
    print(f"Rendered {args.width}x{args.height}, {scene['columns']}x{scene['row_count']} ASCII cells")
    print(f"Font: {font_path}")
    print(f"ASCII glyphs: {sum(c != ' ' for row in scene['rows'] for c in row)}")
    print(f"Output: {directory.resolve()}")


if __name__ == "__main__":
    main()
