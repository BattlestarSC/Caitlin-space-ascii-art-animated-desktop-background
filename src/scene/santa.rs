//! Deliberately undocumented (like `visitors`): in the week before
//! Christmas and on Christmas Day (18–25 December, UTC), Santa's sleigh and
//! four reindeer ride across the planet's sky twice a day, half an hour
//! each time, slowly enough to be noticed. It is drawn big on purpose.
//!
//! A pure function of time: the two passes of a day sit at hashed times in
//! each half of the UTC day, so all presenters agree. Shapes are filled by
//! coverage into the atlas alphabet and palette tokens only, like the rest
//! of the scene. Only `[scene] visitors = false` turns it off.

use std::f64::consts::PI;

use super::layout::Layout;
use crate::grid::{Cell, Grid};
use crate::noise::unit_f64;
use crate::palette::*;

/// Length of one pass, seconds.
pub const PASS_SECS: f64 = 1800.0;

/// One pass across the sky.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass {
    pub start: f64,
    /// +1: rides to the right, -1: to the left.
    pub dir: f64,
    /// Height of the track as a fraction of the design box height.
    pub height: f64,
}

/// The day's passes, if the day is 18–25 December (UTC).
pub fn passes(day: i64, seed: i64) -> Vec<Pass> {
    let (_, m, d) = super::visitors::civil_from_days(day);
    if m != 12 || !(18..=25).contains(&d) {
        return Vec::new();
    }
    let key = |k: u64| (seed as u64 ^ 0x5A17A).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(day as u64) ^ k;
    (0..2)
        .map(|i| {
            let half = day as f64 * 86_400.0 + i as f64 * 43_200.0;
            Pass {
                start: half + unit_f64(key(10 + i)) * (43_200.0 - PASS_SECS),
                dir: if unit_f64(key(20 + i)) < 0.5 { 1.0 } else { -1.0 },
                height: 0.13 + 0.02 * unit_f64(key(30 + i)),
            }
        })
        .collect()
}

pub fn pass_at(t: f64, seed: i64) -> Option<Pass> {
    let day = (t / 86_400.0).floor() as i64;
    passes(day, seed).into_iter().find(|p| p.start <= t && t < p.start + PASS_SECS)
}

/// True on the eight days (for tests).
#[cfg(test)]
pub fn in_season(t: f64) -> bool {
    let (_, m, d) = super::visitors::civil_from_days((t / 86_400.0).floor() as i64);
    m == 12 && (18..=25).contains(&d)
}

// --- Shapes, in sprite units (1 = one cell width; y down), facing left ---------

#[derive(Clone, Copy)]
enum Shape {
    Ellipse { cx: f64, cy: f64, rx: f64, ry: f64 },
    Segment { x0: f64, y0: f64, x1: f64, y1: f64, r: f64 },
    Tri { a: (f64, f64), b: (f64, f64), c: (f64, f64) },
}

