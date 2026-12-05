//! Output geometry: pixel size -> font size, character grid, and where the
//! Earth, Moon and the reserved lock-screen controls column sit.
//!
//! The composition is defined inside a 16:9 "design box" (the original
//! artwork's frame), fitted to the output's shorter axis and centred. For a
//! 3840x2160 output this reproduces generate.py's numbers exactly; other
//! aspect ratios get the same composition with extra sky around it.

use crate::font::Atlas;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub cw: u32,
    pub ch: u32,
    pub cols: u32,
    pub rows: u32,
    pub ox: u32,
    pub oy: u32,
    /// Earth centre and radius in pixels.
    pub ex: f64,
    pub ey: f64,
    pub er: f64,
    /// The original (static) Moon placement in pixels.
    pub mx: f64,
    pub my: f64,
    pub mr: f64,
    /// Region kept clear for the lock-screen clock/date/password column.
    pub reserved: Rect,
    /// Design box (x, y, w, h) in pixels.
    pub design: Rect,
}

/// Reference font size of the original artwork: 14 px on a 2160 px tall frame.
pub const REFERENCE_FONT_PX: f64 = 14.0;
pub const REFERENCE_HEIGHT: f64 = 2160.0;

/// Height of the 16:9 design box for an output.
pub fn design_height(width: u32, height: u32) -> f64 {
    (height as f64).min(width as f64 * 9.0 / 16.0)
}

/// Font size that keeps the character grid density of the original
/// (~426x127 cells in the design box) at any resolution. `scale` multiplies
/// the glyph size (bigger glyphs => coarser grid).
pub fn font_px_for(width: u32, height: u32, scale: f64) -> u32 {
    let px = REFERENCE_FONT_PX * design_height(width, height) / REFERENCE_HEIGHT * scale;
    (px.round() as i64).clamp(8, 400) as u32
}

impl Layout {
    pub fn new(width: u32, height: u32, atlas: &Atlas) -> Result<Layout, String> {
        let (cw, ch) = (atlas.cw, atlas.ch);
        if cw == 0 || ch == 0 {
            return Err("font produced an empty cell".into());
        }
        let cols = width / cw;
        let rows = height / ch;
        if cols < 20 || rows < 10 {
            return Err(format!("{width}x{height} is too small for {}px glyphs ({cols}x{rows} cells)", atlas.px));
        }
        let ox = (width - cols * cw) / 2;
        let oy = (height - rows * ch) / 2;
        let (w, h) = (width as f64, height as f64);
        let dh = design_height(width, height);
        let dw = dh * 16.0 / 9.0;
        let dx = (w - dw) / 2.0;
        let dy = (h - dh) / 2.0;
        let er = dh * 0.365;
        let ex = dx + dw * 0.275;
        let ey = dy + dh * 0.560;
        let mr = er * 0.273;
        let mx = dx + dw * 0.800;
        let my = dy + dh * 0.210;
        Ok(Layout {
            width,
            height,
            cw,
            ch,
            cols,
            rows,
            ox,
            oy,
            ex,
            ey,
            er,
            mx,
            my,
            mr,
            reserved: Rect { x0: w * 0.58, y0: h * 0.33, x1: w * 0.84, y1: h * 0.72 },
            design: Rect { x0: dx, y0: dy, x1: dx + dw, y1: dy + dh },
        })
    }

    /// A layout for an existing character grid (e.g. a terminal) using a
    /// virtual cell size; there is no pixel output.
    pub fn virtual_grid(cols: u32, rows: u32, cw: u32, ch: u32) -> Layout {
        let (width, height) = (cols * cw, rows * ch);
        let (w, h) = (width as f64, height as f64);
        let dh = design_height(width, height);
        let dw = dh * 16.0 / 9.0;
        let (dx, dy) = ((w - dw) / 2.0, (h - dh) / 2.0);
        let er = dh * 0.365;
        Layout {
            width,
            height,
            cw,
            ch,
            cols,
            rows,
            ox: 0,
            oy: 0,
            ex: dx + dw * 0.275,
            ey: dy + dh * 0.560,
            er,
            mx: dx + dw * 0.800,
            my: dy + dh * 0.210,
            mr: er * 0.273,
            reserved: Rect { x0: w * 0.58, y0: h * 0.33, x1: w * 0.84, y1: h * 0.72 },
            design: Rect { x0: dx, y0: dy, x1: dx + dw, y1: dy + dh },
        }
    }

    /// Pixel centre of a cell.
    #[inline]
    pub fn cell_center(&self, col: u32, row: u32) -> (f64, f64) {
        (self.ox as f64 + (col as f64 + 0.5) * self.cw as f64, self.oy as f64 + (row as f64 + 0.5) * self.ch as f64)
    }

    /// Key identifying layouts that produce identical grids.
    pub fn key(&self) -> (u32, u32, u32, u32) {
        (self.width, self.height, self.cw, self.ch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_scaling() {
        assert_eq!(font_px_for(3840, 2160, 1.0), 14);
        assert_eq!(font_px_for(7680, 4320, 1.0), 28);
        assert_eq!(font_px_for(15360, 8640, 1.0), 56);
        assert_eq!(font_px_for(1920, 1080, 1.0), 8);
        // Ultrawide: limited by height. Portrait: limited by width.
        assert_eq!(font_px_for(5120, 1440, 1.0), 9);
        assert_eq!(font_px_for(2160, 3840, 1.0), 8);
    }
}
