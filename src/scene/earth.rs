//! Earth and Moon cell shading, ported line-for-line from generate.py
//! (`earth_cell`, `moon_cell`, `cloud_cover`, `surface_color`). Only the
//! inputs are animated: view basis, sun direction and a cloud drift offset.

use crate::font::ALPHABET;
use crate::geo::Raster;
use crate::noise::{fbm, smoothstep};
use crate::palette::*;

pub type V3 = [f64; 3];

#[inline]
pub fn dot(a: V3, b: V3) -> f64 {
    // Python sum(): ((0 + a0*b0) + a1*b1) + a2*b2
    0.0 + a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub fn unit(v: V3) -> V3 {
    let n = dot(v, v).sqrt();
    [v[0] / n, v[1] / n, v[2] / n]
}

/// (east, north, center) world vectors for a view centred on lon/lat.
#[derive(Clone, Copy, Debug)]
pub struct Basis {
    pub east: V3,
    pub north: V3,
    pub center: V3,
}

pub fn camera_basis(lon_degrees: f64, lat_degrees: f64) -> Basis {
    let (lon, lat) = (lon_degrees.to_radians(), lat_degrees.to_radians());
    Basis {
        center: [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()],
        east: [-lon.sin(), lon.cos(), 0.0],
        north: [-lat.sin() * lon.cos(), -lat.sin() * lon.sin(), lat.cos()],
    }
}

#[inline]
pub fn lonlat(n: V3, b: &Basis) -> (f64, f64) {
    let w = |i: usize| n[0] * b.east[i] + n[1] * b.north[i] + n[2] * b.center[i];
    let (w0, w1, w2) = (w(0), w(1), w(2));
    (w1.atan2(w0).to_degrees(), clamp(w2, -1.0, 1.0).asin().to_degrees())
}

#[inline]
pub fn glyph_for(density: f64, lo: f64) -> u8 {
    ALPHABET[(clamp(density, lo, 1.0) * (ALPHABET.len() - 1) as f64).round_ties_even() as usize]
}

/// Procedural broken cloud bands and two vortex-like systems (not weather).
pub fn cloud_cover(lon: f64, lat: f64, seed: i64, amount: f64) -> f64 {
    let mut x = lon / 32.0;
    let mut y = lat / 21.0;
    x += 0.52 * (lat * 4.5).to_radians().sin();
    y += 0.23 * (lon * 3.0).to_radians().sin();
    for &(cx, cy, strength) in &[(-1.8f64, 1.5f64, 2.4f64), (-0.3, -1.7, -1.9)] {
        let (dx, dy) = (x - cx, y - cy);
        let r2 = dx * dx + dy * dy;
        let angle = strength * (-r2 / 1.2).exp();
        let (c, s) = (angle.cos(), angle.sin());
        x = cx + dx * c - dy * s;
        y = cy + dx * s + dy * c;
    }
    let n = fbm(x * 2.5, y * 3.1, seed + 400);
    let mut belt = 0.05 * (-((lat.abs() - 48.0) / 17.0).powf(2.0)).exp();
    belt += 0.025 * (-(lat / 10.0).powf(2.0)).exp();
    smoothstep(0.55 - amount * 0.06, 0.76 - amount * 0.06, n + belt) * amount
}

pub fn surface_color(lon: f64, lat: f64, is_land: bool, detail: f64) -> Rgb {
    if !is_land {
        return mix(mix(BLUE, BORDER, 0.25), CYAN, detail * 0.30);
    }
    let mut dry = (-19.0 < lon && lon < 55.0 && 14.0 < lat && lat < 33.0)
        || (110.0 < lon && lon < 150.0 && -35.0 < lat && lat < -18.0);
    dry = dry || (-77.0 < lon && lon < -67.0 && -29.0 < lat && lat < -17.0);
    if lat < -64.0 || (lat > 59.0 && -73.0 < lon && lon < -12.0) {
        return mix(TEXT, CYAN, 0.12);
    }
    if dry {
        return mix(YELLOW, ORANGE, detail * 0.12);
    }
    if lat.abs() > 60.0 {
        return mix(GREEN, SUBTEXT, 0.50);
    }
    mix(GREEN, CYAN, 0.10 + 0.16 * detail)
}

/// Real-mode inputs; `None` keeps the classic shading bit for bit.
pub struct RealInputs<'a> {
    /// Cached real cloud map (absent: synthetic clouds).
    pub clouds: Option<&'a crate::clouds::CloudMap>,
    pub lights: &'a Raster,
    pub lights_gain: f64,
    /// Scales real cloud fraction (from `cloud_amount`, 1.0 at the default).
    pub cloud_scale: f64,
    /// Real Moon's illuminated fraction: moonlight on the night side.
    pub moonlight: f64,
}

pub struct EarthInputs<'a> {
    pub basis: Basis,
    pub sun: V3,
    pub seed: i64,
    pub cloud_amount: f64,
    pub land: &'a Raster,
    /// Cloud longitude offset as a function of latitude (degrees); zero in
    /// the static artwork.
    pub cloud_shift: &'a dyn Fn(f64) -> f64,
    pub real: Option<RealInputs<'a>>,
}

