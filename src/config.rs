//! User configuration: `$XDG_CONFIG_HOME/animated-space-background/config.toml`
//! (falls back to `~/.config/animated-space-background/config.toml`). Every key is
//! optional; see `docs/config.example.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::scene::{Mode, SceneParams};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum HdrMode {
    #[default]
    Auto,
    Off,
    Force,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct HdrConfig {
    pub mode: HdrMode,
    /// Peak luminance of highlights (cd/m²), capped at the output's maximum.
    pub highlight_nits: f64,
}

impl Default for HdrConfig {
    fn default() -> Self {
        HdrConfig { mode: HdrMode::Auto, highlight_nits: 400.0 }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct OutputOverride {
    pub enabled: Option<bool>,
    pub font_scale: Option<f64>,
    pub reserve_controls: Option<bool>,
}

/// `[real]` table: only used with `mode = "real"`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct RealConfig {
    /// City-light intensity on the night side (0 = off, 1 = default).
    pub night_lights: f64,
    /// Ignore a cached cloud map older than this many hours (synthetic
    /// clouds are used instead).
    pub cloud_max_age: f64,
}

impl Default for RealConfig {
    fn default() -> Self {
        RealConfig { night_lights: 1.0, cloud_max_age: 6.0 }
    }
}

/// `[lock]` table: how often the hyprlock background gets a new frame.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct LockConfig {
    /// Refresh faster while on mains power (or a desktop) and lightly loaded.
    pub adaptive: bool,
    /// Frames per second in that case. hyprlock reloads at most once per
    /// second (its `reload_time` is whole seconds), so 1 is the maximum.
    pub fps: f64,
    /// "Lightly loaded": 1-minute load average below this × CPU cores.
    pub load_factor: f64,
    /// Seconds between frames otherwise (and always, without `adaptive`).
    pub slow_interval: f64,
}

impl Default for LockConfig {
    fn default() -> Self {
        LockConfig { adaptive: true, fps: 1.0, load_factor: 0.25, slow_interval: 10.0 }
    }
}

/// `[scene]` table; every field optional, defaults from `SceneParams`.
#[derive(Clone, Debug, Deserialize, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct SceneConfig {
    pub seed: Option<i64>,
    pub cloud_amount: Option<f64>,
    pub longitude: Option<f64>,
    pub latitude: Option<f64>,
    pub orbit_minutes: Option<f64>,
    pub inclination: Option<f64>,
    pub sun_swing: Option<f64>,
    pub moon_period_factor: Option<f64>,
    pub cloud_drift: Option<f64>,
    pub epoch: Option<f64>,
    pub star_density: Option<f64>,
    pub twinkle: Option<f64>,
    pub milky_way: Option<f64>,
    pub reserve_controls: Option<bool>,
    pub sky_fov: Option<f64>,
    pub earth_step: Option<f64>,
    /// Very rarely, a small piece of space history crosses the sky.
    pub visitors: Option<bool>,
    /// `planet` (default) or `earth` (the inherited scene).
    pub kind: Option<crate::scene::Kind>,
    /// Planet scene: the 1952 von Braun ring station and its ferry.
    pub station: Option<bool>,
    /// Planet scene: occasional comets.
    pub comets: Option<bool>,
    /// Planet scene: rotation period in minutes.
    pub spin_minutes: Option<f64>,
}

/// `[flares]` table: aurorae for solar flares (planet scene).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct FlaresConfig {
    /// Draw aurorae from the `fetch-flares` cache (no cache: nothing drawn).
    pub enabled: bool,
    /// Weakest flare class drawn, e.g. "C1.0" (default), "M1.0" or "X1".
    pub min_class: String,
    /// Largest distance of the source region from the Sun's central
    /// meridian, degrees: only flares on the Earth-facing disk count.
    pub max_longitude: f64,
}

impl Default for FlaresConfig {
    fn default() -> Self {
        FlaresConfig { enabled: true, min_class: "C1.0".into(), max_longitude: 90.0 }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// `classic` (the original stylised scene, default) or `real` (real sun,
    /// Moon phase, cloud cover and night lights).
    pub mode: Mode,
    /// Animation ticks per second on mains power (0.2..10).
    pub fps: f64,
    /// Ticks per second on battery.
    pub battery_fps: f64,
    pub font: Option<PathBuf>,
    /// Glyph size multiplier (1.0 = original density).
    pub font_scale: f64,
    /// Outputs larger than this many pixels are rendered at reduced scale
    /// and upscaled by the compositor (wp_viewporter).
    pub max_buffer_pixels: u64,
    /// Lower the process's CPU priority (nice 10) at startup.
    pub low_priority: bool,
    /// Older GNOME / Plasma 5 only: seconds between static wallpaper updates.
    pub static_refresh: f64,
    pub scene: SceneConfig,
    pub real: RealConfig,
    pub flares: FlaresConfig,
    pub lock: LockConfig,
    pub hdr: HdrConfig,
    pub outputs: BTreeMap<String, OutputOverride>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            mode: Mode::Classic,
            fps: 2.0,
            battery_fps: 1.0,
            font: None,
            font_scale: 1.0,
            max_buffer_pixels: 7680 * 4320,
            low_priority: true,
            flares: FlaresConfig::default(),
            static_refresh: 300.0,
            scene: SceneConfig::default(),
            real: RealConfig::default(),
            lock: LockConfig::default(),
            hdr: HdrConfig::default(),
            outputs: BTreeMap::new(),
        }
    }
}

