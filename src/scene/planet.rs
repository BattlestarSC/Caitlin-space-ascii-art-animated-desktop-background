//! The blue ringed planet (concept B plus the optional station), shaded with
//! the text-conversion method of the original artwork: every cell is shaded
//! first, then mapped to one glyph of `ALPHABET` by density and to one colour
//! mixed from Quasar tokens.
//!
//! Geometry: orthographic camera, x right, y up, z towards the viewer,
//! lengths in planet equatorial radii, the planet's centre at the origin.
//! One parallel sun (the Earth scene's: classic swing or the real sun) lights
//! every body. Each cell collects fragments (planet, rings, moons, station)
//! with a depth and an alpha and composites them back to front.
//!
//! Motion, all pure functions of time:
//! - the camera orbit of the Earth scene (period `orbit_minutes`) slowly
//!   changes the ring opening and roll and moves the planet a little across
//!   the screen, and turns the star field;
//! - the planet spins (`spin_minutes`); its gas bands also drift at
//!   latitude-dependent speeds and the turbulence evolves;
//! - storms are carried by their band; small ones form and fade;
//! - three moons orbit near the ring plane;
//! - optional: the station follows its track and spins; a ferry docks 1–3
//!   times per UTC day; comets cross the sky now and then.

use std::f64::consts::{PI, TAU};

use crate::flares::Activity;
use crate::grid::{Cell, Grid};
use crate::noise::{hash_noise, smoothstep, unit_f64};
use crate::palette::*;

use super::earth::{dot, glyph_for, unit, V3};
use super::layout::Layout;
use super::{Counts, SceneParams, View};

type F3 = [f64; 3];

#[inline]
fn f3(c: Rgb) -> F3 {
    [c[0] as f64, c[1] as f64, c[2] as f64]
}

#[inline]
fn mixf(a: F3, b: F3, t: f64) -> F3 {
    let t = clamp01(t);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

#[inline]
fn rgb(c: F3) -> Rgb {
    [c[0].round().clamp(0.0, 255.0) as u8, c[1].round().clamp(0.0, 255.0) as u8, c[2].round().clamp(0.0, 255.0) as u8]
}

#[inline]
fn add(a: V3, b: V3, s: f64) -> V3 {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}

#[inline]
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

#[inline]
fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// Rotate `v` about the unit axis `k` by `a` radians (Rodrigues).
fn rotate(v: V3, k: V3, a: f64) -> V3 {
    let (c, s) = (a.cos(), a.sin());
    add(add(scale(v, c), cross(k, v), s), k, dot(k, v) * (1.0 - c))
}

#[inline]
fn wrap180(d: f64) -> f64 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}

/// Value noise that repeats every `period` lattice cells in x, so it can be
/// wrapped around the planet without a seam.
#[inline]
fn pnoise(x: f64, y: f64, period: i64, seed: i64) -> f64 {
    let (ix, iy) = (x.floor(), y.floor());
    let (mut fx, mut fy) = (x - ix, y - iy);
    fx = fx * fx * (3.0 - 2.0 * fx);
    fy = fy * fy * (3.0 - 2.0 * fy);
    let i0 = (ix as i64).rem_euclid(period);
    let i1 = (i0 + 1) % period;
    let j = iy as i64;
    let a = hash_noise(i0, j, seed);
    let b = hash_noise(i1, j, seed);
    let c = hash_noise(i0, j + 1, seed);
    let d = hash_noise(i1, j + 1, seed);
    (a + (b - a) * fx) * (1.0 - fy) + (c + (d - c) * fx) * fy
}

/// Four octaves of `pnoise`; `u` is longitude in turns (0..1).
fn pfbm(u: f64, y: f64, period: i64, seed: i64) -> f64 {
    let x = u * period as f64;
    pnoise(x, y, period, seed) * 0.52
        + pnoise(x * 2.0, y * 2.0, period * 2, seed + 1) * 0.27
        + pnoise(x * 4.0, y * 4.0, period * 4, seed + 2) * 0.14
        + pnoise(x * 8.0, y * 8.0, period * 8, seed + 3) * 0.07
}

// --- Time model -----------------------------------------------------------

/// Length of one turbulence generation; consecutive generations cross-fade.
const GEN_SECS: f64 = 3.0 * 3600.0;
/// Station track period and wheel rotation period.
const STATION_ORBIT_SECS: f64 = 3.0 * 3600.0;
const STATION_SPIN_SECS: f64 = 6.0 * 60.0;
/// Station size in planet radii (wheel radius).
const STATION_SCALE: f64 = 0.15;
/// Ferry length in planet radii.
const FERRY_SCALE: f64 = 0.10;
const FERRY_MOVE_SECS: f64 = 240.0;

/// Zonal wind relative to the planet's rotation, degrees per hour.
#[inline]
fn wind(lat: f64) -> f64 {
    4.0 * (lat.to_radians() * 6.0).cos() + 1.5 * (lat.to_radians() * 2.0).cos()
}

#[derive(Clone, Copy, Debug)]
enum MoonKind {
    Ice,
    Rock,
    Haze,
}

struct MoonDef {
    a: f64,
    r: f64,
    period_h: f64,
    incl: f64,
    phase0: f64,
    kind: MoonKind,
    seed: i64,
}

const MOONS: [MoonDef; 3] = [
    MoonDef { a: 2.75, r: 0.055, period_h: 0.95, incl: 2.0, phase0: 0.4, kind: MoonKind::Ice, seed: 21 },
    MoonDef { a: 3.30, r: 0.050, period_h: 4.5, incl: 6.0, phase0: 2.3, kind: MoonKind::Rock, seed: 22 },
    MoonDef { a: 4.10, r: 0.062, period_h: 11.0, incl: 14.0, phase0: 4.4, kind: MoonKind::Haze, seed: 23 },
];

struct MoonNow {
    c: V3,
    r: f64,
    kind: MoonKind,
    seed: i64,
    /// Texture frame (tidally locked: it turns with the orbit).
    t1: V3,
    t2: V3,
    t3: V3,
}

struct Storm {
    lon: f64,
    lat: f64,
    rx: f64,
    ry: f64,
    bright: bool,
    amt: f64,
}

/// Station pose at one instant.
#[derive(Clone, Copy)]
pub struct StationNow {
    pub c: V3,
    u: V3,
    v: V3,
    pub w: V3,
    extent: f64,
}

/// Everything time-dependent for one instant and layout.
pub struct Geo {
    pub pcx: f64,
    pub pcy: f64,
    /// Planet equatorial radius in pixels.
    pub r: f64,
    axis: V3,
    e1: V3,
    e2: V3,
    c2: f64,
    sun: V3,
    spin: f64,
    secs: f64,
    seed: i64,
    lit_face: bool,
    mu_v: f64,
    mu_s: f64,
    moons: Vec<MoonNow>,
    storms: Vec<Storm>,
    pub station: Option<StationNow>,
    aurora: Activity,
}

