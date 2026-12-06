//! Rare visitors: small pieces of space history that now and then cross the
//! scene. Deliberately undocumented beyond the `visitors` switch.
//!
//! Every visit is a pure function of time (a hash of the seed and the time
//! window), so all presenters (monitors, lock screen, Plasma) agree. The
//! sprites use only the font atlas alphabet and palette tokens, and are lit
//! by the scene's sun, so they look like part of the original rendering.
//!
//! Frequency: one random visit per `WINDOW` with probability `1/ODDS`
//! (about one a day of screen time), plus one on each object's anniversary.
//! Hidden `--mode` moments show their object every `MOMENT_WINDOW`.

use std::f64::consts::PI;

use super::earth::V3;
use super::layout::Layout;
use super::MoonPos;
use crate::grid::{Cell, Grid};
use crate::palette::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Sputnik 1 (1957).
    Sputnik,
    /// Hubble Space Telescope (1990).
    Hubble,
    /// Apollo command and service module, orbiting the Moon.
    Apollo,
    /// Space Shuttle orbiter (1981).
    Shuttle,
    /// Potočnik's ("Noordung") rotating wheel station (1928).
    Wheel,
    /// Voyager 1 (1977), heading out of the solar system.
    Voyager,
}

pub const KINDS: [Kind; 6] = [Kind::Sputnik, Kind::Hubble, Kind::Apollo, Kind::Shuttle, Kind::Wheel, Kind::Voyager];

/// Random visits: one chance per window.
pub const WINDOW: f64 = 6.0 * 3600.0;
/// 1 in ODDS windows gets a visit: about one a day.
pub const ODDS: u64 = 4;
/// Hidden moment modes: the moment's object once per this window.
pub const MOMENT_WINDOW: f64 = 20.0 * 60.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    /// Low Earth orbit: crosses in front of the Earth, hidden behind it.
    Leo,
    /// Orbits the Moon, hidden behind it.
    Lunar,
    /// Far away: only over empty sky.
    Far,
}

impl Kind {
    fn class(self) -> Class {
        match self {
            Kind::Sputnik | Kind::Hubble | Kind::Shuttle => Class::Leo,
            Kind::Apollo => Class::Lunar,
            Kind::Wheel | Kind::Voyager => Class::Far,
        }
    }

    /// Seconds on screen.
    pub fn duration(self) -> f64 {
        match self {
            Kind::Sputnik => 50.0,
            Kind::Hubble => 80.0,
            Kind::Shuttle => 70.0,
            Kind::Apollo => 160.0,
            Kind::Wheel => 150.0,
            Kind::Voyager => 180.0,
        }
    }

    /// (month, day, UTC seconds of day) of the anniversaries.
    fn anniversaries(self) -> &'static [(u32, u32, u32)] {
        match self {
            // 1957-10-04 19:28:34 UTC launch.
            Kind::Sputnik => &[(10, 4, 19 * 3600 + 28 * 60 + 34)],
            // STS-31 launch, 1990-04-24 12:33:51 UTC.
            Kind::Hubble => &[(4, 24, 12 * 3600 + 33 * 60 + 51)],
            // Apollo 11 landing 1969-07-20 20:17:40 UTC; Apollo 8 Earthrise
            // 1968-12-24 16:39:39 UTC.
            Kind::Apollo => &[(7, 20, 20 * 3600 + 17 * 60 + 40), (12, 24, 16 * 3600 + 39 * 60 + 39)],
            // STS-1 launch, 1981-04-12 12:00:03 UTC.
            Kind::Shuttle => &[(4, 12, 12 * 3600 + 3)],
            Kind::Wheel => &[],
            // Launch, 1977-09-05 12:56:00 UTC.
            Kind::Voyager => &[(9, 5, 12 * 3600 + 56 * 60)],
        }
    }

    /// Sprite facing +x: (glyph rows, material rows). Materials: w text,
    /// s subtext, m muted, b blue, y yellow, c cyan, space = empty.
    fn sprite(self, stage: u8) -> (&'static [&'static str], &'static [&'static str]) {
        match (self, stage) {
            (Kind::Sputnik, _) => (&["~-. ", "   @", "~-. "], &["mms ", "   w", "mms "]),
            (Kind::Hubble, _) => (&[" ==     ", "X#%%%%o:", " ==     "], &[" bb     ", "sswwwwsm", " bb     "]),
            (Kind::Apollo, _) => (&["x###%:"], &["mssswm"]),
            (Kind::Shuttle, _) => (&[":%x.    ", "##%%%%%o", ":%x.    "], &["mwsm    ", "swwwwwwm", "mwsm    "]),
            // The ring's windows are animated in `glyph_at`.
            (Kind::Wheel, _) => (&[" ... ", ".-@-.", " ... "], &[" sss ", "smcms", " sss "]),
            (Kind::Voyager, 0) => (&["  .#.   ", "-~#@#--.", "  .o.   "], &["  sws   ", "mmswsmmm", "  sys   "]),
            (Kind::Voyager, 1) => (&["-@-."], &["mwmm"]),
            (Kind::Voyager, _) => (&["."], &["w"]),
        }
    }
}

