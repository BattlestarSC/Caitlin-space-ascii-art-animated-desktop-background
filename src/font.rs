//! Glyph atlas built with FreeType, reproducing Pillow 13's text placement for
//! `ImageDraw.text((x, y), glyph, anchor="la")` with the raqm layout engine:
//! hinted FT_LOAD_DEFAULT rendering, unhinted (linearly scaled) advances,
//! integer-pixel pen placement and the `PIXEL()` rounding macro.

use std::path::{Path, PathBuf};

use freetype::face::LoadFlag;
use freetype::ffi::FT_GLYPH_BBOX_PIXELS;

/// Every glyph the scene can emit. Index 0 is the space.
/// generate.py ALPHABET plus nothing else: stars use '.', '+', '*' and the
/// Milky Way uses ' .,:' which are all in ALPHABET.
pub const ALPHABET: &[u8; 16] = b" .,:;-~=+*oxX%#@";

#[inline]
pub fn glyph_index(c: u8) -> usize {
    ALPHABET.iter().position(|&a| a == c).unwrap_or(0)
}

/// Coverage mask for one glyph, positioned relative to its cell's top-left.
#[derive(Clone, Debug, Default)]
pub struct Glyph {
    pub dx: i32,
    pub dy: i32,
    pub w: usize,
    pub h: usize,
    pub cov: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Atlas {
    pub font_path: PathBuf,
    pub family: String,
    pub style: String,
    pub px: u32,
    /// Cell width = ceil(advance of 'M').
    pub cw: u32,
    /// Cell height = ascender + descender (Pillow `getmetrics()` sum).
    pub ch: u32,
    pub advance: f64,
    pub glyphs: Vec<Glyph>,
    /// Maximum glyph overhang outside its own cell, in pixels (left, top, right, bottom).
    pub overhang: [u32; 4],
}

#[inline]
fn pixel(x: i64) -> i64 {
    // #define PIXEL(x) ((((x) + 32) & -64) >> 6)
    ((x + 32) & -64) >> 6
}

/// Candidate locations of DejaVu Sans Mono Bold across EL, Debian/Ubuntu and
/// other distributions, matching generate.py's search order first.
pub const FONT_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
    "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono-Bold.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf",
    "/usr/share/fonts/truetype/DejaVuSansMono-Bold.ttf",
];

pub fn resolve_font(requested: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = requested {
        let p = expand_tilde(p);
        if p.is_file() {
            return Ok(p);
        }
        return Err(format!("font file does not exist: {}", p.display()));
    }
    for c in FONT_CANDIDATES {
        let p = Path::new(c);
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
    }
    // Last resort: fc-match, no shell involved.
    if let Ok(out) =
        std::process::Command::new("fc-match").args(["DejaVu Sans Mono:style=Bold", "--format=%{file}"]).output()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let p = PathBuf::from(&s);
        if !s.is_empty() && p.is_file() && s.contains("DejaVuSansMono") {
            return Ok(p);
        }
    }
    Err("DejaVu Sans Mono Bold not found; install the DejaVu fonts package \
         or set `font = \"/path/to/monospace.ttf\"` in the config"
        .into())
}

pub fn expand_tilde(p: &Path) -> PathBuf {
    if let Ok(rest) = p.strip_prefix("~") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    p.to_path_buf()
}

