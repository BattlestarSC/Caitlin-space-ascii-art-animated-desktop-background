//! Real-time sun and Moon for `mode = "real"`. Offline: low-precision
//! formulas, accurate to a small fraction of a degree, which is far below
//! one character cell on the globe.
//!
//! - Sun: the Astronomical Almanac's low-precision solar coordinates
//!   (about 0.01° for 1950–2050) and Greenwich mean sidereal time give
//!   the subsolar point.
//! - Moon: the phase angle from Meeus, *Astronomical Algorithms* (2nd ed.)
//!   eq. 48.4, with the principal periodic terms (illuminated fraction to
//!   about 0.01).

use std::f64::consts::PI;

const DEG: f64 = PI / 180.0;

/// Days since J2000.0 (2000-01-01 12:00 TT, here taken as UTC; the
/// ~70 s difference is ~0.0003° of sun motion).
fn days_j2000(unix: f64) -> f64 {
    unix / 86_400.0 + 2_440_587.5 - 2_451_545.0
}

fn wrap180(d: f64) -> f64 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}

/// Subsolar point (latitude, longitude) in degrees, longitude east-positive.
pub fn subsolar_point(unix: f64) -> (f64, f64) {
    let n = days_j2000(unix);
    let l = (280.460 + 0.985_647_4 * n).rem_euclid(360.0);
    let g = (357.528 + 0.985_600_3 * n).rem_euclid(360.0) * DEG;
    let lambda = (l + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()) * DEG;
    let eps = (23.439 - 0.000_000_4 * n) * DEG;
    let ra = (eps.cos() * lambda.sin()).atan2(lambda.cos()) / DEG;
    let dec = (eps.sin() * lambda.sin()).asin() / DEG;
    let gmst = (280.460_618_37 + 360.985_647_366_29 * n).rem_euclid(360.0);
    (dec, wrap180(ra - gmst))
}