impl Geo {
    pub fn new(p: &SceneParams, v: &View, l: &Layout, t: f64, aurora: Activity) -> Geo {
        let dt = t - p.epoch;
        let u = TAU * dt / (p.orbit_minutes * 60.0).max(60.0);
        let d = &l.design;
        let (dw, dh) = (d.x1 - d.x0, d.y1 - d.y0);
        // Perspective drift: the camera's orbit moves the planet slightly
        // across the screen and changes how far the rings open.
        let pcx = d.x0 + dw * (0.33 + 0.012 * u.sin());
        let pcy = d.y0 + dh * (0.70 + 0.008 * (u + 0.6).cos());
        let r = dh * 0.50 * (1.0 + 0.015 * (u + 1.1).sin());
        let tilt = (13.0 + 4.0 * u.sin()).to_radians();
        let roll = (17.0 + 3.0 * (u * 0.5 + 0.4).cos()).to_radians();
        let rz = |w: V3| -> V3 { [w[0] * roll.cos() - w[1] * roll.sin(), w[0] * roll.sin() + w[1] * roll.cos(), w[2]] };
        let axis = rz([0.0, tilt.cos(), tilt.sin()]);
        let e1 = rz([1.0, 0.0, 0.0]);
        let e2 = cross(axis, e1);
        let sun = v.sun;
        let spin = (360.0 * dt / (p.spin_minutes * 60.0).max(60.0)).rem_euclid(360.0);
        let view = [0.0, 0.0, 1.0];
        let lit_face = (dot(axis, sun) > 0.0) == (dot(axis, view) > 0.0);
        let mu_v = axis[2].abs().max(0.05);
        let mu_s = dot(axis, sun).abs().max(0.05);

        let moons = MOONS
            .iter()
            .map(|m| {
                let ph = m.phase0 + TAU * dt / (m.period_h * 3600.0);
                let i = m.incl.to_radians();
                let p2 = add(scale(e2, i.cos()), axis, i.sin());
                let radial = add(scale(e1, ph.cos()), p2, ph.sin());
                let along = add(scale(e1, -ph.sin()), p2, ph.cos());
                let up = cross(radial, along);
                MoonNow { c: scale(radial, m.a), r: m.r, kind: m.kind, seed: m.seed, t1: radial, t2: along, t3: up }
            })
            .collect();

        let storms = storms_at(dt, p.seed);
        let station = p.station.then(|| station_at(dt));
        Geo {
            pcx,
            pcy,
            r,
            axis,
            e1,
            e2,
            c2: (1.0f64 - 0.08).powi(2),
            sun,
            spin,
            secs: dt,
            seed: p.seed,
            lit_face,
            mu_v,
            mu_s,
            moons,
            storms,
            station,
            aurora,
        }
    }

    #[inline]
    fn local(&self, p: V3) -> V3 {
        [dot(p, self.e1), dot(p, self.e2), dot(p, self.axis)]
    }

    /// Entry and exit parameters of the ray o + s·d through the ellipsoid.
    fn hit(&self, o: V3, d: V3) -> Option<(f64, f64)> {
        let (o, d) = (self.local(o), self.local(d));
        let a = d[0] * d[0] + d[1] * d[1] + d[2] * d[2] / self.c2;
        let b = 2.0 * (o[0] * d[0] + o[1] * d[1] + o[2] * d[2] / self.c2);
        let c = o[0] * o[0] + o[1] * o[1] + o[2] * o[2] / self.c2 - 1.0;
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            return None;
        }
        let sq = disc.sqrt();
        Some(((-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)))
    }

    /// Smallest ellipsoid "radius" along the view ray at (x, y), and the
    /// point where it is reached.
    fn closest(&self, x: f64, y: f64) -> (f64, V3) {
        let o = [x, y, 0.0];
        let d = [0.0, 0.0, -1.0];
        let (lo, ld) = (self.local(o), self.local(d));
        let a = ld[0] * ld[0] + ld[1] * ld[1] + ld[2] * ld[2] / self.c2;
        let b = 2.0 * (lo[0] * ld[0] + lo[1] * ld[1] + lo[2] * ld[2] / self.c2);
        let c = lo[0] * lo[0] + lo[1] * lo[1] + lo[2] * lo[2] / self.c2;
        let s = -b / (2.0 * a);
        ((c - b * b / (4.0 * a)).max(0.0).sqrt(), add(o, d, s))
    }

    fn blocks_sun(&self, p: V3) -> bool {
        matches!(self.hit(p, self.sun), Some((_, s1)) if s1 > 1e-4)
    }

    fn normal(&self, p: V3) -> V3 {
        let l = self.local(p);
        unit(add(add(scale(self.e1, l[0]), self.e2, l[1]), self.axis, l[2] / self.c2))
    }

    /// Latitude (planetographic) and longitude in the rotating frame.
    fn latlon(&self, p: V3) -> (f64, f64) {
        let l = self.local(p);
        let lat = (l[2] / self.c2).atan2(l[0].hypot(l[1])).to_degrees();
        let lon = wrap180(l[1].atan2(l[0]).to_degrees() + self.spin);
        (lat, lon)
    }

    /// Fraction of sunlight reaching p through the ring plane.
    fn ring_transmission(&self, p: V3) -> f64 {
        let dn = dot(self.sun, self.axis);
        if dn.abs() < 1e-6 {
            return 1.0;
        }
        let s = -dot(p, self.axis) / dn;
        if s <= 0.0 {
            return 1.0;
        }
        let q = add(p, self.sun, s);
        (-tau(len(q)) / self.mu_s * 0.9).exp()
    }

    fn moon_shadow(&self, p: V3) -> f64 {
        for m in &self.moons {
            if let Some((_, s1)) = sphere_hit(p, self.sun, m.c, m.r) {
                if s1 > 0.0 {
                    return 0.08;
                }
            }
        }
        1.0
    }

    /// Gas bands: (colour, brightness 0..1) at planetographic lat and
    /// rotating-frame lon. Two turbulence generations, each sheared by the
    /// zonal winds since its own start, are blended so shear never piles up.
    fn band(&self, lat: f64, lon: f64) -> (Rgb, f64) {
        let g = self.secs / GEN_SECS;
        let k = g.floor();
        let w = smoothstep(0.0, 1.0, g - k);
        let wind_h = wind(lat);
        let mut warp = 0.0;
        let mut fine = 0.0;
        for (gen, weight) in [(k, 1.0 - w), (k + 1.0, w)] {
            let hours = (self.secs - gen * GEN_SECS) / 3600.0;
            let u = (lon - wind_h * hours).rem_euclid(360.0) / 360.0;
            let s = self.seed + (gen as i64).wrapping_mul(97);
            warp += weight * pfbm(u, lat / 6.0, 16, s + 40);
            fine += weight * pfbm(u, lat / 1.6, 40, s + 50);
        }
        // Blending two noises lowers contrast mid-way; restore it.
        let norm = ((1.0 - w).powi(2) + w * w).sqrt();
        let warp = 2.6 * (warp - 0.5) / norm;
        let fine = 0.5 + (fine - 0.5) / norm;
        let wl = (lat + warp).to_radians();
        let zone = 0.5 + 0.5 * (wl * 9.0 + 0.7 * (wl * 3.0).sin()).cos();
        let deep = mix(BLUE, BORDER, 0.18);
        let mut c = mix(deep, CYAN, 0.10 + 0.34 * zone + 0.10 * fine);
        c = mix(c, PURPLE, 0.20 * (1.0 - zone));
        let alat = lat.abs();
        if alat < 7.0 {
            c = mix(c, mix(CYAN, TEXT, 0.35), 0.35 * (1.0 - alat / 7.0));
        }
        if alat > 66.0 {
            c = mix(c, mix(BLUE, PURPLE, 0.45), smoothstep(66.0, 80.0, alat) * 0.45);
            c = mix(c, BORDER, smoothstep(78.0, 90.0, alat) * 0.15);
        }
        let mut bright = 0.25 + 0.5 * zone + 0.25 * fine;
        for s in &self.storms {
            let dlon = wrap180(lon - s.lon);
            let q = (dlon / s.rx).powi(2) + ((lat - s.lat) / s.ry).powi(2);
            if q < 1.0 {
                let t = (1.0 - q).powf(1.5) * s.amt;
                if s.bright {
                    c = mix(c, mix(TEXT, CYAN, 0.25), t);
                    bright += (1.0 - bright) * t;
                } else {
                    c = mix(c, mix(BORDER, PURPLE, 0.35), t);
                    bright *= 1.0 - 0.6 * t;
                }
            }
        }
        (c, bright)
    }

    /// Aurora emission (0..~1.2) on the oval around either pole, and how far
    /// poleward of the oval's centre the point is (0..1).
    fn aurora_at(&self, lat: f64, lon: f64) -> (f64, f64) {
        let a = self.aurora.level;
        if a <= 0.0 {
            return (0.0, 0.0);
        }
        // Stronger events push the oval towards the equator and widen it.
        let colat = 90.0 - lat.abs();
        let center = 14.0 + 10.0 * a;
        let width = 3.0 + 3.0 * a;
        let ring = (-((colat - center) / width).powi(2)).exp();
        // Curtains: rays that drift along the oval and flicker.
        let step = (self.secs / 2.0).floor();
        let u = (lon + 180.0) / 360.0;
        let rays = pnoise(u * 48.0 + step * 0.05, step * 0.13, 48, self.seed + 300);
        (ring * (0.5 + 0.8 * a) * (0.55 + 0.65 * rays), smoothstep(0.0, 1.5, (center - colat) / width))
    }

    fn aurora_color(&self, e: f64, high: f64) -> F3 {
        // Green, as oxygen at the oval; X-class events add pink and purple
        // higher up (curtains) and on the poleward edge (disk).
        let core = mix(GREEN, CYAN, 0.12);
        let top = mix(PINK, PURPLE, 0.3);
        let k = smoothstep(0.25, 0.85, high) * (0.35 + 0.65 * self.aurora.strong);
        let c = mixf(f3(core), f3(top), k);
        mixf(c, f3(BRIGHT), smoothstep(0.8, 1.3, e) * 0.3)
    }
}