/// Returns (glyph, colour, hdr_glint 0..1).
pub fn earth_cell(normal: V3, e: &EarthInputs, jitter: f64) -> (u8, Rgb, f64) {
    let (lon, lat) = lonlat(normal, &e.basis);
    let land = e.land.sample(lon, lat) > 127;
    let detail = fbm(lon / 13.0, lat / 13.0, e.seed + 710);
    let base = surface_color(lon, lat, land, detail);
    let light = dot(normal, e.sun);
    let day = smoothstep(-0.035, 0.055, light);
    let lambert = 0.0f64.max(light).powf(0.60);
    let luminance = 0.085 + 0.90 * lambert;
    let mut color = mix(BG, base, luminance);
    if light < 0.0 {
        color = mix(BG, mix(base, PURPLE, 0.48), if land { 0.08 } else { 0.055 });
    }
    let shift = (e.cloud_shift)(lat);
    let cloud_lon = if shift == 0.0 { lon } else { wrap_lon(lon - shift) };
    let mut cloud = cloud_cover(cloud_lon, lat, e.seed, e.cloud_amount);
    if let Some(m) = e.real.as_ref().and_then(|r| r.clouds.map(|m| (m, r.cloud_scale))) {
        // Real cloud where the satellite map has data, synthetic elsewhere
        // (beyond ~±72° and in gaps), blended by the map's validity.
        let (f, w) = m.0.sample(lon, lat);
        if w > 0.0 {
            cloud = w * (f * m.1).min(1.0) + (1.0 - w) * cloud;
        }
    }
    // Real mode: the night side is lit faintly by the real Moon.
    let moonlight = e.real.as_ref().map_or(0.0, |r| r.moonlight);
    if light < 0.0 && moonlight > 0.0 {
        color = mix(BG, mix(base, PURPLE, 0.48), (if land { 0.08 } else { 0.055 }) + 0.08 * moonlight);
    }
    if cloud > 0.03 {
        let mut cloud_rgb = mix(TEXT, CYAN, 0.045);
        let mut lit = 0.10 + 0.86 * lambert;
        if light < 0.0 && moonlight > 0.0 {
            lit += 0.16 * moonlight;
        }
        cloud_rgb = mix(BG, cloud_rgb, lit);
        color = mix(color, cloud_rgb, cloud * 0.91);
    }
    let rim = (1.0 - normal[2]).powf(7.0) * day;
    color = mix(color, mix(BG, CYAN, 0.49), rim * 0.46);
    let mut density = 0.20 + 0.56 * lambert + (if land { 0.09 } else { 0.0 }) + cloud * 0.24;
    density += (detail - 0.5) * 0.11 + (jitter - 0.5) * 0.10;
    if light < 0.0 {
        density = 0.12 + (if land { 0.11 } else { 0.02 }) + cloud * 0.06;
        if moonlight > 0.0 {
            density += cloud * 0.20 * moonlight;
        }
    }
    // HDR-only specular sun glint on open water (does not alter SDR output).
    let mut glint = 0.0;
    if !land && light > 0.0 && cloud < 0.2 {
        let h = unit([e.sun[0], e.sun[1], e.sun[2] + 1.0]);
        glint = dot(normal, h).max(0.0).powf(180.0) * (1.0 - cloud * 5.0);
    }
    if let Some(r) = &e.real {
        // City lights on the night side, dimmed by cloud, in the Quasar
        // yellow/orange; a small HDR boost on HDR outputs.
        if r.lights_gain > 0.0 && light < 0.06 {
            let night = 1.0 - smoothstep(-0.10, 0.06, light);
            let k = (r.lights.sample(lon, lat) as f64 / 255.0 * night * r.lights_gain * (1.0 - 0.8 * cloud)).min(1.0);
            if k > 0.015 {
                color = mix(color, mix(YELLOW, ORANGE, 0.30), (0.30 + 0.70 * k) * k.sqrt());
                density = density.max(0.16 + 0.55 * k);
                glint = glint.max(0.6 * k);
            }
        }
    }
    (glyph_for(density, 0.07), color, glint)
}

#[inline]
fn wrap_lon(l: f64) -> f64 {
    (l + 180.0).rem_euclid(360.0) - 180.0
}

pub fn moon_cell(normal: V3, albedo: &Raster, basis: &Basis, sun: V3, jitter: f64) -> (u8, Rgb) {
    let (lon, lat) = lonlat(normal, basis);
    let reflectance = albedo.sample(lon, lat) as f64 / 255.0;
    let value = clamp01((reflectance - 0.30) / 0.32);
    let light = 0.0f64.max(dot(normal, sun)).powf(0.60);
    let mut gray = mix(MUTED, TEXT, value);
    gray = mix(gray, PURPLE, 0.11);
    let color = mix(BG, gray, 0.045 + 0.94 * light * (0.32 + 0.68 * value));
    let density = 0.13 + 0.78 * light * (0.25 + 0.75 * value) + (jitter - 0.5) * 0.06;
    (glyph_for(density, 0.0), color)
}

/// The thin ASCII atmosphere ring just outside the Earth's limb.
#[inline]
pub fn atmosphere_cell(u: f64, v: f64, sun: V3) -> (u8, Rgb, f64) {
    let tangent = unit([u, v, 0.02]);
    let glow = 0.0f64.max(dot(tangent, sun));
    (b'.', mix(BG, CYAN, 0.07 + glow * 0.28), glow)
}