/// One scheduled appearance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visit {
    pub kind: Kind,
    pub start: f64,
    pub dur: f64,
    /// Per-visit randomness (path, direction).
    pub h: u64,
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Uniform 0..1 from bits `k*10..` of a hash.
fn frac(h: u64, k: u32) -> f64 {
    (splitmix(h ^ (k as u64 + 1).wrapping_mul(0xA24B_AED4_963E_E407)) >> 11) as f64 / (1u64 << 53) as f64
}

/// Civil date (year, month, day) of a day count since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 }, m, d)
}

fn within(t: f64, v: Visit) -> Option<Visit> {
    (t >= v.start && t < v.start + v.dur).then_some(v)
}

/// The visit in progress at `t`, if any. `moment`: the object of a hidden
/// moment mode (shown every `MOMENT_WINDOW`, even with `enabled` off).
pub fn visit_at(t: f64, seed: i64, epoch: f64, enabled: bool, moment: Option<Kind>) -> Option<Visit> {
    if !t.is_finite() {
        return None;
    }
    let seed = seed as u64;
    if let Some(kind) = moment {
        let k = (t / MOMENT_WINDOW).floor();
        let h = splitmix(seed ^ 0x6D6F_6D65_6E74 ^ (k as i64 as u64));
        let dur = kind.duration();
        let start = k * MOMENT_WINDOW + frac(h, 0) * (MOMENT_WINDOW - dur);
        if let Some(v) = within(t, Visit { kind, start, dur, h }) {
            return Some(v);
        }
    }
    if !enabled {
        return None;
    }
    // Anniversaries: once on the day, at the moment's UTC time of day.
    let day = (t / 86_400.0).floor();
    let (_, m, d) = civil_from_days(day as i64);
    for kind in KINDS {
        for &(am, ad, secs) in kind.anniversaries() {
            if (am, ad) == (m, d) {
                let h = splitmix(seed ^ day as i64 as u64 ^ 0x616E_6E69);
                if let Some(v) = within(t, Visit { kind, start: day * 86_400.0 + secs as f64, dur: kind.duration(), h })
                {
                    return Some(v);
                }
            }
        }
    }
    // Random visits; never in the window of the epoch (the original view).
    let k = (t / WINDOW).floor();
    if k == (epoch / WINDOW).floor() {
        return None;
    }
    let h = splitmix(seed ^ (k as i64 as u64).wrapping_mul(0x9E37_79B9));
    if h % ODDS != 0 {
        return None;
    }
    let kind = KINDS[((h >> 8) % KINDS.len() as u64) as usize];
    let dur = kind.duration();
    let start = k * WINDOW + frac(h, 1) * (WINDOW - dur);
    within(t, Visit { kind, start, dur, h })
}

/// Where the visitor is: centre in pixels, depth class, facing (+1: +x).
struct Place {
    x: f64,
    y: f64,
    /// Leo: in front of the Earth. Lunar: in front of the Moon.
    front: bool,
    facing: f64,
}