/// Saturn-like optical depth by radius, gaps exaggerated so they survive the
/// cell grid (as in the concept).
fn tau(r: f64) -> f64 {
    if !(1.24..=2.345).contains(&r) {
        return 0.0;
    }
    if r < 1.525 {
        return 0.07 + 0.05 * (0.5 + 0.5 * (r * 140.0).sin());
    }
    if r < 1.95 {
        return 1.1 + 0.6 * (r * 47.0).sin() + 0.3 * (r * 131.0).sin();
    }
    if r < 2.03 {
        return 0.06;
    }
    if r < 2.27 {
        if 2.200 < r && r < 2.218 {
            return 0.04;
        }
        return 0.45 + 0.12 * (r * 160.0).sin();
    }
    if 2.318 < r && r < 2.336 {
        return 0.35;
    }
    0.0
}

/// Icy ring tint (concept B).
fn ring_color(r: f64) -> Rgb {
    let base = mix(TEXT, CYAN, 0.22);
    if r < 1.525 {
        mix(MUTED, BLUE, 0.25)
    } else if r > 2.03 {
        mix(base, SUBTEXT, 0.25)
    } else {
        base
    }
}

fn sphere_hit(o: V3, d: V3, c: V3, r: f64) -> Option<(f64, f64)> {
    let oc = sub(o, c);
    let b = dot(oc, d);
    let cc = dot(oc, oc) - r * r;
    let disc = b * b - cc;
    if disc < 0.0 {
        return None;
    }
    let sq = disc.sqrt();
    Some((-b - sq, -b + sq))
}

/// Two long-lived ovals carried by their band, plus small storms that form
/// and fade: in each 5 h window, maybe one, living 6–10 h.
fn storms_at(dt: f64, seed: i64) -> Vec<Storm> {
    let hours = dt / 3600.0;
    let mut v = vec![
        Storm { lon: wrap180(40.0 - wind(-27.0) * hours), lat: -27.0, rx: 9.0, ry: 3.6, bright: true, amt: 0.85 },
        Storm { lon: wrap180(-70.0 - wind(34.0) * hours), lat: 34.0, rx: 4.5, ry: 2.0, bright: false, amt: 0.7 },
    ];
    const WIN: f64 = 5.0 * 3600.0;
    let k = (dt / WIN).floor() as i64;
    for w in k - 2..=k {
        let key = (seed as u64).wrapping_mul(0x9E37_79B9).wrapping_add(w as u64).wrapping_mul(0x5851_F42D_4C95_7F2D);
        if unit_f64(key) > 0.6 {
            continue;
        }
        let start = w as f64 * WIN + unit_f64(key ^ 1) * WIN;
        let life = (6.0 + 4.0 * unit_f64(key ^ 2)) * 3600.0;
        let age = dt - start;
        if !(0.0..life).contains(&age) {
            continue;
        }
        let lat = (10.0 + 45.0 * unit_f64(key ^ 3)) * if unit_f64(key ^ 4) < 0.5 { -1.0 } else { 1.0 };
        let lon0 = unit_f64(key ^ 5) * 360.0 - 180.0;
        let size = 0.6 + 0.4 * (PI * age / life).sin();
        v.push(Storm {
            lon: wrap180(lon0 - wind(lat) * age / 3600.0),
            lat,
            rx: (3.0 + 3.0 * unit_f64(key ^ 6)) * size,
            ry: (1.5 + 1.0 * unit_f64(key ^ 7)) * size,
            bright: unit_f64(key ^ 8) < 0.55,
            amt: 0.75 * (PI * age / life).sin().powf(0.5),
        });
    }
    v
}

