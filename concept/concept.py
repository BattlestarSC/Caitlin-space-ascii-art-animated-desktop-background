#!/usr/bin/env python3
"""Concept renders for the blue ringed-planet scene. Requires Pillow only.

NOT the renderer and NOT a parity reference. It exists so the scene can be
judged before any Rust is written. It deliberately reuses the text-conversion
method of quasar-ascii-earth/generate.py unchanged: every cell is shaded
first, then mapped to one glyph of ALPHABET and one colour that is a mix of
Quasar palette tokens; the only drawing call is ImageDraw.text with DejaVu
Sans Mono Bold at 14 px on a 3840x2160 crust background (426x127 cells).

Geometry: orthographic camera, x right, y up, z towards the viewer, lengths in
planet equatorial radii. One parallel sun lights every body. Each cell
collects fragments (planet, ring, moons, station, comet) with a depth and
alpha and composites them back to front.

    python3 -I concept/concept.py --out docs/concept            # all variants
    python3 -I concept/concept.py --out /tmp/c --only hero
"""
from __future__ import annotations

import argparse
import math
import random
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

# --- Shared with generate.py (verbatim semantics) ---------------------------
HEX = {
    "crust": "0F0E14", "mantle": "14131A", "base": "191820",
    "surface": "23212C", "border": "3F3D50", "muted": "9D99AD",
    "subtext": "BAB6C6", "text": "E4E0E9", "bright": "F3F1F6",
    "red": "FD8DA8", "orange": "F69C56", "yellow": "DCCD77",
    "green": "A6DA64", "cyan": "78D3E3", "blue": "88AFFD",
    "purple": "BEA0FE", "pink": "FB89CD",
}
C = {k: tuple(int(v[i:i + 2], 16) for i in (0, 2, 4)) for k, v in HEX.items()}
BG = C["crust"]
ALPHABET = " .,:;-~=+*oxX%#@"
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"


def clamp(v, lo=0.0, hi=1.0):
    return min(hi, max(lo, v))


def smoothstep(lo, hi, x):
    t = clamp((x - lo) / (hi - lo))
    return t * t * (3.0 - 2.0 * t)


def mix(a, b, t):
    t = clamp(t)
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def mixf(a, b, t):  # unrounded, for compositing
    t = clamp(t)
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def unit(v):
    n = math.sqrt(dot(v, v))
    return (v[0] / n, v[1] / n, v[2] / n)


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def add(a, b, s=1.0):
    return (a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s)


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


def glyph_for(density, lo=0.07):
    return ALPHABET[round(clamp(density, lo, 1) * (len(ALPHABET) - 1))]


