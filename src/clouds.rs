//! Real cloud cover for `mode = "real"`.
//!
//! `animated-space-background fetch-clouds` (run by a systemd user timer or cron) asks
//! `curl` for NOAA's hourly Global Mosaic of Geostationary Satellite Imagery
//! (GMGSI, longwave infrared) through the nowCOAST WMS, converts it to a
//! cloud-fraction map and stores it in `$XDG_CACHE_HOME/animated-space-background/`.
//! The wallpaper processes only read that file, so they never touch the
//! network. Without a fresh file, real mode falls back to synthetic clouds.
//!
//! Infrared shows cold cloud tops as bright, but cold ground (Siberia,
//! Greenland, Antarctica in winter) is bright too. Each latitude row is
//! therefore measured against its own clear-sky baseline (a low percentile
//! of that row), so only pixels clearly colder than the surface around
//! them count as cloud. Low, warm cloud is invisible in this channel.

use std::path::{Path, PathBuf};

use crate::noise::smoothstep;

/// GMGSI longwave IR mosaic, global equirectangular PNG (grey + alpha; no
/// data beyond about ±72.7° and in occasional gaps). nowCOAST lists
/// AccessConstraints and Fees as NONE; NOAA asks for attribution.
pub const CLOUD_URL: &str = "https://nowcoast.noaa.gov/geoserver/satellite/wms?SERVICE=WMS&VERSION=1.3.0\
     &REQUEST=GetMap&LAYERS=global_longwave_imagery_mosaic&STYLES=&CRS=EPSG:4326&BBOX=-90,-180,90,180\
     &WIDTH=1440&HEIGHT=720&FORMAT=image/png&TRANSPARENT=true";

/// Grey levels above a row's clear-sky baseline where cloud starts / is full.
const CLOUD_LO: f64 = 8.0;
const CLOUD_HI: f64 = 45.0;
/// Fraction of a row's valid pixels taken as the clear-sky baseline.
const BASELINE_PERCENTILE: f64 = 0.20;
/// Grey values at or above this mark missing data (filled white).
const GAP_GREY: u8 = 250;
/// Largest download accepted (the real one is ~0.6 MB).
const MAX_BYTES: u64 = 32 << 20;

/// Equirectangular cloud fraction (0..255) and validity (0..255), row 0 at 90°N.
#[derive(Clone, Debug, PartialEq)]
pub struct CloudMap {
    pub width: usize,
    pub height: usize,
    pub frac: Vec<u8>,
    pub valid: Vec<u8>,
}

impl CloudMap {
    /// Bilinear sample: (cloud fraction 0..1, validity 0..1). Invalid
    /// neighbours do not dilute the fraction; they lower the validity.
    pub fn sample(&self, lon: f64, lat: f64) -> (f64, f64) {
        let (w, h) = (self.width as f64, self.height as f64);
        let x = ((lon + 180.0) / 360.0 * w - 0.5).rem_euclid(w);
        let y = ((90.0 - lat) / 180.0 * h - 0.5).clamp(0.0, h - 1.0);
        let (x0, y0) = (x.floor() as usize % self.width, y.floor() as usize);
        let (x1, y1) = ((x0 + 1) % self.width, (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let mut f = 0.0;
        let mut v = 0.0;
        for (xi, yi, wgt) in
            [(x0, y0, (1.0 - fx) * (1.0 - fy)), (x1, y0, fx * (1.0 - fy)), (x0, y1, (1.0 - fx) * fy), (x1, y1, fx * fy)]
        {
            let i = yi * self.width + xi;
            let vi = self.valid[i] as f64 / 255.0 * wgt;
            f += self.frac[i] as f64 / 255.0 * vi;
            v += vi;
        }
        if v <= 1e-6 {
            (0.0, 0.0)
        } else {
            (f / v, v)
        }
    }

    /// Mean cloud fraction over valid pixels and the valid share (for logs).
    pub fn stats(&self) -> (f64, f64) {
        let mut f = 0.0;
        let mut n = 0usize;
        for (fr, va) in self.frac.iter().zip(&self.valid) {
            if *va > 127 {
                f += *fr as f64 / 255.0;
                n += 1;
            }
        }
        (if n > 0 { f / n as f64 } else { 0.0 }, n as f64 / self.frac.len().max(1) as f64)
    }

    pub fn encode_png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
            enc.set_color(png::ColorType::GrayscaleAlpha);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().expect("png header");
            let data: Vec<u8> = self.frac.iter().zip(&self.valid).flat_map(|(f, v)| [*f, *v]).collect();
            w.write_image_data(&data).expect("png data");
        }
        out
    }

    pub fn decode_png(bytes: &[u8]) -> Result<CloudMap, String> {
        let (w, h, gray, alpha) = decode_gray_alpha(bytes)?;
        Ok(CloudMap { width: w, height: h, frac: gray, valid: alpha })
    }
}