pub fn config_dir() -> Option<PathBuf> {
    if let Some(x) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(x).join("animated-space-background"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("animated-space-background"))
}

pub fn default_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("config.toml"))
}

/// `$XDG_DATA_HOME/animated-space-background` (persistent files such as the static
/// fallback wallpaper), created if missing.
pub fn data_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .ok_or("neither XDG_DATA_HOME nor HOME is set")?;
    let dir = base.join("animated-space-background");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir)
}

/// `$XDG_RUNTIME_DIR/animated-space-background`, created 0700 if missing.
pub fn runtime_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or("XDG_RUNTIME_DIR is not set")?;
    let dir = base.join("animated-space-background");
    if !dir.is_dir() {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    Ok(dir)
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let c: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        c.validate()?;
        Ok(c)
    }

    /// Load from `path` (or the default location). A missing file yields the
    /// defaults; a malformed one is an error the caller reports.
    pub fn load(path: Option<&Path>) -> Result<Config, String> {
        let p = match path {
            Some(p) => p.to_path_buf(),
            None => match default_path() {
                Some(p) => p,
                None => return Ok(Config::default()),
            },
        };
        match std::fs::read_to_string(&p) {
            Ok(t) => Config::parse(&t).map_err(|e| format!("{}: {e}", p.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && path.is_none() => Ok(Config::default()),
            Err(e) => Err(format!("{}: {e}", p.display())),
        }
    }

    fn validate(&self) -> Result<(), String> {
        let range = |name: &str, v: f64, lo: f64, hi: f64| -> Result<(), String> {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} = {v} is outside {lo}..{hi}"))
            }
        };
        range("fps", self.fps, 0.2, 10.0)?;
        range("battery_fps", self.battery_fps, 0.05, 10.0)?;
        range("font_scale", self.font_scale, 0.5, 4.0)?;
        range("static_refresh", self.static_refresh, 30.0, 86_400.0)?;
        range("hdr.highlight_nits", self.hdr.highlight_nits, 80.0, 10_000.0)?;
        range("real.night_lights", self.real.night_lights, 0.0, 2.0)?;
        range("real.cloud_max_age", self.real.cloud_max_age, 1.0, 72.0)?;
        let flux = crate::flares::parse_class(&self.flares.min_class).ok_or_else(|| {
            format!("flares.min_class = {:?} is not a flare class like \"M1.0\"", self.flares.min_class)
        })?;
        range("flares.min_class", flux, 1e-8, 1e-2)?;
        range("flares.max_longitude", self.flares.max_longitude, 0.0, 90.0)?;
        range("lock.fps", self.lock.fps, 0.1, 1.0)
            .map_err(|e| format!("{e} (hyprlock reloads its background at most once per second)"))?;
        range("lock.load_factor", self.lock.load_factor, 0.01, 8.0)?;
        range("lock.slow_interval", self.lock.slow_interval, 1.0, 3600.0)?;
        let s = &self.scene;
        let opt = |name: &str, v: Option<f64>, lo: f64, hi: f64| v.map_or(Ok(()), |v| range(name, v, lo, hi));
        opt("scene.cloud_amount", s.cloud_amount, 0.0, 1.0)?;
        opt("scene.longitude", s.longitude, -180.0, 180.0)?;
        opt("scene.latitude", s.latitude, -90.0, 90.0)?;
        opt("scene.orbit_minutes", s.orbit_minutes, 1.0, 100_000.0)?;
        opt("scene.inclination", s.inclination, 0.0, 90.0)?;
        opt("scene.sun_swing", s.sun_swing, 0.0, 90.0)?;
        opt("scene.moon_period_factor", s.moon_period_factor, 0.1, 100.0)?;
        opt("scene.cloud_drift", s.cloud_drift, -100.0, 100.0)?;
        opt("scene.star_density", s.star_density, 0.0, 5.0)?;
        opt("scene.twinkle", s.twinkle, 0.0, 2.0)?;
        opt("scene.milky_way", s.milky_way, 0.0, 3.0)?;
        opt("scene.sky_fov", s.sky_fov, 10.0, 120.0)?;
        opt("scene.earth_step", s.earth_step, 0.0, 60.0)?;
        opt("scene.spin_minutes", s.spin_minutes, 1.0, 100_000.0)?;
        for (name, o) in &self.outputs {
            if let Some(v) = o.font_scale {
                range(&format!("outputs.{name}.font_scale"), v, 0.5, 4.0)?;
            }
        }
        Ok(())
    }

    pub fn scene_params(&self) -> SceneParams {
        let d = SceneParams::default();
        let s = &self.scene;
        SceneParams {
            seed: s.seed.unwrap_or(d.seed),
            cloud_amount: s.cloud_amount.unwrap_or(d.cloud_amount),
            longitude: s.longitude.unwrap_or(d.longitude),
            latitude: s.latitude.unwrap_or(d.latitude),
            orbit_minutes: s.orbit_minutes.unwrap_or(d.orbit_minutes),
            inclination: s.inclination.unwrap_or(d.inclination),
            sun_swing: s.sun_swing.unwrap_or(d.sun_swing),
            moon_period_factor: s.moon_period_factor.unwrap_or(d.moon_period_factor),
            cloud_drift: s.cloud_drift.unwrap_or(d.cloud_drift),
            epoch: s.epoch.unwrap_or(d.epoch),
            star_density: s.star_density.unwrap_or(d.star_density),
            twinkle: s.twinkle.unwrap_or(d.twinkle),
            milky_way: s.milky_way.unwrap_or(d.milky_way),
            reserve_controls: s.reserve_controls.unwrap_or(d.reserve_controls),
            sky_fov: s.sky_fov.unwrap_or(d.sky_fov),
            earth_step: s.earth_step.unwrap_or(d.earth_step),
            mode: self.mode,
            night_lights: self.real.night_lights,
            cloud_max_age: self.real.cloud_max_age,
            visitors: s.visitors.unwrap_or(d.visitors),
            kind: s.kind.unwrap_or(d.kind),
            station: s.station.unwrap_or(d.station),
            comets: s.comets.unwrap_or(d.comets),
            spin_minutes: s.spin_minutes.unwrap_or(d.spin_minutes),
            flares: self.flares.enabled,
            flare_filter: crate::flares::Filter {
                min_flux: crate::flares::parse_class(&self.flares.min_class).unwrap_or(d.flare_filter.min_flux),
                max_longitude: self.flares.max_longitude,
            },
        }
    }

    pub fn output(&self, name: &str) -> OutputOverride {
        self.outputs.get(name).cloned().unwrap_or_default()
    }
}