# --- Planet ------------------------------------------------------------------
class Planet:
    """Oblate gas giant with a ring system in its equatorial plane."""

    def __init__(self, tilt_deg, roll_deg, oblate, spin_deg, ring_tint, seed):
        b, r = math.radians(tilt_deg), math.radians(roll_deg)

        def roll(v):
            return (v[0] * math.cos(r) - v[1] * math.sin(r), v[0] * math.sin(r) + v[1] * math.cos(r), v[2])
        # Spin axis tipped towards the viewer by tilt_deg: the rings open by that angle.
        self.axis = roll((0.0, math.cos(b), math.sin(b)))
        self.e1 = roll((1.0, 0.0, 0.0))
        self.e2 = cross(self.axis, self.e1)
        self.c2 = (1.0 - oblate) ** 2
        self.spin = spin_deg
        self.tint = ring_tint
        self.seed = seed

    def local(self, p):
        return dot(p, self.e1), dot(p, self.e2), dot(p, self.axis)

    def hit(self, o, d):
        """Nearest-to-viewer intersection parameter of the ray o + s*d (or None)."""
        o1, o2, o3 = self.local(o)
        d1, d2, d3 = self.local(d)
        a = d1 * d1 + d2 * d2 + d3 * d3 / self.c2
        b = 2 * (o1 * d1 + o2 * d2 + o3 * d3 / self.c2)
        c = o1 * o1 + o2 * o2 + o3 * o3 / self.c2 - 1
        disc = b * b - 4 * a * c
        if disc < 0:
            return None
        sq = math.sqrt(disc)
        return (-b - sq) / (2 * a), (-b + sq) / (2 * a)

    def closest(self, o, d):
        """Smallest ellipsoid 'radius' along the ray: < 1 inside the body, 1.02 just outside the limb."""
        o1, o2, o3 = self.local(o)
        d1, d2, d3 = self.local(d)
        a = d1 * d1 + d2 * d2 + d3 * d3 / self.c2
        b = 2 * (o1 * d1 + o2 * d2 + o3 * d3 / self.c2)
        c = o1 * o1 + o2 * o2 + o3 * o3 / self.c2
        return math.sqrt(max(0.0, c - b * b / (4 * a)))

    def blocks_sun(self, p, sun):
        h = self.hit(p, sun)
        return h is not None and h[1] > 1e-4

    def normal(self, p):
        p1, p2, p3 = self.local(p)
        return unit(add(add((self.e1[0] * p1, self.e1[1] * p1, self.e1[2] * p1), self.e2, p2), self.axis, p3 / self.c2))

    # Optical depth by radius, Saturn-like proportions with gaps exaggerated so
    # they survive a 9x17 px cell grid.
    @staticmethod
    def tau(r):
        if r < 1.24 or r > 2.345:
            return 0.0
        if r < 1.525:  # C ring: faint, ringlets
            return 0.07 + 0.05 * (0.5 + 0.5 * math.sin(r * 140))
        if r < 1.95:  # B ring: dense, banded
            return 1.1 + 0.6 * math.sin(r * 47) + 0.3 * math.sin(r * 131)
        if r < 2.03:  # Cassini Division
            return 0.06
        if r < 2.27:  # A ring with an exaggerated Encke Gap
            if 2.200 < r < 2.218:
                return 0.04
            return 0.45 + 0.12 * math.sin(r * 160)
        if 2.318 < r < 2.336:  # F ring
            return 0.35
        return 0.0

    def ring_color(self, r):
        if self.tint == "icy":
            base = mix(C["text"], C["cyan"], 0.22)
            if r < 1.525:
                return mix(C["muted"], C["blue"], 0.25)
            return mix(base, C["subtext"], 0.25) if r > 2.03 else base
        # warm (default): Saturn-like beige from yellow + subtext, purple-grey C ring
        if r < 1.525:
            return mix(C["muted"], C["purple"], 0.18)
        if r < 1.95:
            return mix(C["subtext"], C["yellow"], 0.38 + 0.12 * math.sin(r * 23))
        return mix(C["subtext"], C["yellow"], 0.18)

    def band(self, lat, lon):
        """Zone/belt structure: returns (rgb, brightness 0..1)."""
        warp = 2.6 * (fbm(lon / 22.0, lat / 6.0, self.seed + 40) - 0.5)
        w = math.radians(lat + warp)
        zone = 0.5 + 0.5 * math.cos(w * 9.0 + 0.7 * math.sin(w * 3.0))
        fine = fbm(lon / 9.0, lat / 1.6, self.seed + 50)
        deep = mix(C["blue"], C["border"], 0.18)
        rgb = mix(deep, C["cyan"], 0.10 + 0.34 * zone + 0.10 * fine)
        rgb = mix(rgb, C["purple"], 0.20 * (1 - zone))
        alat = abs(lat)
        if alat < 7:  # bright equatorial zone
            rgb = mix(rgb, mix(C["cyan"], C["text"], 0.35), 0.35 * (1 - alat / 7))
        if alat > 66:  # darker polar hood
            rgb = mix(rgb, mix(C["blue"], C["purple"], 0.45), smoothstep(66, 80, alat) * 0.45)
            rgb = mix(rgb, C["border"], smoothstep(78, 90, alat) * 0.15)
        bright = 0.25 + 0.5 * zone + 0.25 * fine
        # One long-lived white storm and a smaller dark oval, both carried by rotation.
        for slon, slat, rx, ry, col, amt in ((40.0, -27.0, 9.0, 3.6, mix(C["text"], C["cyan"], 0.25), 0.85),
                                            (-70.0, 34.0, 4.5, 2.0, mix(C["border"], C["purple"], 0.35), 0.7)):
            dlon = (lon - slon + 180) % 360 - 180
            q = (dlon / rx) ** 2 + ((lat - slat) / ry) ** 2
            if q < 1.0:
                t = (1 - q) ** 1.5 * amt
                rgb = mix(rgb, col, t)
                bright = bright + (1.0 - bright) * t if amt > 0.8 else bright * (1 - 0.6 * t)
        return rgb, bright