/// The station's track: an ellipse in the open sky above and right of the
/// planet, in front of the planet on its lower arc and behind it on the
/// upper one, as the Earth scene's Moon passes in front of and behind Earth.
fn station_at(dt: f64) -> StationNow {
    let ph = 0.7 + TAU * dt / STATION_ORBIT_SECS;
    // The open sky of this composition is below the rings, right of the
    // planet: the track lies there and dips behind the planet's limb.
    let (cx, cy, a, b, rho) = (1.52, -0.30, 0.62, 0.10, 0f64.to_radians());
    let (x0, y0) = (a * ph.cos(), b * ph.sin());
    let c = [cx + x0 * rho.cos() - y0 * rho.sin(), cy + x0 * rho.sin() + y0 * rho.cos(), -2.4 * ph.sin()];
    let w0 = unit([0.45, 0.50, 0.74]);
    let w = unit(rotate(w0, [0.0, 1.0, 0.0], 25f64.to_radians() * ph.sin()));
    let up = if w[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let u0 = unit(cross(up, w));
    let v0 = cross(w, u0);
    let spin = TAU * (dt / STATION_SPIN_SECS).rem_euclid(1.0);
    let u = add(scale(u0, spin.cos()), v0, spin.sin());
    let v = cross(w, u);
    StationNow { c, u, v, w, extent: STATION_SCALE * (1.0 + 0.17 + 0.1) }
}

// --- Station and ferry models (signed distance fields) ---------------------

const SR: f64 = 1.0;
const SRT: f64 = 0.17;
const SRS: f64 = 0.045;
const SRH: f64 = 0.16;
const SHH: f64 = 0.30;

fn station_sdf(p: V3) -> (f64, u8) {
    let [x, y, z] = p;
    let rho = x.hypot(y);
    let mut best = (rho - SR).hypot(z) - SRT;
    let mut mat = 0;
    let mirror = ((z - 0.10).abs() - 0.012).max((rho - 0.70).abs() - 0.06);
    if mirror < best {
        best = mirror;
        mat = 1;
    }
    for k in 0..3 {
        let ang = (90.0 + 120.0 * k as f64).to_radians();
        let (dx, dy) = (ang.cos(), ang.sin());
        let t = (x * dx + y * dy).clamp(0.0, SR);
        let sp = ((x - t * dx).powi(2) + (y - t * dy).powi(2) + z * z).sqrt() - SRS;
        if sp < best {
            best = sp;
            mat = 2;
        }
    }
    let hub = (rho - SRH).max(z.abs() - SHH);
    if hub < best {
        best = hub;
        mat = 2;
    }
    // The mast points away from the docking side (-z); ferries dock at +z.
    let mast = (rho - 0.03).max((z + 0.45).abs() - 0.18);
    if mast < best {
        best = mast;
        mat = 2;
    }
    (best, mat)
}

/// A winged ferry in the spirit of the 1952 series' third stage: fuselage
/// along +x, delta wings, a fin. Local units: length 1.
fn ferry_sdf(p: V3) -> (f64, u8) {
    let [x, y, z] = p;
    // Fuselage: a capsule from x = -0.45 to 0.35 with a tapering nose.
    let t = x.clamp(-0.45, 0.35);
    let radius = 0.085 * (1.0 - smoothstep(0.15, 0.5, x));
    let body = ((x - t).powi(2) + y * y + z * z).sqrt() - radius.max(0.02);
    let mut best = body;
    let mut mat = 0;
    // Delta wings in the y = span plane, thin in z.
    let span = (0.05 - x) * 0.85;
    let wing = (z.abs() - 0.012).max(y.abs() - span.max(0.0)).max(-0.45 - x).max(x - 0.05);
    if wing < best {
        best = wing;
        mat = 1;
    }
    let fin = (y.abs() - 0.012).max(z - 0.17 * (-0.2 - x) / 0.25).max(-z).max(-0.45 - x).max(x + 0.2);
    if fin < best {
        best = fin;
        mat = 1;
    }
    (best, mat)
}

/// Central-difference normal of an SDF.
fn sdf_normal(f: fn(V3) -> (f64, u8), p: V3) -> V3 {
    let e = 0.004;
    let g = |d: V3| f(add(p, d, e)).0 - f(add(p, d, -e)).0;
    unit([g([1.0, 0.0, 0.0]), g([0.0, 1.0, 0.0]), g([0.0, 0.0, 1.0])])
}

/// A rigid model placed in the scene.
struct Model {
    f: fn(V3) -> (f64, u8),
    c: V3,
    u: V3,
    v: V3,
    w: V3,
    s: f64,
    extent: f64,
    ferry: bool,
}

impl Model {
    /// Orthographic sample at scene (x, y): (depth, colour, density).
    fn sample(&self, x: f64, y: f64, g: &Geo) -> Option<(f64, F3, f64)> {
        let (dx, dy) = (x - self.c[0], y - self.c[1]);
        if dx * dx + dy * dy > self.extent * self.extent {
            return None;
        }
        let o = [x, y, self.c[2] + self.extent * 1.5];
        let q = sub(o, self.c);
        let lo = [dot(q, self.u) / self.s, dot(q, self.v) / self.s, dot(q, self.w) / self.s];
        let dl = [-self.u[2], -self.v[2], -self.w[2]];
        let limit = 3.2 * self.extent / self.s;
        let mut t = 0.0;
        let mut hitp = None;
        for _ in 0..90 {
            let p = add(lo, dl, t);
            let (d, mat) = (self.f)(p);
            if d < 0.002 {
                hitp = Some((p, mat));
                break;
            }
            t += d;
            if t > limit {
                return None;
            }
        }
        let (p, mat) = hitp?;
        let nl = sdf_normal(self.f, p);
        let n = unit(add(add(scale(self.u, nl[0]), self.v, nl[1]), self.w, nl[2]));
        let world = add(o, [0.0, 0.0, -1.0], t * self.s);
        let shade = if g.blocks_sun(world) { 0.1 } else { 1.0 };
        let mut light = dot(n, g.sun).max(0.0).powf(0.6) * shade;
        let [lx, ly, lz] = p;
        let c = if self.ferry {
            if mat == 1 {
                mix(SUBTEXT, MUTED, 0.3)
            } else if lx > 0.28 {
                mix(TEXT, BRIGHT, 0.5)
            } else {
                mix(TEXT, SUBTEXT, 0.3)
            }
        } else if mat == 1 {
            light = 0.35 + 0.65 * light;
            mix(BORDER, BLUE, 0.35)
        } else if mat == 0 {
            let phi = ly.atan2(lx);
            let rho = lx.hypot(ly);
            if rho < SR - SRT * 0.35 {
                mix(BORDER, SURFACE, 0.4)
            } else if lz.abs() < 0.07 && (phi * 24.0 / PI).rem_euclid(2.0) < 0.55 {
                BORDER
            } else if (phi * 12.0 / PI).rem_euclid(1.0) < 0.06 {
                mix(mix(SUBTEXT, TEXT, 0.5), MUTED, 0.6)
            } else {
                mix(SUBTEXT, TEXT, 0.5)
            }
        } else {
            mix(TEXT, BRIGHT, 0.4)
        };
        let color = mixf(f3(BG), f3(c), 0.08 + 0.90 * light);
        Some((world[2], color, 0.18 + 0.70 * light))
    }

    /// Supersampled cell coverage (3x5): (depth, colour, density, alpha).
    fn cell(&self, x0: f64, y0: f64, cw: f64, ch: f64, g: &Geo) -> Option<(f64, F3, f64, f64)> {
        let mut n = 0;
        let mut zmax = f64::NEG_INFINITY;
        let mut col = [0.0; 3];
        let mut dens = 0.0;
        for sy in 0..5 {
            for sx in 0..3 {
                let x = x0 + (sx as f64 + 0.5) * cw / 3.0;
                let y = y0 - (sy as f64 + 0.5) * ch / 5.0;
                if let Some((z, c, d)) = self.sample(x, y, g) {
                    n += 1;
                    zmax = zmax.max(z);
                    col = [col[0] + c[0], col[1] + c[1], col[2] + c[2]];
                    dens += d;
                }
            }
        }
        (n > 0).then(|| {
            let k = n as f64;
            (zmax, [col[0] / k, col[1] / k, col[2] / k], dens / k, clamp01(k / 15.0 * 1.4))
        })
    }
}

fn station_model(s: &StationNow) -> Model {
    Model { f: station_sdf, c: s.c, u: s.u, v: s.v, w: s.w, s: STATION_SCALE, extent: s.extent, ferry: false }
}

// --- Ferry schedule ----------------------------------------------------------

/// One ferry visit: arrive, stay docked, leave. All in Unix seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visit {
    pub arrive: f64,
    pub dock: f64,
    pub undock: f64,
    pub gone: f64,
    /// Directions (screen plane, radians) it comes from and leaves to.
    pub from: f64,
    pub to: f64,
}