impl Atlas {
    pub fn new(font_path: &Path, px: u32) -> Result<Atlas, String> {
        let lib = freetype::Library::init().map_err(|e| format!("FreeType init: {e}"))?;
        let face = lib.new_face(font_path, 0).map_err(|e| format!("cannot load font {}: {e}", font_path.display()))?;
        face.set_pixel_sizes(0, px).map_err(|e| format!("cannot size font: {e}"))?;
        let metrics = face.size_metrics().ok_or("font has no size metrics")?;
        let ascender = pixel(metrics.ascender);
        let descender = -pixel(metrics.descender);
        let upem = face.em_size() as f64;

        // Linear advance in 26.6 as HarfBuzz computes it via FreeType's x_scale.
        let advance_of = |c: char| -> Result<i64, String> {
            face.load_char(c as usize, LoadFlag::NO_SCALE).map_err(|e| format!("glyph {c:?}: {e}"))?;
            let units = face.glyph().metrics().horiAdvance as f64;
            Ok((units * px as f64 * 64.0 / upem).round() as i64)
        };
        let widths: Vec<i64> = "MiW.0@ ".chars().map(advance_of).collect::<Result<_, _>>()?;
        let (mn, mx) = (widths.iter().min().unwrap(), widths.iter().max().unwrap());
        if (mx - mn) as f64 / 64.0 > 0.05 {
            return Err(format!("{} is not monospaced", font_path.display()));
        }
        let adv26 = widths[0];
        let advance = adv26 as f64 / 64.0;
        let cw = advance.ceil() as u32;
        let ch = (ascender + descender) as u32;
        let inset = (cw as f64 - advance) / 2.0;
        let inset_int = inset.floor();
        let frac = inset - inset_int;

        let mut glyphs = Vec::with_capacity(ALPHABET.len());
        let mut over = [0i32; 4];
        for &c in ALPHABET.iter() {
            // Bounding box pass (bounding_box_and_anchors).
            face.load_char(c as usize, LoadFlag::DEFAULT).map_err(|e| format!("glyph {:?}: {e}", c as char))?;
            let g = face.glyph().get_glyph().map_err(|e| format!("get_glyph: {e}"))?;
            let bb = g.get_cbox(FT_GLYPH_BBOX_PIXELS);
            let x_min_bb = bb.xMin.min(0);
            let y_max_bb = bb.yMax.max(0);
            let x_offset = x_min_bb; // anchor 'l': x_anchor = 0
            let y_offset = ascender - y_max_bb; // anchor 'a': y_anchor = PIXEL(ascender)

            // Render pass (font_render).
            face.load_char(c as usize, LoadFlag::DEFAULT | LoadFlag::RENDER)
                .map_err(|e| format!("render {:?}: {e}", c as char))?;
            let slot = face.glyph();
            let bmp = slot.bitmap();
            let bl = slot.bitmap_left() as i64;
            let bt = slot.bitmap_top() as i64;
            let x_min_r = bl.min(0);
            let y_max_r = bt.max(0);
            let pen_x = ((-x_min_r as f64 + frac) * 64.0).round() as i64;
            let pen_y = ((-y_max_r as f64) * 64.0).round() as i64;
            let px_ = pixel(pen_x);
            let py_ = pixel(pen_y);
            let xx = px_ + bl;
            let yy = -(py_ + bt);
            let dx = inset_int as i64 + x_offset + xx;
            let dy = y_offset + yy;

            let (w, h) = (bmp.width() as usize, bmp.rows() as usize);
            let pitch = bmp.pitch().unsigned_abs() as usize;
            let buf = bmp.buffer();
            let mut cov = vec![0u8; w * h];
            if w > 0 && h > 0 {
                match bmp.pixel_mode().map_err(|e| format!("pixel mode: {e}"))? {
                    freetype::bitmap::PixelMode::Gray => {
                        for y in 0..h {
                            cov[y * w..(y + 1) * w].copy_from_slice(&buf[y * pitch..y * pitch + w]);
                        }
                    }
                    freetype::bitmap::PixelMode::Mono => {
                        for y in 0..h {
                            for x in 0..w {
                                let bit = buf[y * pitch + x / 8] & (0x80 >> (x % 8));
                                cov[y * w + x] = if bit != 0 { 255 } else { 0 };
                            }
                        }
                    }
                    m => return Err(format!("unsupported glyph bitmap mode {m:?}")),
                }
            }
            let (dx, dy) = (dx as i32, dy as i32);
            if w > 0 && h > 0 {
                over[0] = over[0].max(-dx);
                over[1] = over[1].max(-dy);
                over[2] = over[2].max(dx + w as i32 - cw as i32);
                over[3] = over[3].max(dy + h as i32 - ch as i32);
            }
            glyphs.push(Glyph { dx, dy, w, h, cov });
        }
        let family = face.family_name().unwrap_or_default();
        let style = face.style_name().unwrap_or_default();
        Ok(Atlas {
            font_path: font_path.to_path_buf(),
            family,
            style,
            px,
            cw,
            ch,
            advance,
            glyphs,
            overhang: over.map(|v| v.max(0) as u32),
        })
    }
}

/// Pillow `fill_mask_L` blend: DIV255(dst * (255 - a) + ink * a).
#[inline(always)]
pub fn blend_u8(dst: u8, ink: u8, a: u8) -> u8 {
    let v = dst as u32 * (255 - a as u32) + ink as u32 * a as u32;
    let t = v + 128;
    (((t >> 8) + t) >> 8) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_matches_pillow_endpoints() {
        assert_eq!(blend_u8(15, 200, 0), 15);
        assert_eq!(blend_u8(15, 200, 255), 200);
        // (15*127 + 200*128 + 128) / 255 rounded per DIV255
        assert_eq!(blend_u8(15, 200, 128), 108);
    }

    #[test]
    fn dejavu_metrics_match_pillow() {
        let Ok(path) = resolve_font(None) else {
            eprintln!("skipping: DejaVu Sans Mono Bold not installed");
            return;
        };
        let a = Atlas::new(&path, 14).unwrap();
        assert_eq!((a.cw, a.ch), (9, 17));
        assert_eq!(a.advance, 8.421875);
        let a = Atlas::new(&path, 28).unwrap();
        assert_eq!(a.advance, 16.859375);
    }
}