# --- Scene objects -----------------------------------------------------------
class Moon:
    def __init__(self, center, radius, kind, seed):
        self.c, self.r, self.kind, self.seed = center, radius, kind, seed

    def hit(self, o, d):
        oc = add(o, self.c, -1)
        b = dot(oc, d)
        c = dot(oc, oc) - self.r * self.r
        disc = b * b - c
        if disc < 0:
            return None
        sq = math.sqrt(disc)
        return -b - sq, -b + sq

    def shade(self, n, sun, lit_factor, jitter):
        lon = math.degrees(math.atan2(n[0], n[2]))
        lat = math.degrees(math.asin(clamp(n[1], -1, 1)))
        light = max(0.0, dot(n, sun)) ** 0.60 * lit_factor
        if self.kind == "ice":
            v = 0.75 + 0.25 * fbm(lon / 30, lat / 30, self.seed)
            rgb = mix(mix(C["muted"], C["text"], v), C["cyan"], 0.20)
        elif self.kind == "haze":
            v = 0.6 + 0.15 * math.cos(math.radians(lat) * 3)
            rgb = mix(C["orange"], C["yellow"], 0.35 + 0.2 * (lat > 40))
            light = light * (0.55 + 0.45 * n[2] ** 0.4)  # hazy limb
        elif self.kind == "twotone":
            dark = smoothstep(0.15, -0.25, n[0] + 0.25 * (fbm(lon / 20, lat / 20, self.seed) - 0.5))
            v = 0.75 - 0.6 * dark
            rgb = mix(mix(C["subtext"], C["text"], 0.4), mix(C["border"], C["orange"], 0.25), dark)
        else:  # rock: as generate.py's Moon, procedural albedo instead of the NASA map
            v = clamp((fbm(lon / 18, lat / 18, self.seed) - 0.30) / 0.45)
            rgb = mix(mix(C["muted"], C["text"], v), C["purple"], 0.11)
        color = mixf(BG, rgb, 0.045 + 0.94 * light * (0.32 + 0.68 * v))
        density = 0.13 + 0.78 * light * (0.25 + 0.75 * v) + (jitter - 0.5) * 0.06
        return color, density