fn place(v: &Visit, u: f64, l: &Layout, moon: &MoonPos) -> Place {
    let h = v.h;
    match v.kind.class() {
        Class::Leo => {
            let dir = if frac(h, 2) < 0.5 { 1.0 } else { -1.0 };
            let a = l.er * (1.06 + 0.08 * frac(h, 3));
            let b = l.er * (0.10 + 0.28 * frac(h, 4));
            let s = if frac(h, 5) < 0.5 { 1.0 } else { -1.0 };
            let tilt = (frac(h, 6) - 0.5) * 0.5;
            let span = PI + 0.6;
            let at = |u: f64| -> (f64, f64, f64) {
                let phi = if dir > 0.0 { PI + 0.3 - u * span } else { -0.3 + u * span };
                let (x0, y0) = (a * phi.cos(), -s * b * phi.sin());
                let (c, sn) = (tilt.cos(), tilt.sin());
                (l.ex + x0 * c - y0 * sn, l.ey + x0 * sn + y0 * c, phi.sin())
            };
            let (x, y, z) = at(u);
            let (x2, _, _) = at(u + 0.002);
            Place { x, y, front: z > 0.0, facing: if x2 >= x { 1.0 } else { -1.0 } }
        }
        Class::Lunar => {
            let a = moon.r * (1.6 + 0.3 * frac(h, 3));
            let b = moon.r * (0.20 + 0.25 * frac(h, 4));
            let s = if frac(h, 5) < 0.5 { 1.0 } else { -1.0 };
            let at = |u: f64| -> (f64, f64, f64) {
                let phi = -PI / 2.0 - 0.4 + u * (2.0 * PI + 0.8);
                (moon.x + a * phi.sin(), moon.y - s * b * phi.cos(), phi.cos())
            };
            let (x, y, z) = at(u);
            let (x2, _, _) = at(u + 0.002);
            Place { x, y, front: z > 0.0, facing: if x2 >= x { 1.0 } else { -1.0 } }
        }
        Class::Far => {
            let d = &l.design;
            let (dw, dh) = (d.x1 - d.x0, d.y1 - d.y0);
            // Empty sky: a band above the Earth, or low on the right below
            // the lock-screen controls.
            let (x0, y0) = if frac(h, 2) < 0.5 {
                (d.x0 + dw * (0.06 + 0.40 * frac(h, 3)), d.y0 + dh * (0.05 + 0.08 * frac(h, 4)))
            } else {
                (d.x0 + dw * (0.62 + 0.26 * frac(h, 3)), d.y0 + dh * (0.80 + 0.12 * frac(h, 4)))
            };
            let drift = (frac(h, 5) - 0.5) * 0.08 * dw;
            Place { x: x0 + drift * u, y: y0, front: false, facing: if drift >= 0.0 { 1.0 } else { -1.0 } }
        }
    }
}

fn material(m: u8) -> Rgb {
    match m {
        b'w' => TEXT,
        b's' => SUBTEXT,
        b'b' => BLUE,
        b'y' => YELLOW,
        b'c' => CYAN,
        _ => MUTED,
    }
}

/// Glyph of a sprite cell; animates the wheel's windows (one lit pair
/// turning around the ring every 8 s).
fn glyph_at(kind: Kind, glyph: u8, col: usize, row: usize, t: f64) -> u8 {
    if kind != Kind::Wheel || glyph != b'.' {
        return glyph;
    }
    // Ring positions clockwise from top-left.
    let k = match (row, col) {
        (0, 1) => 0,
        (0, 2) => 1,
        (0, 3) => 2,
        (1, 4) => 3,
        (2, 3) => 4,
        (2, 2) => 5,
        (2, 1) => 6,
        (1, 0) => 7,
        _ => return glyph,
    };
    let step = (t / 1.0).floor().rem_euclid(8.0) as usize;
    if (k + 8 - step) % 4 == 0 {
        b'o'
    } else {
        b'.'
    }
}