impl Shape {
    fn contains(&self, x: f64, y: f64) -> bool {
        match *self {
            Shape::Ellipse { cx, cy, rx, ry } => ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) <= 1.0,
            Shape::Segment { x0, y0, x1, y1, r } => {
                let (dx, dy) = (x1 - x0, y1 - y0);
                let t = (((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
                let (px, py) = (x0 + t * dx - x, y0 + t * dy - y);
                px * px + py * py <= r * r
            }
            Shape::Tri { a, b, c } => {
                let s = |p: (f64, f64), q: (f64, f64)| (q.0 - p.0) * (y - p.1) - (q.1 - p.1) * (x - p.0);
                let (d1, d2, d3) = (s(a, b), s(b, c), s(c, a));
                !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mat {
    Fur,
    Antler,
    Nose,
    Rein,
    Sleigh,
    Trim,
    Runner,
    Suit,
    Beard,
    Face,
    Sack,
    Belt,
    Spark,
}

fn mat_color(m: Mat) -> Rgb {
    match m {
        Mat::Fur => mix(ORANGE, SUBTEXT, 0.30),
        Mat::Antler => mix(YELLOW, TEXT, 0.25),
        Mat::Nose => RED,
        Mat::Rein => mix(MUTED, ORANGE, 0.25),
        Mat::Sleigh => RED,
        Mat::Trim | Mat::Runner => YELLOW,
        Mat::Suit => mix(RED, PINK, 0.15),
        Mat::Beard => BRIGHT,
        Mat::Face => mix(PINK, TEXT, 0.45),
        Mat::Sack => mix(ORANGE, BORDER, 0.35),
        Mat::Belt => BORDER,
        Mat::Spark => mix(YELLOW, BRIGHT, 0.5),
    }
}

/// How dense a fully covered cell of the material is (0..1).
fn mat_density(m: Mat) -> f64 {
    match m {
        Mat::Rein => 0.30,
        Mat::Antler => 0.65,
        Mat::Spark => 0.55,
        Mat::Beard | Mat::Trim => 0.80,
        _ => 0.95,
    }
}

/// The whole team, facing left, at gallop phase `g` (0..1) and time `t`
/// (for the bob). Later shapes cover earlier ones. Size: about 100 x 30.
fn team(g: f64, t: f64) -> Vec<(Shape, Mat)> {
    let mut v: Vec<(Shape, Mat)> = Vec::new();
    let e = |cx, cy, rx, ry| Shape::Ellipse { cx, cy, rx, ry };
    let seg = |x0, y0, x1, y1, r| Shape::Segment { x0, y0, x1, y1, r };
    // Reins: from Santa's hands to each reindeer's harness.
    let hands = (73.0, 9.5);
    for k in 0..4 {
        let bob = 0.8 * (2.0 * PI * (t / 1.6 + k as f64 * 0.23)).sin();
        let x = 6.0 + 15.5 * k as f64;
        v.push((seg(hands.0, hands.1, x + 9.0, 13.0 + bob, 0.28), Mat::Rein));
    }
    for k in 0..4 {
        let bob = 0.8 * (2.0 * PI * (t / 1.6 + k as f64 * 0.23)).sin();
        let x = 6.0 + 15.5 * k as f64; // body centre
        let y = 14.0 + bob;
        // Gallop: legs stretched (phase 0) or tucked (phase 1), alternating
        // between neighbours so the team never moves in lockstep.
        let ph = ((g + k as f64 * 0.5).fract() * 2.0).floor();
        let (fx, fy, bx, by) = if ph < 1.0 { (-5.5, 6.0, 5.5, 6.0) } else { (-1.5, 6.5, 1.5, 6.5) };
        let leg = 0.75;
        v.push((seg(x - 4.0, y + 1.5, x - 4.0 + fx, y + fy, leg), Mat::Fur));
        v.push((seg(x - 2.5, y + 1.8, x - 2.5 + fx * 0.8, y + fy, leg), Mat::Fur));
        v.push((seg(x + 4.0, y + 1.5, x + 4.0 + bx, y + by, leg), Mat::Fur));
        v.push((seg(x + 2.5, y + 1.8, x + 2.5 + bx * 0.8, y + by, leg), Mat::Fur));
        v.push((e(x, y, 6.5, 3.5), Mat::Fur)); // body
        v.push((e(x + 6.6, y - 1.4, 1.2, 1.0), Mat::Beard)); // white tail
        v.push((seg(x - 5.0, y - 1.0, x - 7.0, y - 5.0, 1.6), Mat::Fur)); // neck
        v.push((e(x - 8.6, y - 5.6, 2.9, 1.9), Mat::Fur)); // head
                                                           // Antlers: two branched beams.
        for (dx, h) in [(0.0, 1.0), (1.4, 0.85)] {
            let (ax, ay) = (x - 7.6 + dx, y - 6.6);
            v.push((seg(ax, ay, ax + 1.5, ay - 4.5 * h, 0.45), Mat::Antler));
            v.push((seg(ax + 0.9, ay - 2.6 * h, ax - 1.2, ay - 4.2 * h, 0.42), Mat::Antler));
            v.push((seg(ax + 1.3, ay - 3.8 * h, ax + 3.2, ay - 5.0 * h, 0.42), Mat::Antler));
        }
        // The lead reindeer's nose glows.
        let nose = if k == 0 { (Mat::Nose, 1.15) } else { (Mat::Fur, 0.7) };
        v.push((e(x - 11.0, y - 5.0, nose.1, nose.1 * 0.8), nose.0));
    }
    // Sleigh: runners, tub with a curled front, gold trim.
    v.push((seg(66.0, 25.0, 98.0, 25.0, 0.45), Mat::Runner));
    v.push((seg(66.0, 25.0, 63.5, 22.5, 0.45), Mat::Runner));
    v.push((seg(63.5, 22.5, 64.5, 20.5, 0.45), Mat::Runner));
    for sx in [72.0, 92.0] {
        v.push((seg(sx, 25.0, sx, 21.0, 0.45), Mat::Runner));
    }
    // Sack behind Santa.
    v.push((e(95.0, 9.0, 5.0, 6.5), Mat::Sack));
    v.push((seg(93.5, 3.0, 96.0, 1.8, 0.6), Mat::Rein));
    // Santa: red coat with a belt, white beard and fur, the hat's pompom.
    v.push((e(83.0, 9.0, 6.5, 7.5), Mat::Suit));
    v.push((seg(77.0, 13.0, 89.0, 13.0, 0.8), Mat::Belt));
    v.push((e(83.0, 13.0, 1.4, 1.0), Mat::Trim)); // buckle
    v.push((seg(79.0, 7.5, hands.0, hands.1, 1.4), Mat::Suit)); // arm
    v.push((e(hands.0, hands.1, 1.2, 1.1), Mat::Beard)); // glove cuff
    v.push((e(81.8, -0.2, 3.0, 2.7), Mat::Face));
    v.push((e(80.8, 3.4, 3.8, 3.2), Mat::Beard));
    v.push((Shape::Tri { a: (78.0, -1.8), b: (85.5, -1.8), c: (89.5, -8.0) }, Mat::Suit)); // hat
    v.push((seg(78.0, -1.8, 85.5, -1.8, 0.9), Mat::Beard)); // hat brim
    v.push((e(89.8, -8.2, 1.6, 1.4), Mat::Beard)); // pompom
                                                   // Tub, lower so Santa shows above it.
    v.push((Shape::Tri { a: (68.0, 16.0), b: (100.0, 16.0), c: (100.0, 23.0) }, Mat::Sleigh));
    v.push((Shape::Tri { a: (68.0, 16.0), b: (100.0, 23.0), c: (71.0, 23.0) }, Mat::Sleigh));
    v.push((e(67.0, 17.0, 2.6, 3.0), Mat::Sleigh)); // curled front
    v.push((e(99.5, 13.0, 2.2, 4.5), Mat::Sleigh)); // high back
    v.push((seg(68.5, 19.0, 99.5, 19.0, 0.6), Mat::Trim));
    v
}

/// Sprite extent in sprite units (x0, y0, x1, y1), including the sparkles.
const EXTENT: (f64, f64, f64, f64) = (-14.0, -11.0, 124.0, 27.0);

/// Draw Santa if a pass is under way. The sleigh is in front of everything.
pub fn draw(t: f64, seed: i64, l: &Layout, g: &mut Grid) -> u32 {
    let Some(p) = pass_at(t, seed) else { return 0 };
    let d = &l.design;
    let (dw, dh) = (d.x1 - d.x0, d.y1 - d.y0);
    let cw = l.cw as f64;
    // Comically large: about 220 design cells long (half the width).
    let scale = 1.6 * (dw / cw) / 426.0;
    let len_px = (EXTENT.2 - EXTENT.0) * scale * cw;
    let u = ((t - p.start) / PASS_SECS).clamp(0.0, 1.0);
    // Head enters from one side, tail leaves the other.
    let (xa, xb) = (d.x0 - len_px, d.x1 + len_px * 0.1);
    let x_left = if p.dir < 0.0 { xb + (xa - xb) * u } else { xa + (xb - xa) * u };
    let y_mid = d.y0 + dh * p.height + dh * 0.01 * (2.0 * PI * t / 47.0).sin();
    let gallop = (t / 1.2).fract();
    let shapes = team(gallop, t);
    let to_local = |px: f64, py: f64| -> (f64, f64) {
        let lx = (px - x_left) / (scale * cw) + EXTENT.0;
        let ly = (py - y_mid) / (scale * cw) + 9.0;
        // The art faces left; mirror it when riding right.
        if p.dir < 0.0 {
            (lx, ly)
        } else {
            (EXTENT.2 + EXTENT.0 - lx, ly)
        }
    };
    let (ox, oy) = (l.ox as f64, l.oy as f64);
    let c0 = (((x_left - ox) / cw).floor().max(0.0)) as u32;
    let c1 = ((((x_left + len_px) - ox) / cw).ceil().max(0.0) as u32).min(l.cols);
    let top = y_mid + (EXTENT.1 - 9.0) * scale * cw;
    let bot = y_mid + (EXTENT.3 - 9.0) * scale * cw;
    let r0 = (((top - oy) / l.ch as f64).floor().max(0.0)) as u32;
    let r1 = ((((bot - oy) / l.ch as f64).ceil()).max(0.0) as u32).min(l.rows);
    let mut drawn = 0;
    for row in r0..r1 {
        for col in c0..c1 {
            let mut counts: [(Mat, u32); 4] = [(Mat::Fur, 0); 4];
            let mut n = 0;
            let mut cover = 0u32;
            for sy in 0..5 {
                for sx in 0..3 {
                    let px = ox + (col as f64 + (sx as f64 + 0.5) / 3.0) * cw;
                    let py = oy + (row as f64 + (sy as f64 + 0.5) / 5.0) * l.ch as f64;
                    let (lx, ly) = to_local(px, py);
                    if let Some(&(_, m)) = shapes.iter().rev().find(|(s, _)| s.contains(lx, ly)) {
                        cover += 1;
                        match counts[..n].iter_mut().find(|c| c.0 == m) {
                            Some(c) => c.1 += 1,
                            None if n < 4 => {
                                counts[n] = (m, 1);
                                n += 1;
                            }
                            None => {}
                        }
                    }
                }
            }
            let i = (row * l.cols + col) as usize;
            if cover >= 3 {
                let (m, _) = *counts[..n].iter().max_by_key(|c| c.1).unwrap();
                let k = cover as f64 / 15.0;
                let dens = mat_density(m) * (0.45 + 0.55 * k);
                let gl = super::earth::glyph_for(dens, 0.07);
                if gl == b' ' {
                    continue;
                }
                let boost = if m == Mat::Nose { 255 } else { 0 };
                g.cells[i] = Cell { glyph: gl, rgb: quantize(mix(BG, mat_color(m), 0.35 + 0.65 * k)), boost };
                drawn += 1;
            } else {
                // Magic dust trailing behind the sleigh.
                let (lx, ly) = to_local(ox + (col as f64 + 0.5) * cw, oy + (row as f64 + 0.5) * l.ch as f64);
                if lx > 100.0 && lx < EXTENT.2 && ly > 4.0 && ly < 24.0 {
                    let h = crate::noise::hash_noise(col as i64, row as i64, seed + (t / 0.5).floor() as i64);
                    let fade = 1.0 - (lx - 100.0) / (EXTENT.2 - 100.0);
                    let wave = (ly - 14.0 - 4.0 * ((lx - 100.0) / 7.0).sin()).abs();
                    if h < 0.22 * fade && wave < 4.5 {
                        let gl = if h < 0.06 * fade { b'*' } else { b'+' };
                        g.cells[i] = Cell {
                            glyph: gl,
                            rgb: quantize(mix(BG, mat_color(Mat::Spark), 0.4 + 0.6 * fade)),
                            boost: (200.0 * fade) as u8,
                        };
                        drawn += 1;
                    }
                }
            }
        }
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: i64 = 20_261_111;

    fn day(y: i64, m: u32, d: u32) -> i64 {
        crate::flares::days_from_civil(y, m, d)
    }

    #[test]
    fn eight_days_twice_a_day_half_an_hour() {
        for y in [2026, 2027, 2031] {
            assert!(passes(day(y, 12, 17), SEED).is_empty());
            assert!(passes(day(y, 12, 26), SEED).is_empty());
            assert!(passes(day(y, 7, 4), SEED).is_empty());
            let mut n = 0;
            for d in 18..=25 {
                let dd = day(y, 12, d);
                let v = passes(dd, SEED);
                assert_eq!(v.len(), 2, "{y}-12-{d}");
                for p in &v {
                    assert!(p.start >= dd as f64 * 86_400.0 && p.start + PASS_SECS <= (dd + 1) as f64 * 86_400.0);
                    assert!(in_season(p.start) && in_season(p.start + PASS_SECS - 1.0));
                }
                assert!(v[0].start + PASS_SECS <= v[1].start, "passes overlap");
                n += v.len();
            }
            assert_eq!(n, 16);
        }
        // Exactly half an hour of sleigh per pass.
        let p = passes(day(2026, 12, 24), SEED)[0];
        assert!(pass_at(p.start - 1.0, SEED).is_none());
        assert_eq!(pass_at(p.start, SEED), Some(p));
        assert_eq!(pass_at(p.start + PASS_SECS - 1.0, SEED), Some(p));
        assert!(pass_at(p.start + PASS_SECS, SEED).is_none());
    }

    #[test]
    fn big_red_and_on_screen_mid_pass() {
        let Ok(font) = crate::font::resolve_font(None) else { return };
        let a = crate::font::Atlas::new(&font, crate::scene::layout::font_px_for(1920, 1080, 1.0)).unwrap();
        let l = Layout::new(1920, 1080, &a).unwrap();
        let p = passes(day(2026, 12, 20), SEED)[1];
        let mut g = Grid::new(l.cols, l.rows);
        let n = draw(p.start + PASS_SECS * 0.5, SEED, &l, &mut g);
        assert!(n > 400, "only {n} cells: not clearly visible");
        assert!(g.cells.iter().all(|c| crate::font::ALPHABET.contains(&c.glyph)));
        let red = g.cells.iter().filter(|c| c.rgb[0] > 150 && c.rgb[1] < 160 && c.rgb[2] < 190).count();
        assert!(red > 60, "{red} red cells");
        assert!(g.cells.iter().any(|c| c.boost == 255), "Rudolph's nose should glow");
        // Nothing outside the season.
        let mut g2 = Grid::new(l.cols, l.rows);
        assert_eq!(draw(crate::scene::DEFAULT_EPOCH, SEED, &l, &mut g2), 0);
    }
}