class Station:
    """Von Braun / Bonestell 1952 wheel: torus, three spokes, hub, mirror ring."""

    R, RT, RS, RH, HH = 1.0, 0.17, 0.045, 0.16, 0.30

    def __init__(self, center, scale, axis, spin_deg):
        self.c, self.s = center, scale
        self.w = unit(axis)
        up = (0.0, 1.0, 0.0) if abs(self.w[1]) < 0.9 else (1.0, 0.0, 0.0)
        u = unit(cross(up, self.w))
        v = cross(self.w, u)
        a = math.radians(spin_deg)
        self.u = add((u[0] * math.cos(a), u[1] * math.cos(a), u[2] * math.cos(a)), v, math.sin(a))
        self.v = cross(self.w, self.u)
        self.extent = scale * (self.R + self.RT + 0.1)

    def to_local(self, p):
        q = add(p, self.c, -1)
        return dot(q, self.u) / self.s, dot(q, self.v) / self.s, dot(q, self.w) / self.s

    def sdf(self, p):
        x, y, z = p
        rho = math.hypot(x, y)
        torus = math.hypot(rho - self.R, z) - self.RT
        best, mat = torus, 0
        # Flat solar-mirror ring just inside the torus, offset along the axis.
        mirror = max(abs(z - 0.10) - 0.012, abs(rho - 0.70) - 0.06)
        if mirror < best:
            best, mat = mirror, 1
        for k in range(3):
            ang = math.radians(90 + 120 * k)
            dx, dy = math.cos(ang), math.sin(ang)
            t = clamp(x * dx + y * dy, 0.0, self.R)
            sp = math.sqrt((x - t * dx) ** 2 + (y - t * dy) ** 2 + z * z) - self.RS
            if sp < best:
                best, mat = sp, 2
        hub = max(rho - self.RH, abs(z) - self.HH)
        if hub < best:
            best, mat = hub, 2
        mast = max(math.hypot(x, y) - 0.03, abs(z - 0.45) - 0.18)
        if mast < best:
            best, mat = mast, 2
        return best, mat

    def normal_local(self, p):
        e = 0.004
        return unit(tuple(self.sdf(add(p, d, e))[0] - self.sdf(add(p, d, -e))[0]
                          for d in ((1, 0, 0), (0, 1, 0), (0, 0, 1))))

    def sample(self, X, Y, sun):
        """Orthographic ray at camera (X, Y): (depth, rgb, density) or None."""
        o = (X, Y, self.c[2] + self.extent * 1.5)
        lo = self.to_local(o)
        dl = (-self.w[0] * 0 + dot((0, 0, -1), self.u), dot((0, 0, -1), self.v), dot((0, 0, -1), self.w))
        t = 0.0
        for _ in range(90):
            p = add(lo, dl, t)
            d, mat = self.sdf(p)
            if d < 0.002:
                break
            t += d
            if t > 4.0:
                return None
        else:
            return None
        nl = self.normal_local(p)
        n = unit(add(add((self.u[0] * nl[0], self.u[1] * nl[0], self.u[2] * nl[0]), self.v, nl[1]), self.w, nl[2]))
        light = max(0.0, dot(n, sun)) ** 0.6
        x, y, z = p
        if mat == 1:
            rgb = mix(C["border"], C["blue"], 0.35)
            light = 0.35 + 0.65 * light
        elif mat == 0:
            rgb = mix(C["subtext"], C["text"], 0.5)
            phi = math.atan2(y, x)
            rho = math.hypot(x, y)
            # Dark band on the inner face (as in the painting) and window ports on the outside.
            if rho < self.R - self.RT * 0.35:
                rgb = mix(C["border"], C["surface"], 0.4)
            elif abs(z) < 0.07 and (phi * 24 / math.pi) % 2 < 0.55:
                rgb = C["border"]
            elif (phi * 12 / math.pi) % 1 < 0.06:  # module seams
                rgb = mix(rgb, C["muted"], 0.6)
        else:
            rgb = mix(C["text"], C["bright"], 0.4)
        color = mixf(BG, rgb, 0.08 + 0.90 * light)
        density = 0.18 + 0.70 * light
        depth = o[2] - t * self.s
        return depth, color, density


class Comet:
    def __init__(self, head_px, length_px, sun, curve=0.12, coma_px=10.0):
        self.h = head_px
        tx, ty = -sun[0], sun[1]  # anti-sunward, screen y down
        n = math.hypot(tx, ty)
        self.t = (tx / n, ty / n)
        self.p = (-self.t[1], self.t[0])
        self.L, self.curve, self.coma = length_px, curve, coma_px

    def intensity(self, x, y):
        dx, dy = x - self.h[0], y - self.h[1]
        along = dx * self.t[0] + dy * self.t[1]
        across = dx * self.p[0] + dy * self.p[1]
        rr = math.hypot(dx, dy)
        coma = math.exp(-(rr / self.coma) ** 2) * 1.4 + math.exp(-rr / (self.coma * 3.5)) * 0.25
        ion = dust = 0.0
        if along > 0:
            f = along / self.L
            w = 6.0 + along * 0.014
            ion = 0.85 * math.exp(-f * 2.2) * math.exp(-(across / w) ** 2)
            ad = across - self.curve * f * f * self.L
            wd = 11.0 + along * 0.06
            dust = 0.95 * math.exp(-f * 3.2) * math.exp(-(ad / wd) ** 2)
        return coma, ion, dust

    def sample_cell(self, x0, y0, cw, ch):
        acc = [0.0, 0.0, 0.0]
        n = 0
        for sy in range(5):
            for sx in range(3):
                c = self.intensity(x0 + (sx + 0.5) * cw / 3, y0 + (sy + 0.5) * ch / 5)
                acc = [a + b for a, b in zip(acc, c)]
                n += 1
        coma, ion, dust = (a / n for a in acc)
        total = coma + ion + dust
        if total < 0.035:
            return None
        rgb = mixf(mix(C["blue"], C["cyan"], 0.5), mix(C["text"], C["yellow"], 0.30), dust / (ion + dust + 1e-9))
        rgb = mixf(rgb, C["bright"], clamp(coma / (total + 1e-9)))
        alpha = clamp(total * 1.6)
        return mixf(BG, rgb, 0.25 + 0.75 * clamp(total)), 0.08 + 0.95 * clamp(total), alpha


