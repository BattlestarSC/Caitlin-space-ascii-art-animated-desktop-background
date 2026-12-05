//! Exact ports of the value-noise helpers in generate.py.
//!
//! Python evaluates `hash_noise` with unbounded integers masked to 32 bits;
//! arithmetic modulo 2^32 is a ring homomorphism, so wrapping `u32` maths
//! gives bit-identical results, including for negative coordinates.

#[inline]
pub fn smoothstep(lo: f64, hi: f64, x: f64) -> f64 {
    let t = crate::palette::clamp01((x - lo) / (hi - lo));
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn hash_noise(x: i64, y: i64, seed: i64) -> f64 {
    let mut n = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add((seed as u32).wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    n as f64 / 4_294_967_295.0
}

#[inline]
pub fn noise(x: f64, y: f64, seed: i64) -> f64 {
    let ix = x.floor();
    let iy = y.floor();
    let (mut fx, mut fy) = (x - ix, y - iy);
    fx = fx * fx * (3.0 - 2.0 * fx);
    fy = fy * fy * (3.0 - 2.0 * fy);
    let (ix, iy) = (ix as i64, iy as i64);
    let a = hash_noise(ix, iy, seed);
    let b = hash_noise(ix + 1, iy, seed);
    let c = hash_noise(ix, iy + 1, seed);
    let d = hash_noise(ix + 1, iy + 1, seed);
    (a + (b - a) * fx) * (1.0 - fy) + (c + (d - c) * fx) * fy
}

#[inline]
pub fn fbm(x: f64, y: f64, seed: i64) -> f64 {
    noise(x, y, seed) * 0.52
        + noise(x * 2.03, y * 2.03, seed + 1) * 0.27
        + noise(x * 4.07, y * 4.07, seed + 2) * 0.14
        + noise(x * 8.11, y * 8.11, seed + 3) * 0.07
}

/// Cheap 64-bit mixer for deterministic per-object randomness (stars, Milky
/// Way particles). Not used by the ported artwork code paths.
#[inline]
pub fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Uniform f64 in [0, 1) from a key.
#[inline]
pub fn unit_f64(key: u64) -> f64 {
    (mix64(key) >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_noise_matches_python() {
        // Values computed with generate.py's hash_noise.
        assert_eq!(hash_noise(0, 0, 0), 0.0);
        let v = hash_noise(3, 7, 20261111 + 900);
        assert!((0.0..=1.0).contains(&v));
        // Negative coordinates must wrap like Python's & 0xFFFFFFFF.
        let p = |x: i64, y: i64, s: i64| -> f64 {
            let n = (x * 374761393 + y * 668265263 + s * 1442695041).rem_euclid(1 << 32) as u64;
            let n = ((n ^ (n >> 13)) * 1274126177) & 0xFFFF_FFFF;
            let n = n ^ (n >> 16);
            n as f64 / 4294967295.0
        };
        for &(x, y, s) in &[(-5, 9, 1), (-123, -77, 20261111), (400, 126, 20262011)] {
            assert_eq!(hash_noise(x, y, s), p(x, y, s));
        }
    }
}
