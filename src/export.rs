//! Output writers: PNG plus the text formats of generate.py
//! (`.txt`, `.ansi`, `.html`, `.json` "quasar-ascii-grid-v1").

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

use crate::font::Atlas;
use crate::grid::Grid;
use crate::palette::{to_hex, Rgb, BG, NAMED};
use crate::raster::unpack;
use crate::scene::layout::Layout;
use crate::scene::{Counts, SceneParams, SUN0};

/// Write `bytes` to `path` atomically (temp file in the same directory +
/// rename), so readers such as hyprlock never see a partial file.
///
/// The temp file gets an unpredictable name and is created with
/// O_CREAT|O_EXCL|O_NOFOLLOW, so a symlink planted in a shared directory
/// (e.g. `frame --out /tmp/...`) can never redirect the write. `rename`
/// replaces a symlink at `path` itself rather than following it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let seed =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0)
            ^ ((std::process::id() as u64) << 32);
    let mut last_err = None;
    for attempt in 0..8u64 {
        let tag = crate::noise::mix64(seed.wrapping_add(attempt));
        let tmp = dir.join(format!(".{name}.{tag:016x}.tmp"));
        let opened = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(&tmp);
        match opened {
            Ok(mut f) => {
                let written = f.write_all(bytes).and_then(|_| f.sync_data());
                drop(f);
                if let Err(e) = written.and_then(|_| std::fs::rename(&tmp, path)) {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e);
                }
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last_err = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("could not create a temporary file")))
}

pub fn encode_png(width: u32, height: u32, px: &[u32], stride: u32, fast: bool) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, width, height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(if fast { png::Compression::Fast } else { png::Compression::Default });
        if fast {
            enc.set_filter(png::FilterType::Sub);
        }
        enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut w = enc.write_header().expect("png header");
        let mut data = Vec::with_capacity((width * height * 3) as usize);
        for y in 0..height {
            let row = &px[(y * stride) as usize..(y * stride + width) as usize];
            for &p in row {
                let (c, _) = unpack(p);
                data.extend_from_slice(&c);
            }
        }
        w.write_image_data(&data).expect("png data");
    }
    out
}

/// Palette (first-appearance order, background first) and per-cell indices.
pub fn palette_indices(grid: &Grid) -> (Vec<Rgb>, Vec<u32>) {
    let mut palette = vec![BG];
    let mut map = std::collections::HashMap::new();
    map.insert(BG, 0u32);
    let mut idx = Vec::with_capacity(grid.cells.len());
    for c in &grid.cells {
        let i = *map.entry(c.rgb).or_insert_with(|| {
            palette.push(c.rgb);
            (palette.len() - 1) as u32
        });
        idx.push(i);
    }
    (palette, idx)
}

pub fn text(grid: &Grid) -> String {
    let mut s = String::new();
    for r in 0..grid.rows {
        s.push_str(&grid.row_text(r));
        s.push('\n');
    }
    s
}

pub fn ansi(grid: &Grid) -> String {
    let esc = |c: Rgb, bg: bool| format!("\x1b[{};2;{};{};{}m", if bg { 48 } else { 38 }, c[0], c[1], c[2]);
    let mut s = String::new();
    let bg = esc(BG, true);
    for r in 0..grid.rows {
        s.push_str(&bg);
        let mut prev: Option<Rgb> = None;
        for col in 0..grid.cols {
            let c = grid.get(col, r);
            if !c.is_empty() && prev != Some(c.rgb) {
                s.push_str(&esc(c.rgb, false));
                prev = Some(c.rgb);
            }
            s.push(c.glyph as char);
        }
        s.push_str("\x1b[0m\n");
    }
    s
}

fn html_escape(c: u8) -> String {
    match c {
        b'&' => "&amp;".into(),
        b'<' => "&lt;".into(),
        b'>' => "&gt;".into(),
        b'"' => "&quot;".into(),
        b'\'' => "&#x27;".into(),
        _ => (c as char).to_string(),
    }
}

pub fn html(grid: &Grid, l: &Layout, a: &Atlas) -> String {
    let mut body = String::new();
    for r in 0..grid.rows {
        body.push_str("<div class=\"row\">");
        let mut blanks = 0;
        for col in 0..grid.cols {
            let c = grid.get(col, r);
            if c.is_empty() {
                blanks += 1;
                continue;
            }
            if blanks > 0 {
                let _ = write!(body, "<span style=\"width:{}px\"></span>", blanks * l.cw);
                blanks = 0;
            }
            let _ = write!(body, "<span style=\"color:{}\">{}</span>", to_hex(c.rgb), html_escape(c.glyph));
        }
        if blanks > 0 {
            let _ = write!(body, "<span style=\"width:{}px\"></span>", blanks * l.cw);
        }
        body.push_str("</div>");
    }
    let weight = if a.style.to_lowercase().contains("bold") { 700 } else { 400 };
    format!(
        "<!doctype html>\n<html lang=\"en\"><meta charset=\"utf-8\"><title>Quasar ASCII Earth and Moon</title>\n<style>\n\
html,body {{ margin:0;background:{bg}; }}\n\
.canvas {{ width:{w}px;height:{h}px;overflow:hidden; }}\n\
.grid {{ padding:{oy}px 0 0 {ox}px; }}\n\
.row {{ height:{ch}px;line-height:{ch}px;white-space:nowrap;\n\
font:{weight} {fs}px/{ch}px \"DejaVu Sans Mono\",monospace;font-variant-ligatures:none; }}\n\
.row span {{ display:inline-block;width:{cw}px;height:{ch}px;text-align:center;vertical-align:top; }}\n\
</style><div class=\"canvas\"><div class=\"grid\">{body}</div></div></html>",
        bg = to_hex(BG),
        w = l.width,
        h = l.height,
        oy = l.oy,
        ox = l.ox,
        ch = l.ch,
        cw = l.cw,
        fs = a.px,
    )
}