# --- Composition -------------------------------------------------------------
def render(cfg, out: Path, font):
    W, H = 3840, 2160
    widths = [font.getlength(c) for c in "MiW.0@ "]
    assert max(widths) - min(widths) < 0.05
    cw, ch = math.ceil(widths[0]), sum(font.getmetrics())
    cols, rows = W // cw, H // ch
    ox, oy = (W - cols * cw) // 2, (H - rows * ch) // 2
    sun = unit(cfg["sun"])
    pcx, pcy, R = cfg["center"][0] * W, cfg["center"][1] * H, cfg["radius"] * H
    planet = Planet(cfg["tilt"], cfg["roll"], cfg.get("oblate", 0.08), cfg.get("spin", 0.0),
                    cfg.get("rings", "warm"), cfg.get("seed", 7))
    moons = [Moon(*m) for m in cfg.get("moons", [])]
    station = Station(*cfg["station"]) if cfg.get("station") else None
    comet = None
    if cfg.get("comet"):
        hx, hy, length = cfg["comet"]
        comet = Comet((hx * W, hy * H), length * W, sun)
    seed = cfg.get("seed", 7)
    rng = random.Random(20261111 + seed)
    stars = {}
    for _ in range(round(cols * rows * 0.0040)):
        col, row = rng.randrange(cols), rng.randrange(rows)
        bright = rng.random()
        glyph = "." if bright < .76 else "+" if bright < .94 else "*"
        hue = rng.choice(("text", "subtext", "purple", "cyan", "yellow"))
        stars[(col, row)] = (glyph, mix(BG, C[hue], 0.22 + bright * 0.48))
    view = (0.0, 0.0, 1.0)
    lit_face = (dot(planet.axis, sun) > 0) == (dot(planet.axis, view) > 0)
    mu_v = max(0.05, abs(planet.axis[2]))
    mu_s = max(0.05, abs(dot(planet.axis, sun)))

    def ring_transmission(p):
        """Fraction of sunlight reaching point p through the ring plane."""
        dn = dot(sun, planet.axis)
        if planet.tint == "none" or abs(dn) < 1e-6:
            return 1.0
        s = -dot(p, planet.axis) / dn
        if s <= 0:
            return 1.0
        q = add(p, sun, s)
        return math.exp(-planet.tau(math.sqrt(dot(q, q))) / mu_s * 0.9)

    def moon_shadow(p):
        for m in moons:
            h = m.hit(p, sun)
            if h and h[1] > 0:
                return 0.08
        return 1.0

    lines, colors = [], []
    for row in range(rows):
        line, crow = [], []
        for col in range(cols):
            px, py = ox + (col + 0.5) * cw, oy + (row + 0.5) * ch
            X, Y = (px - pcx) / R, (pcy - py) / R
            o, d = (X, Y, 50.0), (0.0, 0.0, -1.0)
            jitter = hash_noise(col, row, seed + 900)
            frags = []  # (depth z, rgb, density, alpha)
            # Planet
            h = planet.hit(o, d)
            zp = None
            if h:
                zp = 50.0 - h[0]
                p = (X, Y, zp)
                n = planet.normal(p)
                l1, l2, l3 = planet.local(p)
                lat = math.degrees(math.atan2(l3 / planet.c2, math.hypot(l1, l2)))
                lon = (math.degrees(math.atan2(l2, l1)) + planet.spin) % 360 - 180
                rgb, bright = planet.band(lat, lon)
                light = dot(n, sun)
                shadow = ring_transmission(p) * moon_shadow(p)
                lam = max(0.0, light) ** 0.60 * shadow
                limb = 0.80 + 0.20 * max(0.0, n[2]) ** 0.5
                color = mixf(BG, rgb, (0.085 + 0.90 * lam) * limb)
                day = smoothstep(-0.035, 0.055, light)
                if light < 0:
                    color = mixf(BG, mix(rgb, C["purple"], 0.48), 0.06)
                rim = (1.0 - n[2]) ** 7 * day
                color = mixf(color, mix(BG, C["cyan"], 0.49), rim * 0.46)
                dens = 0.24 + 0.70 * lam + (bright - 0.5) * 0.18 + (jitter - 0.5) * 0.10
                if light < 0:
                    dens = 0.10 + 0.04 * bright
                frags.append((zp, color, dens, 1.0))
            elif planet.closest(o, d) < 1.0 + clamp(20.0 / R, 0.004, 0.025):
                # thin scattering halo around the oblate limb, as generate.py's atmosphere ring
                tng = unit((X, Y, 0.02))
                glow = max(0.0, dot(tng, sun))
                frags.append((-0.5, mixf(BG, C["cyan"], 0.07 + glow * 0.28), 0.12, 0.9))
            # Rings
            if planet.tint != "none" and abs(planet.axis[2]) > 1e-6:
                zr = -(X * planet.axis[0] + Y * planet.axis[1]) / planet.axis[2]
                q = (X, Y, zr)
                r = math.sqrt(dot(q, q))
                tau = planet.tau(r)
                if tau > 0 and (zp is None or zr > zp or not h):
                    alpha = 1 - math.exp(-tau / mu_v)
                    if lit_face:
                        refl = (1 - math.exp(-tau / mu_s)) ** 0.6
                    else:
                        refl = 0.30 * math.exp(-tau / mu_s) * (1 - math.exp(-tau))  # diffuse transmission
                    if planet.blocks_sun(q, sun):
                        refl *= 0.05
                    grain = fbm(r * 60.0, 0.0, seed + 70)
                    rgb = planet.ring_color(r)
                    color = mixf(BG, rgb, 0.05 + 0.80 * refl * (0.9 + 0.2 * grain))
                    dens = 0.08 + 0.58 * refl + (grain - 0.5) * 0.06 + (jitter - 0.5) * 0.06
                    frags.append((zr, color, dens, alpha))
            # Moons (with planet eclipse)
            for m in moons:
                mh = m.hit(o, d)
                if mh:
                    zm = 50.0 - mh[0]
                    pm = (X, Y, zm)
                    nm = unit(add(pm, m.c, -1))
                    lit = 0.06 if planet.blocks_sun(pm, sun) else 1.0
                    mc, md = m.shade(nm, sun, lit, jitter)
                    frags.append((zm, mc, md, 1.0))
            # Station (supersampled for coverage)
            if station:
                sx, sy = (station.c[0] * R + pcx, pcy - station.c[1] * R)
                ext = station.extent * R
                if abs(px - sx) < ext + cw and abs(py - sy) < ext + ch:
                    hits = []
                    for ssy in range(5):
                        for ssx in range(3):
                            qx = (px - cw / 2 + (ssx + 0.5) * cw / 3 - pcx) / R
                            qy = (pcy - (py - ch / 2 + (ssy + 0.5) * ch / 5)) / R
                            s = station.sample(qx, qy, sun)
                            if s:
                                hits.append(s)
                    if hits:
                        cov = len(hits) / 15
                        zs = max(hh[0] for hh in hits)
                        rgb = tuple(sum(hh[1][i] for hh in hits) / len(hits) for i in range(3))
                        dn = sum(hh[2] for hh in hits) / len(hits)
                        frags.append((zs, rgb, dn, clamp(cov * 1.4)))
            # Composite back to front over the star field / comet
            frags.sort(key=lambda f: f[0])
            if comet and not any(f[3] > 0.9 for f in frags):
                cs = comet.sample_cell(px - cw / 2, py - ch / 2, cw, ch)
                if cs:
                    frags.insert(0, (-1e9, cs[0], cs[1], cs[2]))
            if not frags or sum(f[3] for f in frags) < 0.03:
                glyph, color = stars.get((col, row), (" ", BG))
            else:
                color, dens = BG, 0.0
                for _, fc, fd, fa in frags:
                    color = mixf(color, fc, fa)
                    dens = dens + (fd - dens) * fa
                color = tuple(round(c) for c in color)
                glyph = glyph_for(dens)
                if glyph == " ":
                    color = BG
            if color != BG:
                color = tuple(min(255, round(c / 3) * 3) for c in color)
            line.append(glyph)
            crow.append(color)
        lines.append("".join(line))
        colors.append(crow)
    image = Image.new("RGB", (W, H), BG)
    draw = ImageDraw.Draw(image)
    inset = (cw - font.getlength("M")) / 2
    for row, (line, crow) in enumerate(zip(lines, colors)):
        y = oy + row * ch
        for col, (g, c) in enumerate(zip(line, crow)):
            if g != " ":
                draw.text((ox + col * cw + inset, y), g, font=font, fill=c, anchor="la")
    out.mkdir(parents=True, exist_ok=True)
    image.save(out / f"{cfg['name']}.png", optimize=True)
    (out / f"{cfg['name']}.txt").write_text("\n".join(lines) + "\n", encoding="ascii")
    print(f"{cfg['name']}: {cols}x{rows} cells, {sum(c != ' ' for l in lines for c in l)} glyphs")