/// Decode any 8/16-bit PNG to (width, height, grey, alpha); colour is
/// reduced to its first channel, missing alpha is opaque.
fn decode_gray_alpha(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>, Vec<u8>), String> {
    let mut dec = png::Decoder::new(bytes);
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().map_err(|e| format!("not a PNG: {e}"))?;
    let (w, h) = (r.info().width as usize, r.info().height as usize);
    if !(90..=8192).contains(&w) || w != 2 * h {
        return Err(format!("unexpected map size {w}x{h} (want a 2:1 global map)"));
    }
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).map_err(|e| format!("PNG data: {e}"))?;
    let ch = info.color_type.samples();
    let has_alpha = matches!(info.color_type, png::ColorType::GrayscaleAlpha | png::ColorType::Rgba);
    let mut gray = Vec::with_capacity(w * h);
    let mut alpha = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &buf[y * info.line_size..];
        for x in 0..w {
            let p = &row[x * ch..x * ch + ch];
            gray.push(p[0]);
            alpha.push(if has_alpha { p[ch - 1] } else { 255 });
        }
    }
    Ok((w, h, gray, alpha))
}

/// Convert the GMGSI infrared mosaic (PNG bytes) to a cloud map at
/// `out_w` x `out_w/2`. Gaps are masked before downsampling, so they never
/// bleed into neighbouring cells.
pub fn from_infrared(png_bytes: &[u8], out_w: usize) -> Result<CloudMap, String> {
    let (w, h, gray, alpha) = decode_gray_alpha(png_bytes)?;
    // 1. Per-row clear-sky baseline and cloud fraction at full resolution.
    let mut frac = vec![0f32; w * h];
    let mut valid = vec![false; w * h];
    for y in 0..h {
        let ok = |x: usize| alpha[y * w + x] > 200 && gray[y * w + x] < GAP_GREY;
        // Treat the neighbours of a gap as missing too (edge blending).
        let good: Vec<bool> = (0..w).map(|x| ok(x) && ok((x + w - 1) % w) && ok((x + 1) % w)).collect();
        let mut vals: Vec<u8> = (0..w).filter(|&x| good[x]).map(|x| gray[y * w + x]).collect();
        if vals.len() < w / 4 {
            continue;
        }
        vals.sort_unstable();
        let base = vals[((vals.len() - 1) as f64 * BASELINE_PERCENTILE) as usize] as f64;
        for x in 0..w {
            if good[x] {
                let g = gray[y * w + x] as f64;
                frac[y * w + x] = smoothstep(base + CLOUD_LO, base + CLOUD_HI, g) as f32;
                valid[y * w + x] = true;
            }
        }
    }
    // 2. Box-downsample, averaging only valid pixels.
    let out_w = out_w.clamp(90, w);
    let out_h = out_w / 2;
    let mut map = CloudMap { width: out_w, height: out_h, frac: vec![0; out_w * out_h], valid: vec![0; out_w * out_h] };
    for oy in 0..out_h {
        let (ya, yb) = (oy * h / out_h, ((oy + 1) * h / out_h).max(oy * h / out_h + 1));
        for ox in 0..out_w {
            let (xa, xb) = (ox * w / out_w, ((ox + 1) * w / out_w).max(ox * w / out_w + 1));
            let (mut s, mut n, mut tot) = (0f32, 0u32, 0u32);
            for y in ya..yb {
                for x in xa..xb {
                    tot += 1;
                    if valid[y * w + x] {
                        s += frac[y * w + x];
                        n += 1;
                    }
                }
            }
            let i = oy * out_w + ox;
            if n > 0 {
                map.frac[i] = (s / n as f32 * 255.0).round() as u8;
                map.valid[i] = (n as f32 / tot as f32 * 255.0).round() as u8;
            }
        }
    }
    Ok(map)
}

/// `$XDG_CACHE_HOME/animated-space-background` (or `~/.cache/animated-space-background`); not created.
pub fn cache_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .map(|d| d.join("animated-space-background"))
}

pub fn cache_path() -> Option<PathBuf> {
    cache_dir().map(|d| d.join("clouds.png"))
}

/// Load the cached map if it is younger than `max_age_h` hours.
/// Returns the map and its age in hours.
pub fn load_cached(path: &Path, max_age_h: f64) -> Result<(CloudMap, f64), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let age = meta.modified().ok().and_then(|m| m.elapsed().ok()).map(|d| d.as_secs_f64() / 3600.0).unwrap_or(0.0);
    if age > max_age_h {
        return Err(format!("{} is {age:.1} h old (limit {max_age_h} h)", path.display()));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((CloudMap::decode_png(&bytes)?, age))
}

