//! The character grid: the complete description of a frame.

use crate::palette::{Rgb, BG};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    /// Printable ASCII glyph (b' ' for empty).
    pub glyph: u8,
    pub rgb: Rgb,
    /// HDR highlight strength, 0 = plain SDR palette colour. Ignored by SDR
    /// outputs, so SDR frames are identical with or without HDR enabled.
    pub boost: u8,
}

impl Cell {
    pub const EMPTY: Cell = Cell { glyph: b' ', rgb: BG, boost: 0 };

    #[inline]
    pub fn new(glyph: u8, rgb: Rgb) -> Cell {
        Cell { glyph, rgb, boost: 0 }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.glyph == b' '
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub cols: u32,
    pub rows: u32,
    pub cells: Vec<Cell>,
}

impl Grid {
    pub fn new(cols: u32, rows: u32) -> Grid {
        Grid { cols, rows, cells: vec![Cell::EMPTY; (cols * rows) as usize] }
    }

    #[inline]
    pub fn get(&self, col: u32, row: u32) -> Cell {
        self.cells[(row * self.cols + col) as usize]
    }

    #[inline]
    pub fn set(&mut self, col: u32, row: u32, c: Cell) {
        self.cells[(row * self.cols + col) as usize] = c;
    }

    pub fn row_text(&self, row: u32) -> String {
        let s = (row * self.cols) as usize;
        self.cells[s..s + self.cols as usize].iter().map(|c| c.glyph as char).collect()
    }

    pub fn glyph_count(&self) -> usize {
        self.cells.iter().filter(|c| !c.is_empty()).count()
    }

    /// Indices of cells that differ from `prev` (or all cells if shapes differ).
    pub fn diff(&self, prev: &Grid, ignore_boost: bool) -> Vec<u32> {
        if prev.cols != self.cols || prev.rows != self.rows {
            return (0..self.cells.len() as u32).collect();
        }
        let mut out = Vec::new();
        for (i, (a, b)) in self.cells.iter().zip(&prev.cells).enumerate() {
            let changed = if ignore_boost { a.glyph != b.glyph || a.rgb != b.rgb } else { a != b };
            if changed {
                out.push(i as u32);
            }
        }
        out
    }
}