/// The day's visits: 1–3 per UTC day, each placed at random inside its own
/// share of the day, so visits never overlap or cross midnight.
pub fn ferry_visits(day: i64, seed: i64) -> Vec<Visit> {
    let key = |k: u64| (seed as u64 ^ 0xF3_44E7).wrapping_mul(0x2545_F491_4F6C_DD1D).wrapping_add(day as u64) ^ k;
    let n = 1 + (unit_f64(key(1)) * 3.0).floor().min(2.0) as i64;
    let slot = 86_400.0 / n as f64;
    (0..n)
        .map(|i| {
            let kk = |j: u64| unit_f64(key(100 + 10 * i as u64 + j));
            let stay = (20.0 + 25.0 * kk(0)) * 60.0;
            let total = 2.0 * FERRY_MOVE_SECS + stay;
            let arrive = day as f64 * 86_400.0 + i as f64 * slot + kk(1) * (slot - total);
            Visit {
                arrive,
                dock: arrive + FERRY_MOVE_SECS,
                undock: arrive + FERRY_MOVE_SECS + stay,
                gone: arrive + total,
                from: kk(2) * TAU,
                to: kk(3) * TAU,
            }
        })
        .collect()
}

pub fn visit_at(t: f64, seed: i64) -> Option<Visit> {
    let day = (t / 86_400.0).floor() as i64;
    ferry_visits(day, seed).into_iter().find(|v| v.arrive <= t && t < v.gone)
}