/// `animated-space-background fetch-clouds`: download (via curl), convert, store.
/// `url` may be `file://…` (tests, offline mirrors). Prints one summary line.
pub fn fetch(url: &str) -> Result<String, String> {
    let dir = cache_dir().ok_or("neither XDG_CACHE_HOME nor HOME is set")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let bytes = if let Some(p) = url.strip_prefix("file://") {
        std::fs::read(p).map_err(|e| format!("{p}: {e}"))?
    } else {
        download(url, &dir)?
    };
    let map = from_infrared(&bytes, 720)?;
    let (mean, share) = map.stats();
    if share < 0.3 {
        return Err(format!("only {:.0} % of the map has data; keeping the previous file", share * 100.0));
    }
    let out = dir.join("clouds.png");
    crate::export::write_atomic(&out, &map.encode_png()).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(format!(
        "clouds: wrote {} ({}x{}, {:.0} % with data, {:.0} % mean cloud)",
        out.display(),
        map.width,
        map.height,
        share * 100.0,
        mean * 100.0
    ))
}

fn download(url: &str, dir: &Path) -> Result<Vec<u8>, String> {
    let tmp = dir.join(format!(".download-{}.png", std::process::id()));
    let status = std::process::Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--max-time", "120"])
        .args(["--retry", "2", "--max-filesize", &MAX_BYTES.to_string(), "--output"])
        .arg(&tmp)
        .arg(url)
        .status();
    let result = match status {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err("curl not found: install curl".to_string()),
        Err(e) => Err(format!("curl: {e}")),
        Ok(s) if !s.success() => Err(format!("curl failed ({s}) for {url}")),
        Ok(_) => std::fs::read(&tmp).map_err(|e| format!("{}: {e}", tmp.display())),
    };
    let _ = std::fs::remove_file(&tmp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ir_png(w: usize, h: usize, f: impl Fn(usize, usize) -> (u8, u8)) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
            enc.set_color(png::ColorType::GrayscaleAlpha);
            let mut wr = enc.write_header().unwrap();
            let mut data = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    let (g, a) = f(x, y);
                    data.extend_from_slice(&[g, a]);
                }
            }
            wr.write_image_data(&data).unwrap();
        }
        out
    }

    #[test]
    fn cold_cloud_counts_cold_ground_does_not() {
        // Row baseline 100 (warm ground). A bright blob at 200 is cloud.
        // The top rows are uniformly cold (180): their own baseline makes
        // them clear, as for winter polar ground.
        let (w, h) = (360, 180);
        let png = ir_png(w, h, |x, y| {
            if y < 20 {
                (180, 255)
            } else if (100..140).contains(&x) && (60..100).contains(&y) {
                (200, 255)
            } else {
                (100, 255)
            }
        });
        let m = from_infrared(&png, 360).unwrap();
        assert_eq!((m.width, m.height), (360, 180));
        let (cloud, v) = m.sample(-60.0, 10.0); // x≈120, y≈80
        assert!(cloud > 0.95 && v > 0.95, "{cloud} {v}");
        let (clear, v) = m.sample(100.0, -30.0);
        assert!(clear < 0.01 && v > 0.95);
        let (polar, _) = m.sample(0.0, 85.0);
        assert!(polar < 0.01, "cold ground is not cloud: {polar}");
    }

    #[test]
    fn gaps_and_poles_are_invalid_not_cloudy() {
        let (w, h) = (360, 180);
        let png = ir_png(w, h, |x, y| {
            if !(18..162).contains(&y) {
                (0, 0) // transparent beyond the coverage
            } else if (200..240).contains(&x) && (30..40).contains(&y) {
                (255, 255) // white-filled gap
            } else {
                (90, 255)
            }
        });
        let m = from_infrared(&png, 360).unwrap();
        assert_eq!(m.sample(0.0, 89.0).1, 0.0);
        let (f, v) = m.sample(40.0, 55.0); // inside the white gap
        assert!(v < 0.01, "gap must be invalid, got frac {f} valid {v}");
        // Downsampled map keeps validity as a fraction.
        let small = from_infrared(&png, 180).unwrap();
        assert_eq!((small.width, small.height), (180, 90));
        let (_, share) = small.stats();
        assert!(share > 0.7 && share < 0.85, "{share}");
    }

    #[test]
    fn map_round_trips_through_png() {
        let n = 180 * 90;
        let m = CloudMap {
            width: 180,
            height: 90,
            frac: (0..n).map(|i| (i * 7 % 256) as u8).collect(),
            valid: (0..n).map(|i| (i * 13 % 256) as u8).collect(),
        };
        assert_eq!(CloudMap::decode_png(&m.encode_png()).unwrap(), m);
    }

    #[test]
    fn rejects_non_maps() {
        assert!(from_infrared(b"not a png", 720).is_err());
        assert!(from_infrared(&ir_png(300, 300, |_, _| (0, 255)), 720).is_err());
    }
}