/// Unit vector towards the sun in Earth-fixed coordinates (x towards 0°E on
/// the equator, z towards the north pole), matching `earth::camera_basis`.
pub fn sun_vector(unix: f64) -> [f64; 3] {
    let (lat, lon) = subsolar_point(unix);
    let (lat, lon) = (lat * DEG, lon * DEG);
    [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoonPhase {
    /// Sun–Moon–Earth angle in degrees: 0 = full, 180 = new.
    pub phase_angle: f64,
    /// Illuminated fraction of the disk, 0..1.
    pub illuminated: f64,
    /// True from new to full Moon.
    pub waxing: bool,
}

pub fn moon_phase(unix: f64) -> MoonPhase {
    let t = days_j2000(unix) / 36_525.0;
    let d =
        297.850_192_1 + 445_267.111_403_4 * t - 0.001_881_9 * t * t + t.powi(3) / 545_868.0 - t.powi(4) / 113_065_000.0;
    let m = 357.529_109_2 + 35_999.050_290_9 * t - 0.000_153_6 * t * t + t.powi(3) / 24_490_000.0;
    let mp =
        134.963_396_4 + 477_198.867_505_5 * t + 0.008_741_4 * t * t + t.powi(3) / 69_699.0 - t.powi(4) / 14_712_000.0;
    let (dr, mr, mpr) = (d * DEG, m * DEG, mp * DEG);
    let i = 180.0 - d - 6.289 * mpr.sin() + 2.100 * mr.sin()
        - 1.274 * (2.0 * dr - mpr).sin()
        - 0.658 * (2.0 * dr).sin()
        - 0.214 * (2.0 * mpr).sin()
        - 0.110 * dr.sin();
    let i = i.rem_euclid(360.0);
    // Fold to 0..180; the elongation's sign decides waxing vs waning.
    let phase_angle = if i > 180.0 { 360.0 - i } else { i };
    let illuminated = (1.0 + (phase_angle * DEG).cos()) / 2.0;
    MoonPhase { phase_angle, illuminated, waxing: d.rem_euclid(360.0) < 180.0 }
}

/// Light direction for shading the Moon's visible disk (x right, y up,
/// z towards the viewer) that reproduces the real phase: full = facing
/// the viewer, new = behind the Moon, waxing lit on the right as seen
/// from the northern hemisphere.
pub fn moon_light(p: &MoonPhase) -> [f64; 3] {
    let a = p.phase_angle * DEG;
    let side = if p.waxing { 1.0 } else { -1.0 };
    [side * a.sin(), 0.0, a.cos()]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UNIX seconds for a UTC date/time (proleptic Gregorian).
    fn utc(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> f64 {
        let (y2, m2) = if mo <= 2 { (y - 1, mo + 12) } else { (y, mo) };
        let days = 365 * y2 + y2 / 4 - y2 / 100 + y2 / 400 + (153 * (m2 - 3) + 2) / 5 + d - 719_469;
        (days * 86_400 + h * 3600 + mi * 60) as f64
    }

    #[test]
    fn utc_helper_matches_unix_epoch() {
        assert_eq!(utc(1970, 1, 1, 0, 0), 0.0);
        assert_eq!(utc(2026, 11, 11, 0, 0), crate::scene::DEFAULT_EPOCH);
    }

    #[test]
    fn subsolar_latitude_follows_the_seasons() {
        // 2026 March equinox 14:46 UTC, June solstice 21 June 08:24 UTC,
        // December solstice 21 December 20:50 UTC.
        assert!(subsolar_point(utc(2026, 3, 20, 14, 46)).0.abs() < 0.05);
        assert!((subsolar_point(utc(2026, 6, 21, 8, 24)).0 - 23.43).abs() < 0.05);
        assert!((subsolar_point(utc(2026, 12, 21, 20, 50)).0 + 23.43).abs() < 0.05);
    }

    #[test]
    fn subsolar_longitude_follows_the_clock() {
        // Mid-February the equation of time is about -14 min: the sun
        // crosses Greenwich at ~12:14 UTC, so at 12:00 it is ~3.5° east.
        let (_, lon) = subsolar_point(utc(2026, 2, 11, 12, 0));
        assert!((lon - 3.5).abs() < 0.3, "lon {lon}");
        // Early November it is about +16 min: ~4° west at 12:00 UTC.
        let (_, lon) = subsolar_point(utc(2026, 11, 3, 12, 0));
        assert!((lon + 4.1).abs() < 0.3, "lon {lon}");
        // Six hours later the sun is ~90° further west.
        let (_, a) = subsolar_point(utc(2026, 11, 3, 18, 0));
        assert!((wrap180(lon - a) - 90.0).abs() < 0.2);
    }

    #[test]
    fn moon_phase_at_2026_eclipses() {
        // Annular solar eclipse 17 Feb 2026 ~12:12 UTC and total solar
        // eclipse 12 Aug 2026 ~17:46 UTC: new Moon.
        assert!(moon_phase(utc(2026, 2, 17, 12, 12)).illuminated < 0.005);
        assert!(moon_phase(utc(2026, 8, 12, 17, 46)).illuminated < 0.005);
        // Total lunar eclipse 3 Mar 2026 ~11:33 UTC: full Moon.
        assert!(moon_phase(utc(2026, 3, 3, 11, 33)).illuminated > 0.995);
        // A week after new: first quarter, waxing; a week after full: waning.
        let q1 = moon_phase(utc(2026, 2, 24, 12, 0));
        assert!(q1.waxing && (q1.illuminated - 0.5).abs() < 0.15, "{q1:?}");
        let q3 = moon_phase(utc(2026, 3, 10, 12, 0));
        assert!(!q3.waxing && (q3.illuminated - 0.5).abs() < 0.15, "{q3:?}");
    }

    #[test]
    fn moon_light_matches_phase() {
        let full = moon_light(&MoonPhase { phase_angle: 0.0, illuminated: 1.0, waxing: true });
        assert!((full[2] - 1.0).abs() < 1e-12);
        let new = moon_light(&MoonPhase { phase_angle: 180.0, illuminated: 0.0, waxing: true });
        assert!((new[2] + 1.0).abs() < 1e-12);
        let first = moon_light(&MoonPhase { phase_angle: 90.0, illuminated: 0.5, waxing: true });
        assert!(first[0] > 0.99, "waxing is lit on the right");
        let last = moon_light(&MoonPhase { phase_angle: 90.0, illuminated: 0.5, waxing: false });
        assert!(last[0] < -0.99);
    }
}