/// Python `repr(float)`-compatible formatting for the JSON export.
pub fn py_float(v: f64) -> String {
    let s = format!("{v}");
    if s.contains('.') || s.contains('e') || s.contains("inf") || s.contains("NaN") {
        s
    } else {
        format!("{s}.0")
    }
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

#[allow(clippy::too_many_arguments)]
pub fn json(
    grid: &Grid,
    l: &Layout,
    a: &Atlas,
    p: &SceneParams,
    counts: &Counts,
    mode: &str,
    t: Option<f64>,
) -> String {
    let (palette, idx) = palette_indices(grid);
    let sun = crate::scene::earth::unit(SUN0);
    let font_sha = std::fs::read(&a.font_path).map(|b| crate::sha256::hex_digest(&b)).unwrap_or_default();
    let mut s = String::with_capacity(grid.cells.len() * 4);
    s.push('{');
    let _ = write!(
        s,
        "\"format\":\"quasar-ascii-grid-v1\",\"width\":{},\"height\":{},\"background\":{},\"cell_width\":{},\"cell_height\":{},\
\"origin_x\":{},\"origin_y\":{},\"columns\":{},\"row_count\":{},\"font_size\":{},\"font_name\":[{},{}],\"font_weight\":{},\
\"font_sha256\":{},\"renderer\":{},\"mode\":{},",
        l.width,
        l.height,
        json_str(&to_hex(BG)),
        l.cw,
        l.ch,
        l.ox,
        l.oy,
        l.cols,
        l.rows,
        a.px,
        json_str(&a.family),
        json_str(&a.style),
        if a.style.to_lowercase().contains("bold") { 700 } else { 400 },
        json_str(&font_sha),
        json_str(concat!("animated-space-background ", env!("CARGO_PKG_VERSION"))),
        json_str(mode),
    );
    if let Some(t) = t {
        let _ = write!(s, "\"time_unix\":{},", py_float(t));
    }
    let _ = write!(
        s,
        "\"seed\":{},\"earth_longitude\":{},\"earth_latitude\":{},\"sun_camera_direction\":[{},{},{}],\"cloud_amount\":{},\
\"earth_center\":[{},{}],\"earth_radius\":{},\"moon_center\":[{},{}],\"moon_radius\":{},\
\"controls_column\":\"70% of monitor width; see hyprlock.conf\",\"quasar_palette\":{{",
        p.seed,
        py_float(p.longitude),
        py_float(p.latitude),
        py_float(sun[0]),
        py_float(sun[1]),
        py_float(sun[2]),
        py_float(p.cloud_amount),
        py_float(l.ex),
        py_float(l.ey),
        py_float(l.er),
        py_float(l.mx),
        py_float(l.my),
        py_float(l.mr),
    );
    for (i, (k, v)) in NAMED.iter().enumerate() {
        let _ = write!(s, "{}{}:{}", if i > 0 { "," } else { "" }, json_str(k), json_str(&to_hex(*v)));
    }
    let _ = write!(
        s,
        "}},\"counts\":{{\"earth\":{},\"moon\":{},\"atmosphere\":{},\"stars\":{}",
        counts.earth, counts.moon, counts.atmosphere, counts.stars
    );
    if mode != "static" {
        let _ = write!(s, ",\"milky_way\":{}", counts.milky_way);
    }
    s.push_str("},\"palette\":[");
    for (i, c) in palette.iter().enumerate() {
        let _ = write!(s, "{}{}", if i > 0 { "," } else { "" }, json_str(&to_hex(*c)));
    }
    s.push_str("],\"rows\":[");
    for r in 0..grid.rows {
        let _ = write!(s, "{}{}", if r > 0 { "," } else { "" }, json_str(&grid.row_text(r)));
    }
    s.push_str("],\"colors\":[");
    for r in 0..grid.rows as usize {
        s.push_str(if r > 0 { ",[" } else { "[" });
        let row = &idx[r * grid.cols as usize..(r + 1) * grid.cols as usize];
        for (i, v) in row.iter().enumerate() {
            let _ = write!(s, "{}{}", if i > 0 { "," } else { "" }, v);
        }
        s.push(']');
    }
    s.push_str("]}\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_never_follows_planted_symlinks() {
        let d = std::env::temp_dir().join(format!("qe-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let victim = d.join("victim");
        std::fs::write(&victim, b"keep").unwrap();
        // A symlink at the destination is replaced, not written through.
        let dest = d.join("frame.png");
        std::os::unix::fs::symlink(&victim, &dest).unwrap();
        write_atomic(&dest, b"new").unwrap();
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep");
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
        assert!(!std::fs::symlink_metadata(&dest).unwrap().file_type().is_symlink());
        // No temp files left behind.
        let leftovers = std::fs::read_dir(&d)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".tmp"));
        assert_eq!(leftovers.count(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
