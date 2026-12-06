//! Background sky for the animated scene: a fixed star catalogue on the
//! celestial sphere and a particle-based Milky Way band. Both are rotated by
//! the camera's orbital motion, so the field drifts slowly and the band
//! sweeps through the view a couple of times per orbit.

use crate::noise::{fbm, smoothstep, unit_f64};
use crate::palette::*;

use super::earth::{dot, unit, V3};

#[derive(Clone, Debug)]
pub struct Star {
    pub dir: V3,
    pub bright: f64,
    pub hue: Rgb,
    pub period: f64,
    pub phase: f64,
}

#[derive(Clone, Debug)]
pub struct Particle {
    pub dir: V3,
    pub weight: f32,
}

const STAR_HUES: [Rgb; 5] = [TEXT, SUBTEXT, PURPLE, CYAN, YELLOW];

fn random_dir(k: u64) -> V3 {
    // Uniform on the sphere.
    let z = unit_f64(k) * 2.0 - 1.0;
    let a = unit_f64(k ^ 0xA5A5_5A5A_0F0F_F0F0) * std::f64::consts::TAU;
    let r = (1.0 - z * z).max(0.0).sqrt();
    [r * a.cos(), r * a.sin(), z]
}

/// `per_steradian` ~ 180 reproduces the original density of 0.004 stars per
/// character cell for the default field of view.
pub fn star_catalogue(seed: i64, per_steradian: f64) -> Vec<Star> {
    let count = (per_steradian * 4.0 * std::f64::consts::PI).round().max(0.0) as u64;
    let base = (seed as u64).wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x5354_4152;
    (0..count)
        .map(|i| {
            let k = base.wrapping_add(i.wrapping_mul(0x9E37_79B9));
            Star {
                dir: random_dir(k),
                bright: unit_f64(k ^ 1),
                hue: STAR_HUES[(unit_f64(k ^ 2) * 5.0) as usize % 5],
                period: 7.0 + 17.0 * unit_f64(k ^ 3),
                phase: unit_f64(k ^ 4),
            }
        })
        .collect()
}

/// Galactic plane normal in the inertial frame (tilted ~60° to the equator,
/// as the real one is, so it is inclined to the camera orbit).
pub fn galactic_basis() -> (V3, V3, V3) {
    let n = unit([-0.4838, 0.7468, 0.4560]);
    let a = unit([n[1], -n[0], 0.0]);
    let b = [n[1] * a[2] - n[2] * a[1], n[2] * a[0] - n[0] * a[2], n[0] * a[1] - n[1] * a[0]];
    (n, a, b)
}

pub fn milky_way(seed: i64, count: usize) -> Vec<Particle> {
    let (n, a, b) = galactic_basis();
    let base = (seed as u64) ^ 0x004D_494C_4B59;
    let mut out = Vec::with_capacity(count);
    let mut i = 0u64;
    while out.len() < count && i < count as u64 * 8 {
        let k = base.wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A));
        i += 1;
        let l = unit_f64(k) * std::f64::consts::TAU;
        // Band width and clumping vary along galactic longitude.
        let width = 0.055 + 0.05 * fbm(l * 1.7, 3.1, seed + 77);
        // Approximate normal distribution (Irwin–Hall, 4 terms).
        let g = (unit_f64(k ^ 11) + unit_f64(k ^ 12) + unit_f64(k ^ 13) + unit_f64(k ^ 14) - 2.0) * 1.732;
        let bl = g * width * 0.5;
        let clump = fbm(l * 5.0, bl * 9.0, seed + 91);
        // Brighter toward the galactic centre direction (l ~ 0).
        let core = 0.55 + 0.45 * (0.5 + 0.5 * l.cos()).powf(2.0);
        let accept = smoothstep(0.30, 0.75, clump) * core;
        if unit_f64(k ^ 21) > accept * 1.25 {
            continue;
        }
        let (cl, sl) = (l.cos(), l.sin());
        let (cb, sb) = (bl.cos(), bl.sin());
        let dir = [
            (a[0] * cl + b[0] * sl) * cb + n[0] * sb,
            (a[1] * cl + b[1] * sl) * cb + n[1] * sb,
            (a[2] * cl + b[2] * sl) * cb + n[2] * sb,
        ];
        out.push(Particle { dir, weight: (0.55 + 0.6 * clump) as f32 });
    }
    out
}

/// Perspective projection of an inertial direction for a camera at `center`
/// (unit, from Earth to camera) looking back at Earth.
#[inline]
pub fn project(dir: V3, east: V3, north: V3, center: V3, f_px: f64, cx: f64, cy: f64) -> Option<(f64, f64)> {
    let depth = -dot(dir, center);
    if depth <= 0.05 {
        return None;
    }
    let sx = dot(dir, east) / depth;
    let sy = dot(dir, north) / depth;
    Some((cx + sx * f_px, cy - sy * f_px))
}
