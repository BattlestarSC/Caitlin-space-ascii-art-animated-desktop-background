//! Embedded geographic lookup rasters (see tools/derive_data.py).
//!
//! The rasters only answer "is this longitude/latitude land?" and "what is the
//! lunar albedo here?"; they never reach the output pixels directly, exactly
//! as in generate.py.

use crate::palette::clamp;
use std::sync::OnceLock;

static LAND_PNG: &[u8] = include_bytes!("../data/land_mask.png");
static MOON_PNG: &[u8] = include_bytes!("../data/moon_albedo.png");
static LIGHTS_PNG: &[u8] = include_bytes!("../data/night_lights.png");

pub struct Raster {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Raster {
    /// `sample()` from generate.py: equirectangular nearest sample with
    /// Python round-half-to-even on the pixel coordinate.
    #[inline]
    pub fn sample(&self, lon: f64, lat: f64) -> u8 {
        let wm = (self.width - 1) as f64;
        let hm = (self.height - 1) as f64;
        let x = (lon + 180.0) / 360.0 * wm;
        let y = (90.0 - lat) / 180.0 * hm;
        let xi = clamp(x, 0.0, wm).round_ties_even() as usize;
        let yi = clamp(y, 0.0, hm).round_ties_even() as usize;
        self.data[yi * self.width + xi]
    }
}

fn decode_gray(bytes: &[u8]) -> Raster {
    let mut dec = png::Decoder::new(bytes);
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("embedded PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).expect("embedded PNG data");
    let (w, h) = (info.width as usize, info.height as usize);
    let channels = info.color_type.samples();
    let mut data = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &buf[y * info.line_size..];
        for x in 0..w {
            data.push(row[x * channels]);
        }
    }
    Raster { width: w, height: h, data }
}

/// Land mask: 255 = land, 0 = water (major lakes subtracted).
pub fn land() -> &'static Raster {
    static R: OnceLock<Raster> = OnceLock::new();
    R.get_or_init(|| {
        let mut r = decode_gray(LAND_PNG);
        // A 1-bit PNG may expand to 0/1 or 0/255 depending on the decoder;
        // normalise so the original `> 127` test holds.
        for v in &mut r.data {
            *v = if *v != 0 { 255 } else { 0 };
        }
        r
    })
}

/// City-light intensity (NASA Black Marble, see tools/derive_data.py);
/// used only by `mode = "real"`.
pub fn night_lights() -> &'static Raster {
    static R: OnceLock<Raster> = OnceLock::new();
    R.get_or_init(|| decode_gray(LIGHTS_PNG))
}

/// Lunar albedo as 8-bit luma (Pillow "L" conversion of the NASA map).
pub fn moon() -> &'static Raster {
    static R: OnceLock<Raster> = OnceLock::new();
    R.get_or_init(|| decode_gray(MOON_PNG))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasters_decode() {
        let l = land();
        assert_eq!((l.width, l.height), (2160, 1080));
        let m = moon();
        assert_eq!((m.width, m.height), (1024, 512));
    }

    #[test]
    fn known_land_and_water() {
        let l = land();
        // Same spirit as the original VERIFICATION.txt samples.
        assert!(l.sample(-100.0, 40.0) > 127, "central USA is land");
        assert!(l.sample(20.0, 0.0) > 127, "central Africa is land");
        assert!(l.sample(-40.0, 30.0) < 128, "mid Atlantic is water");
        assert!(l.sample(-160.0, 0.0) < 128, "central Pacific is water");
        assert!(l.sample(-87.5, 47.6) < 128, "Lake Superior is water");
    }
}