/// Ferry pose at t: model plus whether its engine is firing (0..1).
fn ferry_pose(v: &Visit, t: f64, st: &StationNow) -> (Model, f64) {
    let port = add(st.c, st.w, SHH * STATION_SCALE + 0.5 * FERRY_SCALE);
    let approach = add(st.c, st.w, (SHH + 3.0) * STATION_SCALE);
    let into_port = scale(st.w, -1.0);
    let far = |a: f64| [st.c[0] + 3.4 * a.cos(), st.c[1] + 3.4 * a.sin(), st.c[2]];
    let bez = |a: V3, b: V3, c: V3, s: f64| -> (V3, V3) {
        let p = add(add(scale(a, (1.0 - s) * (1.0 - s)), b, 2.0 * (1.0 - s) * s), c, s * s);
        let d = add(scale(sub(b, a), 2.0 * (1.0 - s)), sub(c, b), 2.0 * s);
        (p, d)
    };
    let (pos, fwd, thrust) = if t < v.dock {
        let s = (t - v.arrive) / FERRY_MOVE_SECS;
        let e = 1.0 - (1.0 - s) * (1.0 - s);
        let (p, d) = bez(far(v.from), approach, port, e);
        (p, unit(d), smoothstep(0.6, 0.8, s) * (1.0 - smoothstep(0.95, 1.0, s)))
    } else if t < v.undock {
        (port, into_port, 0.0)
    } else {
        let s = (t - v.undock) / FERRY_MOVE_SECS;
        let e = s * s;
        let (p, d) = bez(port, approach, far(v.to), e);
        let turn = smoothstep(0.15, 0.5, s);
        let f = unit(add(scale(into_port, 1.0 - turn), unit(d), turn));
        (p, f, smoothstep(0.1, 0.3, s))
    };
    let up0 = if fwd[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    let side = unit(cross(up0, fwd));
    let up = cross(fwd, side);
    let m =
        Model { f: ferry_sdf, c: pos, u: fwd, v: side, w: up, s: FERRY_SCALE, extent: FERRY_SCALE * 0.6, ferry: true };
    (m, thrust)
}

// --- Comets ---------------------------------------------------------------

const COMET_WINDOW: f64 = 3.0 * 3600.0;

/// A comet crossing: start, duration, path in design-box fractions.
#[derive(Clone, Copy, Debug)]
pub struct Comet {
    pub start: f64,
    pub dur: f64,
    from: (f64, f64),
    to: (f64, f64),
}

/// About one comet every 3–5 hours (60 % of 3 h windows), crossing in 4–6 min.
pub fn comet_at(t: f64, seed: i64) -> Option<Comet> {
    let k = (t / COMET_WINDOW).floor() as i64;
    let key = (seed as u64 ^ 0xC0_3E7).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(k as u64);
    if unit_f64(key) > 0.6 {
        return None;
    }
    let dur = 240.0 + 120.0 * unit_f64(key ^ 1);
    let start = k as f64 * COMET_WINDOW + unit_f64(key ^ 2) * (COMET_WINDOW - dur);
    if !(start..start + dur).contains(&t) {
        return None;
    }
    let x0 = 0.45 + 0.7 * unit_f64(key ^ 3);
    let len = 0.8 + 0.4 * unit_f64(key ^ 4);
    let dy = 0.35 + 0.3 * unit_f64(key ^ 5);
    Some(Comet { start, dur, from: (x0, -0.08), to: (x0 - 0.95 * len, -0.08 + dy * len) })
}

// --- Rendering ------------------------------------------------------------

#[derive(Clone, Copy)]
struct Frag {
    z: f64,
    c: F3,
    d: f64,
    a: f64,
}

/// Foreground: planet, halo, rings, moons, station. Glyph 0 marks "sky shows
/// through". `depth` holds each cell's front-most solid depth (scene units)
/// for the per-frame overlays.
pub fn foreground(g: &Geo, l: &Layout, seed: i64, counts: &mut Counts) -> (Vec<Cell>, Vec<f32>) {
    const NONE: Cell = Cell { glyph: 0, rgb: BG, boost: 0 };
    let n = (l.cols * l.rows) as usize;
    let mut cells = vec![NONE; n];
    let mut depth = vec![f32::NEG_INFINITY; n];
    let r = g.r;
    let (cw, ch) = (l.cw as f64 / r, l.ch as f64 / r);
    let halo_w = (20.0 / r).clamp(0.004, 0.025);
    let station = g.station.as_ref().map(station_model);
    let axis_z = g.axis[2];
    let mut frags: Vec<Frag> = Vec::with_capacity(8);
    for row in 0..l.rows {
        for col in 0..l.cols {
            let (px, py) = l.cell_center(col, row);
            let x = (px - g.pcx) / r;
            let y = (g.pcy - py) / r;
            let r2 = x * x + y * y;
            let jitter = hash_noise(col as i64, row as i64, seed + 900);
            frags.clear();
            let mut aur_boost = 0.0f64;
            let mut zp = None;
            if r2 < 2.4 * 2.4 {
                let o = [x, y, 50.0];
                let d = [0.0, 0.0, -1.0];
                if let Some((s0, _)) = g.hit(o, d) {
                    let z = 50.0 - s0;
                    zp = Some(z);
                    let p = [x, y, z];
                    let nrm = g.normal(p);
                    let (lat, lon) = g.latlon(p);
                    let (bc, bright) = g.band(lat, lon);
                    let light = dot(nrm, g.sun);
                    let shadow = g.ring_transmission(p) * g.moon_shadow(p);
                    let lam = light.max(0.0).powf(0.6) * shadow;
                    let limb = 0.80 + 0.20 * nrm[2].max(0.0).sqrt();
                    let mut c = mixf(f3(BG), f3(bc), (0.085 + 0.90 * lam) * limb);
                    let day = smoothstep(-0.035, 0.055, light);
                    if light < 0.0 {
                        c = mixf(f3(BG), f3(mix(bc, PURPLE, 0.48)), 0.06);
                    }
                    let rim = (1.0 - nrm[2]).max(0.0).powi(7) * day;
                    c = mixf(c, f3(mix(BG, CYAN, 0.49)), rim * 0.46);
                    let mut dens = if light < 0.0 {
                        0.10 + 0.04 * bright
                    } else {
                        0.24 + 0.70 * lam + (bright - 0.5) * 0.18 + (jitter - 0.5) * 0.10
                    };
                    let (e, high) = g.aurora_at(lat, lon);
                    if e > 0.02 {
                        c = mixf(c, g.aurora_color(e, high), (e * 1.6).min(0.95));
                        dens = dens.max(0.35 + 0.55 * e.min(1.0));
                        aur_boost = e;
                        counts.aurora += 1;
                    }
                    counts.earth += 1;
                    frags.push(Frag { z, c, d: dens, a: 1.0 });
                } else {
                    let (cr, q) = g.closest(x, y);
                    if cr < 1.0 + halo_w {
                        let tng = unit([x, y, 0.02]);
                        let glow = dot(tng, g.sun).max(0.0);
                        counts.atmosphere += 1;
                        frags.push(Frag { z: -0.5, c: mixf(f3(BG), f3(CYAN), 0.07 + glow * 0.28), d: 0.12, a: 0.9 });
                    }
                    // Aurora curtains standing above the limb.
                    if g.aurora.level > 0.0 && cr < 1.12 {
                        let (lat, lon) = g.latlon(q);
                        let h = ((cr - 1.0) / 0.12).max(0.0);
                        let e = g.aurora_at(lat, lon).0 * (1.0 - h).powf(1.2) * 1.8;
                        if e > 0.04 {
                            counts.aurora += 1;
                            aur_boost = e;
                            let c = mixf(f3(BG), g.aurora_color(e, h), 0.5 + 0.5 * e.min(1.0));
                            frags.push(Frag { z: q[2], c, d: 0.12 + 0.55 * e.min(1.0), a: e.min(1.0) });
                        }
                    }
                }
                // Rings.
                if axis_z.abs() > 1e-6 {
                    let zr = -(x * g.axis[0] + y * g.axis[1]) / axis_z;
                    let q = [x, y, zr];
                    let rr = len(q);
                    let tt = tau(rr);
                    if tt > 0.0 && zp.map_or(true, |z| zr > z) {
                        let alpha = 1.0 - (-tt / g.mu_v).exp();
                        let mut refl = if g.lit_face {
                            (1.0 - (-tt / g.mu_s).exp()).powf(0.6)
                        } else {
                            0.30 * (-tt / g.mu_s).exp() * (1.0 - (-tt).exp())
                        };
                        if g.blocks_sun(q) {
                            refl *= 0.05;
                        }
                        let grain = crate::noise::fbm(rr * 60.0, 0.0, seed + 70);
                        let c = mixf(f3(BG), f3(ring_color(rr)), 0.05 + 0.80 * refl * (0.9 + 0.2 * grain));
                        let d = 0.08 + 0.58 * refl + (grain - 0.5) * 0.04 + (jitter - 0.5) * 0.06;
                        counts.rings += 1;
                        frags.push(Frag { z: zr, c, d, a: alpha });
                    }
                }
            }
            // Moons.
            for m in &g.moons {
                let (dx, dy) = (x - m.c[0], y - m.c[1]);
                let d2 = dx * dx + dy * dy;
                if d2 > m.r * m.r {
                    continue;
                }
                let dz = (m.r * m.r - d2).sqrt();
                let p = [x, y, m.c[2] + dz];
                let nrm = [dx / m.r, dy / m.r, dz / m.r];
                let lit = if g.blocks_sun(p) { 0.06 } else { g.ring_transmission(p) };
                let (c, d) = moon_shade(m, nrm, g.sun, lit, jitter);
                counts.moon += 1;
                frags.push(Frag { z: p[2], c, d, a: 1.0 });
            }
            // Station (supersampled for coverage).
            if let Some(st) = &station {
                let (x0, y0) = ((px - l.cw as f64 / 2.0 - g.pcx) / r, (g.pcy - (py - l.ch as f64 / 2.0)) / r);
                if (x - st.c[0]).abs() < st.extent + cw && (y - st.c[1]).abs() < st.extent + ch {
                    if let Some((z, c, d, a)) = st.cell(x0, y0, cw, ch, g) {
                        counts.station += 1;
                        frags.push(Frag { z, c, d, a });
                    }
                }
            }
            if frags.is_empty() || frags.iter().map(|f| f.a).sum::<f64>() < 0.03 {
                continue;
            }
            frags.sort_by(|a, b| a.z.total_cmp(&b.z));
            let mut c = f3(BG);
            let mut dens = 0.0;
            for f in &frags {
                c = mixf(c, f.c, f.a);
                dens += (f.d - dens) * f.a;
            }
            let front = frags.iter().rev().find(|f| f.a >= 0.5).map_or(f64::NEG_INFINITY, |f| f.z);
            let i = (row * l.cols + col) as usize;
            depth[i] = front as f32;
            let gl = glyph_for(dens, 0.07);
            let out = if gl == b' ' { BG } else { quantize(rgb(c)) };
            let boost = (smoothstep(0.3, 1.0, aur_boost) * 220.0) as u8;
            cells[i] = Cell { glyph: gl, rgb: out, boost: if gl == b' ' { 0 } else { boost } };
        }
    }
    (cells, depth)
}

fn moon_shade(m: &MoonNow, n: V3, sun: V3, lit: f64, jitter: f64) -> (F3, f64) {
    let (a, b, c) = (dot(n, m.t1), dot(n, m.t2), dot(n, m.t3));
    let lon = b.atan2(a).to_degrees();
    let lat = clamp(c, -1.0, 1.0).asin().to_degrees();
    let mut light = dot(n, sun).max(0.0).powf(0.6) * lit;
    let u = (lon + 180.0) / 360.0;
    let (v, col) = match m.kind {
        MoonKind::Ice => {
            let v = 0.75 + 0.25 * pfbm(u, lat / 30.0, 12, m.seed);
            (v, mix(mix(MUTED, TEXT, v), CYAN, 0.20))
        }
        MoonKind::Haze => {
            light *= 0.55 + 0.45 * n[2].max(0.0).powf(0.4);
            let v = 0.6 + 0.15 * (lat.to_radians() * 3.0).cos();
            (v, mix(ORANGE, YELLOW, if lat > 40.0 { 0.55 } else { 0.35 }))
        }
        MoonKind::Rock => {
            let v = clamp01((pfbm(u, lat / 18.0, 20, m.seed) - 0.30) / 0.45);
            (v, mix(mix(MUTED, TEXT, v), PURPLE, 0.11))
        }
    };
    let color = mixf(f3(BG), f3(col), 0.045 + 0.94 * light * (0.32 + 0.68 * v));
    (color, 0.13 + 0.78 * light * (0.25 + 0.75 * v) + (jitter - 0.5) * 0.06)
}

/// Per-frame overlays at the exact time t: the ferry (with its engine glow)
/// and comets. `fg_depth` decides what hides them.
#[allow(clippy::too_many_arguments)]
pub fn overlay(
    p: &SceneParams,
    v: &View,
    l: &Layout,
    t: f64,
    fg: &[Cell],
    fg_depth: &[f32],
    out: &mut Grid,
    counts: &mut Counts,
) {
    let g = Geo::new(p, v, l, t, Activity::default());
    let r = g.r;
    let (cw, ch) = (l.cw as f64 / r, l.ch as f64 / r);
    if let (Some(st), true) = (g.station.as_ref(), p.station) {
        if let Some(visit) = visit_at(t, p.seed) {
            let (m, thrust) = ferry_pose(&visit, t, st);
            // The plume: a short glow behind the engine.
            let tail = add(m.c, m.u, -0.55 * FERRY_SCALE);
            let reach = m.extent + 0.06;
            let c0 = ((g.pcx + (m.c[0] - reach) * r - l.ox as f64) / l.cw as f64).floor().max(0.0) as u32;
            let c1 = (((g.pcx + (m.c[0] + reach) * r - l.ox as f64) / l.cw as f64).ceil().max(0.0) as u32).min(l.cols);
            let r0 = ((g.pcy - (m.c[1] + reach) * r - l.oy as f64) / l.ch as f64).floor().max(0.0) as u32;
            let r1 = (((g.pcy - (m.c[1] - reach) * r - l.oy as f64) / l.ch as f64).ceil().max(0.0) as u32).min(l.rows);
            let dir2 = {
                let d = [-m.u[0], -m.u[1]];
                let n = d[0].hypot(d[1]).max(1e-6);
                [d[0] / n, d[1] / n]
            };
            for row in r0..r1 {
                for col in c0..c1 {
                    let i = (row * l.cols + col) as usize;
                    let (px, py) = l.cell_center(col, row);
                    let (x, y) = ((px - g.pcx) / r, (g.pcy - py) / r);
                    let (x0, y0) = (x - cw / 2.0, y + ch / 2.0);
                    let mut frag = m.cell(x0, y0, cw, ch, &g).filter(|f| f.0 > fg_depth[i] as f64);
                    if thrust > 0.0 && tail[2] > fg_depth[i] as f64 {
                        let (dx, dy) = (x - tail[0], y - tail[1]);
                        let along = dx * dir2[0] + dy * dir2[1];
                        let across = -dx * dir2[1] + dy * dir2[0];
                        let len_p = 0.05 * thrust;
                        if along > -0.01 && along < len_p {
                            let e =
                                thrust * (-(across / 0.008).powi(2)).exp() * (1.0 - (along / len_p).max(0.0)).powf(1.2);
                            if e > 0.08 && frag.is_none() {
                                let c = mixf(f3(mix(CYAN, BRIGHT, 0.5)), f3(BRIGHT), e);
                                frag = Some((tail[2], mixf(f3(BG), c, 0.3 + 0.7 * e), 0.2 + 0.6 * e, e.min(1.0)));
                                out.cells[i].boost = (e * 255.0).min(255.0) as u8;
                            }
                        }
                    }
                    if let Some((_, c, d, a)) = frag {
                        let base = out.cells[i];
                        let bd = glyph_density(base.glyph);
                        let mixed = mixf(f3(base.rgb), c, a);
                        let dens = bd + (d - bd) * a;
                        let gl = glyph_for(dens, 0.07);
                        let boost = out.cells[i].boost;
                        out.cells[i] =
                            Cell { glyph: gl, rgb: if gl == b' ' { BG } else { quantize(rgb(mixed)) }, boost };
                        counts.station += 1;
                    }
                }
            }
        }
    }
    if p.comets {
        if let Some(cm) = comet_at(t, p.seed) {
            draw_comet(&cm, t, &g, l, fg, out, counts);
        }
    }
}

fn glyph_density(gl: u8) -> f64 {
    crate::font::ALPHABET.iter().position(|&c| c == gl).map_or(0.0, |i| i as f64 / 15.0)
}

fn draw_comet(cm: &Comet, t: f64, g: &Geo, l: &Layout, fg: &[Cell], out: &mut Grid, counts: &mut Counts) {
    let d = &l.design;
    let (dw, dh) = (d.x1 - d.x0, d.y1 - d.y0);
    let f = (t - cm.start) / cm.dur;
    let hx = d.x0 + dw * (cm.from.0 + (cm.to.0 - cm.from.0) * f);
    let hy = d.y0 + dh * (cm.from.1 + (cm.to.1 - cm.from.1) * f);
    // Tail points away from the sun (screen y down).
    let (mut tx, mut ty) = (-g.sun[0], g.sun[1]);
    let nn = tx.hypot(ty);
    if nn < 0.15 {
        tx = tx * nn / 0.15 + 0.9 * (1.0 - nn / 0.15);
        ty = ty * nn / 0.15 - 0.3 * (1.0 - nn / 0.15);
    }
    let nn = tx.hypot(ty).max(1e-6);
    let (tx, ty) = (tx / nn, ty / nn);
    let (nx, ny) = (-ty, tx);
    let tail_len = 0.11 * dw;
    let coma = 0.006 * dh;
    let curve = 0.12;
    let intensity = |x: f64, y: f64| -> (f64, f64, f64) {
        let (dx, dy) = (x - hx, y - hy);
        let along = dx * tx + dy * ty;
        let across = dx * nx + dy * ny;
        let rr = dx.hypot(dy);
        let cm = (-(rr / coma).powi(2)).exp() * 1.4 + (-rr / (coma * 3.5)).exp() * 0.25;
        let (mut ion, mut dust) = (0.0, 0.0);
        if along > 0.0 {
            let fr = along / tail_len;
            let w = coma * 0.6 + along * 0.014;
            ion = 0.85 * (-fr * 2.2).exp() * (-(across / w).powi(2)).exp();
            let ad = across - curve * fr * fr * tail_len;
            let wd = coma * 1.1 + along * 0.06;
            dust = 0.95 * (-fr * 3.2).exp() * (-(ad / wd).powi(2)).exp();
        }
        (cm, ion, dust)
    };
    // Bounding box of the head and the tail.
    let ex = (hx + tx * tail_len * 1.2, hy + ty * tail_len * 1.2);
    let pad = coma * 6.0 + tail_len * 0.2;
    let (xa, xb) = (hx.min(ex.0) - pad, hx.max(ex.0) + pad);
    let (ya, yb) = (hy.min(ex.1) - pad, hy.max(ex.1) + pad);
    let to_col = |x: f64| ((x - l.ox as f64) / l.cw as f64).floor().clamp(0.0, l.cols as f64) as u32;
    let to_row = |y: f64| ((y - l.oy as f64) / l.ch as f64).floor().clamp(0.0, l.rows as f64) as u32;
    let (cw, ch) = (l.cw as f64, l.ch as f64);
    for row in to_row(ya)..to_row(yb).min(l.rows) {
        for col in to_col(xa)..to_col(xb).min(l.cols) {
            let i = (row * l.cols + col) as usize;
            if fg[i].glyph != 0 {
                continue;
            }
            let (x0, y0) = (l.ox as f64 + col as f64 * cw, l.oy as f64 + row as f64 * ch);
            let mut acc = (0.0, 0.0, 0.0);
            for sy in 0..5 {
                for sx in 0..3 {
                    let s = intensity(x0 + (sx as f64 + 0.5) * cw / 3.0, y0 + (sy as f64 + 0.5) * ch / 5.0);
                    acc = (acc.0 + s.0, acc.1 + s.1, acc.2 + s.2);
                }
            }
            let (cm, ion, dust) = (acc.0 / 15.0, acc.1 / 15.0, acc.2 / 15.0);
            let total = cm + ion + dust;
            if total < 0.035 {
                continue;
            }
            let mut c = mixf(f3(mix(BLUE, CYAN, 0.5)), f3(mix(TEXT, YELLOW, 0.30)), dust / (ion + dust + 1e-9));
            c = mixf(c, f3(BRIGHT), clamp01(cm / (total + 1e-9)));
            let alpha = clamp01(total * 1.6);
            let base = out.cells[i];
            let col_c = mixf(f3(base.rgb), mixf(f3(BG), c, 0.25 + 0.75 * clamp01(total)), alpha);
            let bd = glyph_density(base.glyph);
            let dens = bd + (0.08 + 0.95 * clamp01(total) - bd) * alpha;
            let gl = glyph_for(dens, 0.07);
            if gl == b' ' {
                continue;
            }
            let boost = (smoothstep(0.8, 1.4, cm) * 200.0) as u8;
            out.cells[i] = Cell { glyph: gl, rgb: quantize(rgb(col_c)), boost };
            counts.comet += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periodic_noise_has_no_seam() {
        for k in 0..50 {
            let y = k as f64 * 0.37;
            assert!((pfbm(0.0, y, 16, 5) - pfbm(1.0, y, 16, 5)).abs() < 1e-12);
        }
    }

    #[test]
    fn ferry_comes_one_to_three_times_a_day_without_overlap() {
        let mut counts = [0; 4];
        for day in 20_000..20_400 {
            let v = ferry_visits(day, 20_261_111);
            assert!((1..=3).contains(&v.len()));
            counts[v.len()] += 1;
            let (d0, d1) = (day as f64 * 86_400.0, (day + 1) as f64 * 86_400.0);
            for (i, x) in v.iter().enumerate() {
                assert!(x.arrive >= d0 && x.gone <= d1, "visit crosses midnight");
                assert!(x.arrive < x.dock && x.dock < x.undock && x.undock < x.gone);
                let stay = x.undock - x.dock;
                assert!((20.0 * 60.0..=45.0 * 60.0).contains(&stay));
                if i > 0 {
                    assert!(v[i - 1].gone <= x.arrive, "visits overlap");
                }
            }
            // A pure function of the day.
            assert_eq!(v, ferry_visits(day, 20_261_111));
        }
        assert!(counts[1] > 80 && counts[2] > 80 && counts[3] > 80, "{counts:?}");
    }

    #[test]
    fn ferry_starts_and_ends_off_the_station() {
        let st = station_at(1234.0);
        let v = ferry_visits(20_500, 1)[0];
        let (m0, _) = ferry_pose(&v, v.arrive, &st);
        let (m1, _) = ferry_pose(&v, v.dock + 1.0, &st);
        let (m2, _) = ferry_pose(&v, v.gone - 0.001, &st);
        let d = |a: V3| (a[0] - st.c[0]).hypot(a[1] - st.c[1]);
        assert!(d(m0.c) > 3.0 && d(m2.c) > 3.0, "starts/ends near the station");
        assert!(d(m1.c) < STATION_SCALE * 0.6, "docked away from the hub");
    }

    #[test]
    fn comets_are_rare_and_brief() {
        let seed = 20_261_111;
        let mut active = 0usize;
        let mut starts = std::collections::HashSet::new();
        let n = 7 * 24 * 60;
        for k in 0..n {
            if let Some(c) = comet_at(1.8e9 + k as f64 * 60.0, seed) {
                active += 1;
                starts.insert(c.start.to_bits());
            }
        }
        let per_day = starts.len() as f64 / 7.0;
        assert!((2.5..=7.5).contains(&per_day), "{per_day} comets/day");
        assert!(active * 20 < n, "comets on screen {active} of {n} minutes");
    }

    #[test]
    fn station_track_stays_in_the_sky_region() {
        for k in 0..360 {
            let s = station_at(k as f64 * STATION_ORBIT_SECS / 360.0);
            assert!(s.c[0] > 0.8 && s.c[0] + s.extent < 2.4, "x {}", s.c[0]);
            assert!(s.c[1] - s.extent > -0.62 && s.c[1] + s.extent < 0.05, "y {}", s.c[1]);
        }
    }
}
