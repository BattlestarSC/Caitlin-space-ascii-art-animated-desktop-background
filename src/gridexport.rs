//! Grid export for desktop-side renderers (the Plasma wallpaper plugin):
//! instead of pixels, publish the tiny character grid plus a glyph atlas and
//! let the desktop's own GPU scene graph expand it to full resolution.
//!
//! Files in `$XDG_RUNTIME_DIR/animated-space-background/grid/` (all opaque RGB PNGs,
//! because Qt premultiplies alpha):
//!
//! - `atlas-WxH.png`: row 0 holds metadata (one 24-bit value per pixel:
//!   cw, ch, overhang-left, overhang-top, origin-x, origin-y, cols, rows,
//!   tile-w, tile-h, width, height); rows 1.. hold 16 glyph coverage tiles
//!   side by side in the red channel (green/blue duplicated).
//! - `grid-WxH-SEQ.png`: 2*cols x rows; pixel (2c, r) = cell colour,
//!   pixel (2c+1, r) = (glyph index * 16, HDR boost, 0).
//!   A new SEQ is written only when the grid changes; old ones are removed
//!   so a directory watcher sees exactly one fresh file per change.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::export::write_atomic;
use crate::font::{glyph_index, Atlas, ALPHABET};
use crate::grid::Grid;
use crate::scene::layout::Layout;

pub fn grid_dir() -> Result<PathBuf, String> {
    let d = crate::config::runtime_dir()?.join("grid");
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    Ok(d)
}

fn encode_rgb(w: u32, h: u32, rgb: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Default);
        let mut wr = enc.write_header().expect("png header");
        wr.write_image_data(rgb).expect("png data");
    }
    out
}

fn atlas_rgb(l: &Layout, a: &Atlas) -> (u32, u32, Vec<u8>) {
    let [ol, ot, or, ob] = a.overhang;
    let tw = l.cw + ol + or;
    let th = l.ch + ot + ob;
    let n = ALPHABET.len() as u32;
    let w = (n * tw).max(12);
    let h = th + 1;
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    let meta = [l.cw, l.ch, ol, ot, l.ox, l.oy, l.cols, l.rows, tw, th, l.width, l.height];
    for (i, v) in meta.iter().enumerate() {
        let p = i * 3;
        rgb[p] = (v >> 16) as u8;
        rgb[p + 1] = (v >> 8) as u8;
        rgb[p + 2] = *v as u8;
    }
    for (gi, g) in a.glyphs.iter().enumerate() {
        for y in 0..g.h {
            for x in 0..g.w {
                let tx = g.dx + ol as i32 + x as i32;
                let ty = g.dy + ot as i32 + y as i32;
                if tx < 0 || ty < 0 || tx >= tw as i32 || ty >= th as i32 {
                    continue;
                }
                let px = gi as u32 * tw + tx as u32;
                let py = 1 + ty as u32;
                let o = ((py * w + px) * 3) as usize;
                let c = g.cov[y * g.w + x];
                rgb[o..o + 3].copy_from_slice(&[c, c, c]);
            }
        }
    }
    (w, h, rgb)
}

pub fn grid_png(g: &Grid) -> Vec<u8> {
    let w = g.cols * 2;
    let mut rgb = Vec::with_capacity((w * g.rows * 3) as usize);
    for c in &g.cells {
        rgb.extend_from_slice(&c.rgb);
        rgb.extend_from_slice(&[(glyph_index(c.glyph) as u8) << 4, c.boost, 0]);
    }
    encode_rgb(w, g.rows, &rgb)
}

/// Per-size publication state.
#[derive(Default)]
pub struct Publisher {
    /// Sequence number of the last grid written; `None` until the
    /// directory has been scanned.
    seq: Option<u64>,
    last: HashMap<(u32, u32), Grid>,
    /// The atlas pixels last written for each size.
    atlases: HashMap<(u32, u32), Vec<u8>>,
}

/// `grid-WxH-SEQ.png` -> SEQ.
fn grid_seq(name: &str) -> Option<u64> {
    let rest = name.strip_prefix("grid-")?.strip_suffix(".png")?;
    rest.rsplit_once('-')?.1.parse().ok()
}

impl Publisher {
    pub fn publish(&mut self, l: &Layout, a: &Atlas, g: &Grid) -> Result<bool, String> {
        let key = (l.width, l.height);
        let dir = grid_dir()?;
        // A restarted daemon continues after the grids an earlier process
        // left behind: the plugin shows the highest name, and the cleanup
        // below keeps the highest two, so restarting from 1 would show a
        // frozen old frame and delete every new one.
        if self.seq.is_none() {
            let max = std::fs::read_dir(&dir)
                .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str().and_then(grid_seq)).max().unwrap_or(0))
                .unwrap_or(0);
            self.seq = Some(max);
        }
        // The atlas changes with the font or font_scale (config reload); the
        // plugin reloads it when its modification time changes.
        // Comparing the raw pixels (tens of KB) is cheap; PNG encoding
        // happens only when they change.
        let (aw, ah, rgb) = atlas_rgb(l, a);
        if self.atlases.get(&key) != Some(&rgb) {
            let p = dir.join(format!("atlas-{}x{}.png", l.width, l.height));
            write_atomic(&p, &encode_rgb(aw, ah, &rgb)).map_err(|e| format!("{}: {e}", p.display()))?;
            self.atlases.insert(key, rgb);
            self.last.remove(&key);
        }
        if self.last.get(&key) == Some(g) {
            return Ok(false);
        }
        let seq = self.seq.unwrap_or(0) + 1;
        self.seq = Some(seq);
        let name = format!("grid-{}x{}-{:012}.png", l.width, l.height, seq);
        let p = dir.join(&name);
        write_atomic(&p, &grid_png(g)).map_err(|e| format!("{}: {e}", p.display()))?;
        // Keep the newest two per size (a reader may still be loading the previous one).
        let prefix = format!("grid-{}x{}-", l.width, l.height);
        if let Ok(rd) = std::fs::read_dir(&dir) {
            let mut mine: Vec<String> = rd
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| n.starts_with(&prefix) && n.ends_with(".png"))
                .collect();
            mine.sort();
            let excess = mine.len().saturating_sub(2);
            for n in &mine[..excess] {
                let _ = std::fs::remove_file(dir.join(n));
            }
        }
        self.last.insert(key, g.clone());
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_names_parse() {
        assert_eq!(grid_seq("grid-3840x2160-000000005000.png"), Some(5000));
        assert_eq!(grid_seq("atlas-3840x2160.png"), None);
        assert_eq!(grid_seq("grid-3840x2160-x.png"), None);
    }
}