/// Quantise wall-clock time to the animation tick so every process that
/// renders "now" at a given rate draws the same frame.
pub fn tick_time(t: f64, fps: f64) -> f64 {
    let fps = fps.max(0.01);
    (t * fps).floor() / fps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_is_default() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn full_example_parses() {
        let text = include_str!("../docs/config.example.toml");
        let c = Config::parse(text).expect("example config must parse");
        assert_eq!(c.fps, 2.0);
    }

    #[test]
    fn typos_are_rejected() {
        assert!(Config::parse("fsp = 3").is_err());
        assert!(Config::parse("[scene]\nsun_swnig = 3").is_err());
        assert!(Config::parse("fps = 50").is_err());
    }

    #[test]
    fn mode_and_real_table() {
        assert_eq!(Config::default().mode, Mode::Classic);
        let c = Config::parse("mode = \"real\"\n[real]\nnight_lights = 0.5\ncloud_max_age = 12\n").unwrap();
        assert_eq!(c.mode, Mode::Real);
        let p = c.scene_params();
        assert_eq!((p.mode, p.night_lights, p.cloud_max_age), (Mode::Real, 0.5, 12.0));
        assert!(Config::parse("mode = \"realistic\"").is_err());
        assert!(Config::parse("[real]\nnight_lights = 3").is_err());
        assert!(Config::parse("[real]\ncloud_max_age = 0.5").is_err());
    }

    #[test]
    fn lock_table() {
        assert_eq!(Config::default().lock, LockConfig::default());
        let c = Config::parse("[lock]\nfps = 0.5\nload_factor = 0.5\nslow_interval = 30\nadaptive = false\n").unwrap();
        assert_eq!(c.lock, LockConfig { adaptive: false, fps: 0.5, load_factor: 0.5, slow_interval: 30.0 });
        let e = Config::parse("[lock]\nfps = 2").unwrap_err();
        assert!(e.contains("at most once per second"), "{e}");
        assert!(Config::parse("[lock]\nslow_interval = 0.5").is_err());
    }

    #[test]
    fn overrides() {
        let c = Config::parse("[scene]\nseed = 7\n[outputs.\"DP-1\"]\nfont_scale = 1.5\n").unwrap();
        assert_eq!(c.scene_params().seed, 7);
        assert_eq!(c.output("DP-1").font_scale, Some(1.5));
        assert_eq!(c.output("HDMI-A-1"), OutputOverride::default());
    }
}
