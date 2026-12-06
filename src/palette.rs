//! Quasar palette tokens and the colour arithmetic used by the original
//! `generate.py` (integer RGB, Python-style round-half-to-even).

pub type Rgb = [u8; 3];

pub const fn hex(v: u32) -> Rgb {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// Token names follow `quasar-ascii-earth/generate.py` (`HEX`), which in turn
/// follows `quasar-theme-spec.md` (`rose` is called `red` there).
pub const CRUST: Rgb = hex(0x0F0E14);
pub const MANTLE: Rgb = hex(0x14131A);
pub const BASE: Rgb = hex(0x191820);
pub const SURFACE: Rgb = hex(0x23212C);
pub const BORDER: Rgb = hex(0x3F3D50);
pub const MUTED: Rgb = hex(0x9D99AD);
pub const SUBTEXT: Rgb = hex(0xBAB6C6);
pub const TEXT: Rgb = hex(0xE4E0E9);
pub const BRIGHT: Rgb = hex(0xF3F1F6);
pub const RED: Rgb = hex(0xFD8DA8);
pub const ORANGE: Rgb = hex(0xF69C56);
pub const YELLOW: Rgb = hex(0xDCCD77);
pub const GREEN: Rgb = hex(0xA6DA64);
pub const CYAN: Rgb = hex(0x78D3E3);
pub const BLUE: Rgb = hex(0x88AFFD);
pub const PURPLE: Rgb = hex(0xBEA0FE);
pub const PINK: Rgb = hex(0xFB89CD);

pub const BG: Rgb = CRUST;

pub const NAMED: [(&str, Rgb); 17] = [
    ("crust", CRUST),
    ("mantle", MANTLE),
    ("base", BASE),
    ("surface", SURFACE),
    ("border", BORDER),
    ("muted", MUTED),
    ("subtext", SUBTEXT),
    ("text", TEXT),
    ("bright", BRIGHT),
    ("red", RED),
    ("orange", ORANGE),
    ("yellow", YELLOW),
    ("green", GREEN),
    ("cyan", CYAN),
    ("blue", BLUE),
    ("purple", PURPLE),
    ("pink", PINK),
];

#[inline]
pub fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    hi.min(lo.max(v))
}

#[inline]
pub fn clamp01(v: f64) -> f64 {
    clamp(v, 0.0, 1.0)
}

/// `mix(a, b, t)` from generate.py: per channel `round(x + (y - x) * t)`
/// with Python's round-half-to-even.
#[inline]
pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = clamp01(t);
    let m = |x: u8, y: u8| -> u8 {
        let x = x as f64;
        let y = y as f64;
        (x + (y - x) * t).round_ties_even() as u8
    };
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// Final colour quantisation from generate.py: `round(c / 3) * 3` for every
/// non-background colour. Besides keeping exports compact this suppresses
/// sub-visible colour churn between animation ticks (less damage per frame).
#[inline]
pub fn quantize(c: Rgb) -> Rgb {
    if c == BG {
        return c;
    }
    let q = |v: u8| -> u8 { ((v as f64 / 3.0).round_ties_even() * 3.0) as u8 };
    [q(c[0]), q(c[1]), q(c[2])]
}

pub fn to_hex(c: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

// ---------------------------------------------------------------------------
// Colorimetry for the HDR path.

/// sRGB electro-optical transfer (IEC 61966-2-1), 0..1 -> linear 0..1.
#[inline]
pub fn srgb_to_linear(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear BT.709/sRGB primaries -> linear BT.2020 primaries (ITU-R BT.2087).
#[inline]
pub fn bt709_to_bt2020(c: [f64; 3]) -> [f64; 3] {
    [
        0.627_403_9 * c[0] + 0.329_283_0 * c[1] + 0.043_313_1 * c[2],
        0.069_097_3 * c[0] + 0.919_540_4 * c[1] + 0.011_362_3 * c[2],
        0.016_391_4 * c[0] + 0.088_013_3 * c[1] + 0.895_595_3 * c[2],
    ]
}

/// SMPTE ST 2084 inverse EOTF: absolute luminance in cd/m² -> PQ signal 0..1.
#[inline]
pub fn pq_encode(nits: f64) -> f64 {
    const M1: f64 = 2610.0 / 16384.0;
    const M2: f64 = 2523.0 / 4096.0 * 128.0;
    const C1: f64 = 3424.0 / 4096.0;
    const C2: f64 = 2413.0 / 4096.0 * 32.0;
    const C3: f64 = 2392.0 / 4096.0 * 32.0;
    let y = clamp01(nits / 10_000.0).powf(M1);
    ((C1 + C2 * y) / (1.0 + C3 * y)).powf(M2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_matches_python_rounding() {
        // Python: round(15 + (136 - 15) * 0.5) == round(75.5) == 76 (even)
        assert_eq!(mix([15, 0, 0], [136, 0, 0], 0.5)[0], 76);
        // round(14 + (255-14)*0.5) = round(134.5) = 134
        assert_eq!(mix([14, 0, 0], [255, 0, 0], 0.5)[0], 134);
        assert_eq!(mix(BG, TEXT, 0.0), BG);
        assert_eq!(mix(BG, TEXT, 2.0), TEXT);
    }

    #[test]
    fn quantize_keeps_background() {
        assert_eq!(quantize(BG), BG);
        assert_eq!(quantize([16, 14, 20]), [15, 15, 21]);
        assert_eq!(quantize([255, 254, 1]), [255, 255, 0]);
    }

    #[test]
    fn pq_reference_points() {
        assert!((pq_encode(10_000.0) - 1.0).abs() < 1e-9);
        assert!(pq_encode(0.0) < 1e-6);
        // 203 cd/m² (BT.2408 reference white) is ~0.58 in PQ.
        assert!((pq_encode(203.0) - 0.5807).abs() < 2e-3);
    }
}
