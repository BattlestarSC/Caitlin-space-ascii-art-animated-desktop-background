//! Character grid -> pixels. The only drawing operations are a background
//! fill and per-glyph coverage blends (Pillow's `fill_mask_L` arithmetic),
//! so a full render is pixel-identical to generate.py's `ImageDraw.text` loop.
//!
//! Pixels are XRGB8888 (`0xXXRRGGBB`) where the X byte carries the HDR boost
//! of the glyph that last touched the pixel (ignored for SDR scan-out).

use crate::font::{blend_u8, glyph_index, Atlas};
use crate::grid::Grid;
use crate::palette::{Rgb, BG};
use crate::scene::layout::Layout;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl IRect {
    pub fn clip(self, w: i32, h: i32) -> Option<IRect> {
        let x0 = self.x.max(0);
        let y0 = self.y.max(0);
        let x1 = (self.x + self.w).min(w);
        let y1 = (self.y + self.h).min(h);
        (x1 > x0 && y1 > y0).then_some(IRect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
    }

    pub fn union(self, o: IRect) -> IRect {
        let x0 = self.x.min(o.x);
        let y0 = self.y.min(o.y);
        let x1 = (self.x + self.w).max(o.x + o.w);
        let y1 = (self.y + self.h).max(o.y + o.h);
        IRect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    }

    pub fn area(&self) -> i64 {
        self.w as i64 * self.h as i64
    }
}

pub struct Canvas<'a> {
    pub width: u32,
    pub height: u32,
    /// Row stride in pixels.
    pub stride: u32,
    pub px: &'a mut [u32],
}

#[inline(always)]
pub fn pack(c: Rgb, x: u8) -> u32 {
    (x as u32) << 24 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
}

#[inline(always)]
pub fn unpack(p: u32) -> (Rgb, u8) {
    ([(p >> 16) as u8, (p >> 8) as u8, p as u8], (p >> 24) as u8)
}

impl<'a> Canvas<'a> {
    fn fill(&mut self, r: IRect, c: Rgb) {
        let v = pack(c, 0);
        for y in r.y..r.y + r.h {
            let s = (y as u32 * self.stride + r.x as u32) as usize;
            self.px[s..s + r.w as usize].fill(v);
        }
    }

    /// Blend one glyph (cell at col,row) clipped to `clip`.
    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn glyph(&mut self, l: &Layout, a: &Atlas, col: u32, row: u32, glyph: u8, c: Rgb, boost: u8, clip: IRect) {
        let g = &a.glyphs[glyph_index(glyph)];
        if g.w == 0 || g.h == 0 {
            return;
        }
        let gx = (l.ox + col * l.cw) as i32 + g.dx;
        let gy = (l.oy + row * l.ch) as i32 + g.dy;
        let x0 = gx.max(clip.x);
        let y0 = gy.max(clip.y);
        let x1 = (gx + g.w as i32).min(clip.x + clip.w);
        let y1 = (gy + g.h as i32).min(clip.y + clip.h);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        for y in y0..y1 {
            let src = &g.cov[((y - gy) as usize) * g.w..];
            let row_off = (y as u32 * self.stride) as usize;
            for x in x0..x1 {
                let m = src[(x - gx) as usize];
                if m == 0 {
                    continue;
                }
                let d = &mut self.px[row_off + x as usize];
                let (o, ob) = unpack(*d);
                let n = [blend_u8(o[0], c[0], m), blend_u8(o[1], c[1], m), blend_u8(o[2], c[2], m)];
                // Boost follows the dominant contributor.
                let nb = if m >= 128 { boost } else { ob.max(((boost as u32 * m as u32) / 255) as u8) };
                *d = pack(n, nb);
            }
        }
    }
}

/// Full repaint.
pub fn render_full(grid: &Grid, l: &Layout, a: &Atlas, cv: &mut Canvas) {
    let all = IRect { x: 0, y: 0, w: cv.width as i32, h: cv.height as i32 };
    cv.fill(all, BG);
    for row in 0..grid.rows {
        for col in 0..grid.cols {
            let c = grid.get(col, row);
            if !c.is_empty() {
                cv.glyph(l, a, col, row, c.glyph, c.rgb, c.boost, all);
            }
        }
    }
}

/// Pixel rectangle a cell's glyph may touch (cell rect + font overhang).
pub fn cell_extent(l: &Layout, a: &Atlas, col: u32, row: u32) -> IRect {
    let [ol, ot, or, ob] = a.overhang;
    IRect {
        x: (l.ox + col * l.cw) as i32 - ol as i32,
        y: (l.oy + row * l.ch) as i32 - ot as i32,
        w: (l.cw + ol + or) as i32,
        h: (l.ch + ot + ob) as i32,
    }
}