/// Draw the visit onto `g`. `fg`: the frame's foreground cells (glyph 0 =
/// sky), `moon`: the Moon as drawn in that foreground, `sun`: the light
/// direction in camera space.
#[allow(clippy::too_many_arguments)]
pub fn draw(v: &Visit, t: f64, sun: V3, l: &Layout, moon: &MoonPos, reserve: bool, fg: &[Cell], g: &mut Grid) {
    let u = ((t - v.start) / v.dur).clamp(0.0, 1.0);
    let p = place(v, u, l, moon);
    let stage = match (v.kind, u) {
        (Kind::Voyager, u) if u > 0.80 => 2,
        (Kind::Voyager, u) if u > 0.45 => 1,
        _ => 0,
    };
    let (rows, mats) = v.kind.sprite(stage);
    let (h, w) = (rows.len(), rows[0].len());
    let class = v.kind.class();
    let amt = match class {
        Class::Leo => 0.95,
        Class::Lunar => 0.85,
        Class::Far => 0.70,
    } * if v.kind == Kind::Voyager && stage == 2 { 0.6 } else { 1.0 };
    let (cw, ch) = (l.cw as f64, l.ch as f64);
    let col0 = ((p.x - l.ox as f64) / cw).floor() as i64 - (w as i64) / 2;
    let row0 = ((p.y - l.oy as f64) / ch).floor() as i64 - (h as i64) / 2;
    let margin = cw;
    for (r, (line, mline)) in rows.iter().zip(mats.iter()).enumerate() {
        let (line, mline) = (line.as_bytes(), mline.as_bytes());
        // In front of the Earth or Moon, clear the row's span plus one cell
        // either side, so the craft reads as a silhouette against the busy
        // surface glyphs instead of blending into them.
        if class != Class::Far && p.front {
            let cols = (0..w).filter(|&c| line[if p.facing >= 0.0 { c } else { w - 1 - c }] != b' ');
            let (a, b) = (cols.clone().min().unwrap_or(0) as i64 - 1, cols.max().unwrap_or(0) as i64 + 1);
            for c in a..=b {
                let (col, row) = (col0 + c, row0 + r as i64);
                if col < 0 || row < 0 || col >= l.cols as i64 || row >= l.rows as i64 {
                    continue;
                }
                let (px, py) = l.cell_center(col as u32, row as u32);
                let rb = &l.reserved;
                if reserve && px > rb.x0 - margin && px < rb.x1 + margin && py > rb.y0 - margin && py < rb.y1 + margin {
                    continue;
                }
                let i = (row as u32 * l.cols + col as u32) as usize;
                if fg[i].glyph != 0 {
                    g.cells[i] = Cell::EMPTY;
                }
            }
        }
        for c in 0..w {
            // Mirror when moving left.
            let sc = if p.facing >= 0.0 { c } else { w - 1 - c };
            let glyph = glyph_at(v.kind, line[sc], sc, r, t);
            if glyph == b' ' {
                continue;
            }
            let (col, row) = (col0 + c as i64, row0 + r as i64);
            if col < 0 || row < 0 || col >= l.cols as i64 || row >= l.rows as i64 {
                continue;
            }
            let (px, py) = l.cell_center(col as u32, row as u32);
            let rb = &l.reserved;
            if reserve && px > rb.x0 - margin && px < rb.x1 + margin && py > rb.y0 - margin && py < rb.y1 + margin {
                continue;
            }
            let i = (row as u32 * l.cols + col as u32) as usize;
            let in_earth = ((px - l.ex).powi(2) + (py - l.ey).powi(2)).sqrt() <= l.er * 1.03;
            let in_moon = ((px - moon.x).powi(2) + (py - moon.y).powi(2)).sqrt() <= moon.r * 1.01;
            let hidden = match class {
                Class::Leo => !p.front && in_earth,
                Class::Lunar => (!p.front && in_moon) || (in_earth && !moon.in_front),
                Class::Far => fg[i].glyph != 0,
            };
            if hidden {
                continue;
            }
            // Lit from the scene's sun: the sunward side of the sprite brighter.
            let nx = (c as f64 - (w as f64 - 1.0) / 2.0) / (w as f64 / 2.0).max(1.0) * p.facing.signum();
            let ny = ((h as f64 - 1.0) / 2.0 - r as f64) / (h as f64 / 2.0).max(1.0);
            let light = 0.66 + 0.34 * (nx * sun[0] + ny * sun[1]).clamp(-1.0, 1.0);
            let rgb = quantize(mix(BG, material(mline[sc]), amt * light));
            g.cells[i] = Cell::new(glyph, rgb);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::ALPHABET;

    #[test]
    fn sprites_use_the_atlas_alphabet_and_known_materials() {
        for kind in KINDS {
            for stage in 0..3 {
                let (rows, mats) = kind.sprite(stage);
                assert_eq!(rows.len(), mats.len(), "{kind:?}");
                for (r, m) in rows.iter().zip(mats.iter()) {
                    assert_eq!(r.len(), m.len(), "{kind:?} {r:?}");
                    assert_eq!(r.len(), rows[0].len(), "{kind:?}: ragged sprite");
                    for (g, mm) in r.bytes().zip(m.bytes()) {
                        assert!(ALPHABET.contains(&g), "{kind:?}: glyph {:?}", g as char);
                        assert_eq!(g == b' ', mm == b' ', "{kind:?}: glyph/material mismatch in {r:?}");
                        assert!(b" wsmbyc".contains(&mm), "{kind:?}: material {:?}", mm as char);
                    }
                }
            }
        }
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days((crate::scene::DEFAULT_EPOCH / 86_400.0) as i64), (2026, 11, 11));
        assert_eq!(civil_from_days(-14_182_940 / 86_400 - 1), (1969, 7, 20));
    }

    #[test]
    fn rare_but_present() {
        // Over two simulated years, sampled once a minute: about one random
        // visit a day, every kind seen, none in the epoch's window.
        let epoch = crate::scene::DEFAULT_EPOCH;
        let mut starts = std::collections::BTreeSet::new();
        let mut kinds = std::collections::BTreeSet::new();
        let t0 = epoch - 365.0 * 86_400.0;
        for k in 0..(2 * 365 * 24 * 60) {
            let t = t0 + k as f64 * 60.0;
            if let Some(v) = visit_at(t, 20_261_111, epoch, true, None) {
                starts.insert(v.start as i64);
                kinds.insert(format!("{:?}", v.kind));
                assert!((t / WINDOW).floor() != (epoch / WINDOW).floor(), "visit in the epoch window");
            }
        }
        let per_day = starts.len() as f64 / 730.0;
        assert!((0.6..=1.6).contains(&per_day), "{per_day:.2} visits a day");
        assert_eq!(kinds.len(), KINDS.len(), "{kinds:?}");
        assert!(visit_at(epoch, 20_261_111, epoch, true, None).is_none());
    }

    #[test]
    fn off_means_off_except_moment_modes() {
        let t0 = crate::scene::DEFAULT_EPOCH + 30.0 * 86_400.0;
        assert!((0..20_000).all(|k| visit_at(t0 + k as f64 * 60.0, 1, 0.0, false, None).is_none()));
        // A moment's object turns up within every MOMENT_WINDOW.
        for w in 0..10 {
            let base = (t0 / MOMENT_WINDOW).floor() * MOMENT_WINDOW + w as f64 * MOMENT_WINDOW;
            let seen = (0..(MOMENT_WINDOW as i64 / 10))
                .any(|k| visit_at(base + k as f64 * 10.0, 1, 0.0, false, Some(Kind::Sputnik)).is_some());
            assert!(seen, "window {w}");
        }
    }

    /// Preview aid: `cargo test --release upcoming_visits -- --ignored --nocapture`
    /// lists the next visits for the default seed, to render with `--time`.
    #[test]
    #[ignore]
    fn upcoming_visits() {
        let now = crate::now();
        let mut last = None;
        let mut k = 0;
        while k < 60 * 24 * 60 {
            let t = (now / 60.0).floor() * 60.0 + k as f64 * 60.0;
            if let Some(v) = visit_at(t, 20_261_111, crate::scene::DEFAULT_EPOCH, true, None) {
                if last != Some(v.start) {
                    println!("{:?}: start {:.0}, mid-pass {:.0}", v.kind, v.start, v.start + v.dur / 2.0);
                    last = Some(v.start);
                }
            }
            k += 1;
        }
    }

    #[test]
    fn anniversary_visits() {
        // 2027-10-04 19:28:34 UTC + 10 s: Sputnik.
        let t = 1_822_678_114.0 + 10.0;
        assert_eq!(civil_from_days((t / 86_400.0) as i64), (2027, 10, 4));
        assert_eq!(visit_at(t, 7, 0.0, true, None).map(|v| v.kind), Some(Kind::Sputnik));
    }
}