SUN_CLASSIC = (-0.55, 0.24, 0.65)  # generate.py's light
VARIANTS = [
    # A: hero. Planet left of centre, rings spanning ~85 % of the width, four moons, one comet.
    dict(name="concept-a-hero", center=(0.47, 0.53), radius=0.30, tilt=21, roll=-13, spin=0,
         sun=SUN_CLASSIC, rings="warm", seed=7, comet=(0.10, 0.12, 0.13),
         moons=[((2.75, 1.05, 0.6), 0.075, "ice", 11), ((-2.9, -0.55, -0.4), 0.11, "haze", 12),
                ((1.9, -1.15, 0.9), 0.06, "rock", 13), ((-1.55, 1.25, -1.0), 0.085, "twotone", 14)]),
    # B: close and dramatic. Planet low-left and cropped, rings sweeping off the top right, icy rings.
    dict(name="concept-b-close", center=(0.33, 0.70), radius=0.50, tilt=13, roll=17, spin=120,
         sun=(-0.80, 0.30, 0.42), rings="icy", seed=8, comet=(0.80, 0.14, 0.10),
         moons=[((1.85, 0.62, 0.8), 0.055, "ice", 21), ((0.55, 0.95, -1.4), 0.05, "rock", 22)]),
    # C: A plus the optional von Braun wheel, orbiting in front of the planet's lit hemisphere.
    dict(name="concept-c-station", center=(0.47, 0.53), radius=0.30, tilt=21, roll=-13, spin=0,
         sun=SUN_CLASSIC, rings="warm", seed=7, comet=(0.62, 0.08, 0.11),
         moons=[((2.75, 1.05, 0.6), 0.075, "ice", 11), ((-2.9, -0.55, -0.4), 0.11, "haze", 12),
                ((1.9, -1.15, 0.9), 0.06, "rock", 13), ((-1.55, 1.25, -1.0), 0.085, "twotone", 14)],
         station=((-1.85, 1.10, 2.5), 0.30, (0.45, 0.50, 0.74), 15)),
    # D: station close-up over the planet's limb, framed like Bonestell's painting, to judge the sprite.
    dict(name="concept-d-station-closeup", center=(0.62, 2.35), radius=2.05, tilt=9, roll=8, spin=60,
         sun=SUN_CLASSIC, rings="none", seed=9,
         station=((-0.15, 0.93, 3.0), 0.12, (0.42, 0.55, 0.72), 12)),
]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", type=Path, default=Path("output/concept"))
    ap.add_argument("--only", help="render variants whose name contains this")
    args = ap.parse_args()
    font = ImageFont.truetype(FONT, 14)
    for cfg in VARIANTS:
        if not args.only or args.only in cfg["name"]:
            render(cfg, args.out, font)


if __name__ == "__main__":
    main()