/// Merge dirty cell indices into horizontal runs and return their pixel
/// extents (unclipped by neighbours, clipped to the canvas).
pub fn dirty_rects(l: &Layout, a: &Atlas, dirty: &[u32]) -> Vec<IRect> {
    let mut out: Vec<IRect> = Vec::new();
    let mut i = 0;
    while i < dirty.len() {
        let start = dirty[i];
        let row = start / l.cols;
        let mut end = start;
        while i + 1 < dirty.len() && dirty[i + 1] == end + 1 && dirty[i + 1] / l.cols == row {
            i += 1;
            end = dirty[i];
        }
        i += 1;
        let r0 = cell_extent(l, a, start % l.cols, row);
        let r1 = cell_extent(l, a, end % l.cols, row);
        if let Some(r) = r0.union(r1).clip(l.width as i32, l.height as i32) {
            out.push(r);
        }
    }
    out
}

/// Repaint `rects` exactly as a full render would have produced them: clear,
/// then blend every glyph that can touch the rect, in row-major order.
pub fn render_rects(grid: &Grid, l: &Layout, a: &Atlas, cv: &mut Canvas, rects: &[IRect]) {
    let [ol, ot, or, ob] = a.overhang;
    for &r in rects {
        cv.fill(r, BG);
        // Cells whose extent can intersect r.
        let x0 = r.x - or as i32 - l.ox as i32;
        let x1 = r.x + r.w + ol as i32 - l.ox as i32;
        let y0 = r.y - ob as i32 - l.oy as i32;
        let y1 = r.y + r.h + ot as i32 - l.oy as i32;
        let c0 = (x0.div_euclid(l.cw as i32)).max(0) as u32;
        let c1 = ((x1 - 1).div_euclid(l.cw as i32)).min(l.cols as i32 - 1);
        let r0 = (y0.div_euclid(l.ch as i32)).max(0) as u32;
        let r1 = ((y1 - 1).div_euclid(l.ch as i32)).min(l.rows as i32 - 1);
        if c1 < 0 || r1 < 0 {
            continue;
        }
        for row in r0..=r1 as u32 {
            for col in c0..=c1 as u32 {
                let c = grid.get(col, row);
                if !c.is_empty() {
                    cv.glyph(l, a, col, row, c.glyph, c.rgb, c.boost, r);
                }
            }
        }
    }
}

/// Collapse many small rects into fewer, larger ones when that is cheaper
/// for the compositor (bounding box per band of rows).
pub fn coalesce(mut rects: Vec<IRect>, max: usize) -> Vec<IRect> {
    if rects.len() <= max {
        return rects;
    }
    rects.sort_by_key(|r| (r.y, r.x));
    let band = rects.len().div_ceil(max);
    rects.chunks(band).map(|ch| ch.iter().copied().reduce(IRect::union).unwrap()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Cell;

    #[test]
    fn partial_equals_full() {
        let Ok(path) = crate::font::resolve_font(None) else { return };
        let a = Atlas::new(&path, 14).unwrap();
        let l = Layout::new(640, 360, &a).unwrap();
        let mut g = Grid::new(l.cols, l.rows);
        let glyphs = crate::font::ALPHABET;
        for (i, c) in g.cells.iter_mut().enumerate() {
            let k = crate::noise::mix64(i as u64);
            if k % 3 != 0 {
                *c = Cell {
                    glyph: glyphs[(k % 16) as usize],
                    rgb: [(k >> 8) as u8, (k >> 16) as u8, (k >> 24) as u8],
                    boost: (k >> 32) as u8,
                };
            }
        }
        let mut full = vec![0u32; 640 * 360];
        render_full(&g, &l, &a, &mut Canvas { width: 640, height: 360, stride: 640, px: &mut full });

        // Start from a different grid, then patch the differences.
        let mut g0 = g.clone();
        for (i, c) in g0.cells.iter_mut().enumerate() {
            if i % 7 == 0 {
                *c = Cell::new(b'@', [1, 2, 3]);
            }
        }
        let mut part = vec![0u32; 640 * 360];
        render_full(&g0, &l, &a, &mut Canvas { width: 640, height: 360, stride: 640, px: &mut part });
        let dirty = g.diff(&g0, false);
        let rects = dirty_rects(&l, &a, &dirty);
        render_rects(&g, &l, &a, &mut Canvas { width: 640, height: 360, stride: 640, px: &mut part }, &rects);
        assert!(full == part, "partial repaint differs from full repaint");
    }
}
