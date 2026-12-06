//! The scene as a pure function of time: `grid = S(t, params, layout)`.
//!
//! Every presenter (desktop daemon, hyprlock frame command, Plasma grid
//! export, terminal preview) evaluates the same function, so they agree on
//! the picture without talking to each other.

pub mod earth;
pub mod layout;
pub mod planet;
mod santa;
pub mod sky;
pub mod visitors;

use std::f64::consts::TAU;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

use crate::font::ALPHABET;
use crate::geo;
use crate::grid::{Cell, Grid};
use crate::noise::{hash_noise, smoothstep};
use crate::palette::*;
use crate::pyrand::PyRandom;

use crate::clouds::CloudMap;
use earth::{camera_basis, dot, unit, Basis, EarthInputs, RealInputs, V3};
use layout::{Layout, Rect};
use sky::{Particle, Star};

/// Parallel illumination of the original artwork in camera coordinates.
pub const SUN0: V3 = [-0.55, 0.24, 0.65];
/// 2026-11-11T00:00:00Z, the date of the original artwork. At this instant
/// the animated view equals the original Earth view and lighting.
pub const DEFAULT_EPOCH: f64 = 1_794_355_200.0;
const SIDEREAL_DAY: f64 = 86_164.090_5;

/// `classic`: the original stylised scene. `real`: real sun position, Moon
/// phase, cloud cover (from `fetch-clouds`) and night lights.
///
/// Undocumented on purpose (an Easter egg): `phosphor` renders the classic
/// scene in monochrome green like a 1960s console, and each `Moment` replays
/// real-mode lighting on a day of space history.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(try_from = "String")]
pub enum Mode {
    #[default]
    Classic,
    Real,
    Phosphor,
    Moment(Moment),
}

/// A moment of space history (hidden `--mode` values). The sun and Moon are
/// those of that date at the current UTC time of day, so the exact moment
/// comes round once a day and the lighting moves continuously.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// Sputnik 1 launch, 1957-10-04 19:28:34 UTC.
    Sputnik,
    /// Vostok 1 (Gagarin) launch, 1961-04-12 06:07 UTC.
    Gagarin,
    /// Apollo 8 "Earthrise" photograph, 1968-12-24 16:39:39 UTC.
    Earthrise,
    /// Apollo 11 lunar landing, 1969-07-20 20:17:40 UTC.
    Apollo11,
    /// Apollo 17 "Blue Marble" photograph, 1972-12-07 10:39 UTC.
    BlueMarble,
}

impl Moment {
    pub const ALL: [Moment; 5] =
        [Moment::Sputnik, Moment::Gagarin, Moment::Earthrise, Moment::Apollo11, Moment::BlueMarble];

    pub fn name(self) -> &'static str {
        match self {
            Moment::Sputnik => "sputnik",
            Moment::Gagarin => "gagarin",
            Moment::Earthrise => "earthrise",
            Moment::Apollo11 => "apollo11",
            Moment::BlueMarble => "bluemarble",
        }
    }

    /// Unix time of the moment.
    pub fn time(self) -> f64 {
        match self {
            Moment::Sputnik => -386_310_686.0,
            Moment::Gagarin => -275_248_380.0,
            Moment::Earthrise => -32_167_221.0,
            Moment::Apollo11 => -14_182_940.0,
            Moment::BlueMarble => 92_572_740.0,
        }
    }

    /// The visitor that belongs to the moment.
    pub fn visitor(self) -> Option<visitors::Kind> {
        match self {
            Moment::Sputnik => Some(visitors::Kind::Sputnik),
            Moment::Gagarin => None,
            Moment::Earthrise | Moment::Apollo11 | Moment::BlueMarble => Some(visitors::Kind::Apollo),
        }
    }
}

impl std::str::FromStr for Mode {
    type Err = String;
    fn from_str(s: &str) -> Result<Mode, String> {
        match s {
            "classic" => Ok(Mode::Classic),
            "real" => Ok(Mode::Real),
            "phosphor" => Ok(Mode::Phosphor),
            _ => Moment::ALL
                .into_iter()
                .find(|m| m.name() == s)
                .map(Mode::Moment)
                .ok_or_else(|| format!("mode {s:?} must be classic or real")),
        }
    }
}

impl TryFrom<String> for Mode {
    type Error = String;
    fn try_from(s: String) -> Result<Mode, String> {
        s.parse()
    }
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Classic => "classic",
            Mode::Real => "real",
            Mode::Phosphor => "phosphor",
            Mode::Moment(m) => m.name(),
        }
    }

    /// Real sun, Moon phase and night side (real mode and the moments).
    pub fn real_light(self) -> bool {
        matches!(self, Mode::Real | Mode::Moment(_))
    }

    /// The time the sun and Moon are computed for: `t`, or for a moment its
    /// date at the current UTC time of day.
    pub fn astro_time(self, t: f64) -> f64 {
        match self {
            Mode::Moment(m) => m.time() + (t - m.time()).rem_euclid(86_400.0),
            _ => t,
        }
    }
}

/// Which world is drawn. `planet` (the default) is this project's blue
/// ringed planet; `earth` is the Earth scene inherited from quasar-earth, kept as the
/// parity reference and until the owner decides on the Earth-only features.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Planet,
    Earth,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Planet => "planet",
            Kind::Earth => "earth",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneParams {
    pub kind: Kind,
    pub seed: i64,
    pub cloud_amount: f64,
    /// View centre at the epoch, degrees east / north.
    pub longitude: f64,
    pub latitude: f64,
    /// Camera orbit period (ISS: ~92 min).
    pub orbit_minutes: f64,
    /// Ground-track inclination (ISS: 51.6°).
    pub inclination: f64,
    /// Peak sun swing about the vertical axis, degrees. <= ~50 keeps the
    /// visible disk from going fully dark.
    pub sun_swing: f64,
    /// Moon loop period as a multiple of the orbit period.
    pub moon_period_factor: f64,
    /// Cloud drift in degrees of longitude per hour (mid-latitude westerlies;
    /// tropics drift the other way at 2/3 of this).
    pub cloud_drift: f64,
    pub epoch: f64,
    /// Star count multiplier (1.0 = original density).
    pub star_density: f64,
    /// 0 disables twinkling; 1 = default subtle twinkle.
    pub twinkle: f64,
    /// 0 disables the Milky Way band; 1 = default faint band.
    pub milky_way: f64,
    /// Keep the lock-screen controls column (x 58–84 %, y 33–72 %) clear.
    pub reserve_controls: bool,
    /// Vertical field of view of the background sky, degrees.
    pub sky_fov: f64,
    /// Time step (s) for the Earth/Moon foreground. It moves about one cell
    /// every several seconds, so re-shading it every tick is wasted work.
    pub earth_step: f64,
    pub mode: Mode,
    /// Real mode: city-light intensity on the night side (0 disables).
    pub night_lights: f64,
    /// Real mode: hours after which a cached cloud map is ignored.
    pub cloud_max_age: f64,
    /// Rare visitors in the sky (see `visitors`; Earth scene only).
    pub visitors: bool,
    /// Planet scene: the von Braun ring station (and its ferry).
    pub station: bool,
    /// Planet scene: occasional comets.
    pub comets: bool,
    /// Planet scene: rotation period of the planet, minutes.
    pub spin_minutes: f64,
    /// Planet scene: draw aurorae for solar flares from the `fetch-flares` cache.
    pub flares: bool,
    pub flare_filter: crate::flares::Filter,
}

impl Default for SceneParams {
    fn default() -> Self {
        SceneParams {
            seed: 20_261_111,
            cloud_amount: 0.80,
            longitude: -30.0,
            latitude: 20.0,
            orbit_minutes: 92.0,
            inclination: 51.6,
            sun_swing: 45.0,
            moon_period_factor: 1.37,
            cloud_drift: 1.0,
            epoch: DEFAULT_EPOCH,
            star_density: 1.0,
            twinkle: 1.0,
            milky_way: 1.0,
            reserve_controls: true,
            sky_fov: 50.0,
            earth_step: 2.0,
            mode: Mode::Classic,
            night_lights: 1.0,
            cloud_max_age: 6.0,
            visitors: true,
            kind: Kind::Planet,
            station: false,
            comets: true,
            spin_minutes: 80.0,
            flares: true,
            flare_filter: crate::flares::Filter { min_flux: 1e-6, max_longitude: 90.0 },
        }
    }
}

impl SceneParams {
    /// The inherited Earth scene with its original defaults (the parity
    /// reference for `render --static`).
    pub fn earth() -> SceneParams {
        SceneParams { kind: Kind::Earth, ..SceneParams::default() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub earth: u32,
    pub moon: u32,
    pub atmosphere: u32,
    pub stars: u32,
    pub milky_way: u32,
    pub rings: u32,
    pub station: u32,
    pub aurora: u32,
    pub comet: u32,
}

/// Moon placement for one instant, in pixels.
#[derive(Clone, Copy, Debug)]
pub struct MoonPos {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub in_front: bool,
    pub basis: Basis,
}

/// Everything time-dependent, independent of the output layout.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub t: f64,
    pub earth: Basis,
    /// Camera orientation in the inertial (star) frame.
    pub sky: Basis,
    pub sun: V3,
    /// Light direction for the Moon disk: `sun` in classic mode, the real
    /// phase in real mode.
    pub moon_sun: V3,
    /// Moon track position in Earth-radius units relative to Earth's centre
    /// (x right, y up), depth sign and libration basis.
    pub moon_x: f64,
    pub moon_y: f64,
    pub moon_z: f64,
    pub moon_basis: Basis,
    pub cloud_hours: f64,
}

pub struct Scene {
    /// Unique per instance; keys the foreground cache.
    id: u64,
    pub params: SceneParams,
    stars: Vec<Star>,
    milky: Vec<Particle>,
    clouds: Mutex<CloudState>,
    flares: Mutex<FlareState>,
}

/// Planet scene: the cached flare list, re-read when `fetch-flares`
/// replaces it.
#[derive(Default)]
struct FlareState {
    checked: Option<Instant>,
    stamp: Option<(SystemTime, u64)>,
    list: Arc<Vec<crate::flares::Flare>>,
    generation: u64,
    fixed: bool,
    status: String,
}

const FLARE_CHECK_SECS: u64 = 60;

/// Real mode: the cached cloud map, re-read when `fetch-clouds` replaces it
/// and dropped once older than `cloud_max_age`.
#[derive(Default)]
struct CloudState {
    checked: Option<Instant>,
    stamp: Option<(SystemTime, u64)>,
    map: Option<Arc<CloudMap>>,
    /// Bumped on every change; part of the foreground cache key.
    generation: u64,
    /// Map given by the caller (tests, `render --clouds`): never reloaded.
    fixed: bool,
    status: String,
}

/// How often the cache file is checked for a newer map.
const CLOUD_CHECK_SECS: u64 = 30;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct FgKey {
    scene: u64,
    layout: (u32, u32, u32, u32),
    t: u64,
    clouds: u64,
}

struct Fg {
    key: FgKey,
    cells: Vec<Cell>,
    /// Planet scene: front-most solid depth per cell, for the overlays.
    depth: Vec<f32>,
    counts: Counts,
}

/// Scratch buffers reused between frames to avoid per-tick allocation,
/// plus the cached foregrounds of recently used layouts.
#[derive(Default)]
pub struct Scratch {
    sky: Vec<Cell>,
    star: Vec<bool>,
    acc: Vec<f32>,
    fg: Vec<Fg>,
}

static SCENE_IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[inline]
fn rotate_y(v: V3, a: f64) -> V3 {
    let (c, s) = (a.cos(), a.sin());
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}

impl Scene {
    pub fn new(params: SceneParams) -> Scene {
        let stars = if params.star_density > 0.0 {
            sky::star_catalogue(params.seed, 180.0 * params.star_density)
        } else {
            Vec::new()
        };
        let milky = if params.milky_way > 0.0 {
            sky::milky_way(params.seed, (11_000.0 * params.milky_way.min(3.0)) as usize)
        } else {
            Vec::new()
        };
        let id = SCENE_IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Scene {
            id,
            params,
            stars,
            milky,
            clouds: Mutex::new(CloudState::default()),
            flares: Mutex::new(FlareState::default()),
        }
    }

    /// A planet scene with a fixed flare list instead of the cache.
    #[cfg(test)]
    pub fn with_flares(params: SceneParams, list: Vec<crate::flares::Flare>) -> Scene {
        let s = Scene::new(params);
        {
            let mut f = s.flares.lock().unwrap_or_else(|e| e.into_inner());
            f.fixed = true;
            f.status = format!("fixed flare list ({} events)", list.len());
            f.list = Arc::new(list);
            f.generation = 1;
        }
        s
    }

    /// The flare list in effect and its generation. Checks the cache file at
    /// most every `FLARE_CHECK_SECS`.
    fn flares_now(&self) -> (Arc<Vec<crate::flares::Flare>>, u64) {
        let mut f = self.flares.lock().unwrap_or_else(|e| e.into_inner());
        if !self.params.flares || self.params.kind != Kind::Planet {
            return (Arc::new(Vec::new()), 0);
        }
        let due = f.checked.map_or(true, |t| t.elapsed().as_secs() >= FLARE_CHECK_SECS);
        if !f.fixed && due {
            f.checked = Some(Instant::now());
            let stamp = crate::flares::cache_path()
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok().map(|t| (t, m.len())));
            if stamp != f.stamp || f.status.is_empty() {
                f.stamp = stamp;
                let (list, status) = crate::flares::load_cached();
                if *f.list != list {
                    f.generation += 1;
                }
                f.list = Arc::new(list);
                f.status = status;
            }
        }
        (f.list.clone(), f.generation)
    }

    /// One line describing where the flare list comes from (for logs and
    /// `check`). Empty when flares are off or for the Earth scene.
    pub fn flare_status(&self) -> String {
        if !self.params.flares || self.params.kind != Kind::Planet {
            return String::new();
        }
        self.flares_now();
        self.flares.lock().unwrap_or_else(|e| e.into_inner()).status.clone()
    }

    /// A scene whose real-mode cloud map is fixed (`None`: synthetic clouds)
    /// instead of read from the cache; for tests and one-off renders.
    pub fn with_cloud_map(params: SceneParams, map: Option<CloudMap>) -> Scene {
        let s = Scene::new(params);
        {
            let mut c = s.clouds.lock().unwrap_or_else(|e| e.into_inner());
            c.fixed = true;
            c.status = if map.is_some() { "fixed cloud map".into() } else { "synthetic clouds".into() };
            c.map = map.map(Arc::new);
            c.generation = 1;
        }
        s
    }

    /// Real-mode cloud map in effect now and its generation. Classic mode:
    /// none. Checks the cache file at most every `CLOUD_CHECK_SECS`.
    fn clouds_now(&self) -> (Option<Arc<CloudMap>>, u64) {
        if self.params.mode != Mode::Real {
            return (None, 0);
        }
        let mut c = self.clouds.lock().unwrap_or_else(|e| e.into_inner());
        let due = c.checked.map_or(true, |t| t.elapsed().as_secs() >= CLOUD_CHECK_SECS);
        if !c.fixed && due {
            let first = c.checked.is_none();
            c.checked = Some(Instant::now());
            let path = crate::clouds::cache_path();
            let stamp = path
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok().map(|t| (t, m.len())));
            let max_age = self.params.cloud_max_age;
            let age_h =
                stamp.and_then(|(t, _)| t.elapsed().ok()).map(|d| d.as_secs_f64() / 3600.0).unwrap_or(f64::INFINITY);
            let fresh = stamp.is_some() && age_h <= max_age;
            if first || stamp != c.stamp || (c.map.is_some() && !fresh) {
                c.stamp = stamp;
                let loaded = match (&path, fresh) {
                    (Some(p), true) => crate::clouds::load_cached(p, max_age).map(|(m, _)| m),
                    (Some(p), false) if stamp.is_some() => {
                        Err(format!("{} is {age_h:.1} h old (limit {max_age} h)", p.display()))
                    }
                    (Some(p), false) => {
                        Err(format!("no cloud map at {} (run `animated-space-background fetch-clouds`)", p.display()))
                    }
                    (None, _) => Err("neither XDG_CACHE_HOME nor HOME is set".into()),
                };
                let had = c.map.is_some();
                match loaded {
                    Ok(m) => {
                        c.status = format!("real clouds from {} ({age_h:.1} h old)", path.unwrap().display());
                        c.map = Some(Arc::new(m));
                        c.generation += 1;
                    }
                    Err(e) => {
                        c.status = format!("synthetic clouds: {e}");
                        c.map = None;
                        if had {
                            c.generation += 1;
                        }
                    }
                }
            }
        }
        (c.map.clone(), c.generation)
    }

    /// One line describing where real-mode clouds come from (for logs and
    /// `check`). Empty in classic mode.
    pub fn cloud_status(&self) -> String {
        if let Mode::Moment(_) = self.params.mode {
            return "synthetic clouds (no satellite data for that date)".into();
        }
        if self.params.mode != Mode::Real {
            return String::new();
        }
        self.clouds_now();
        self.clouds.lock().unwrap_or_else(|e| e.into_inner()).status.clone()
    }

    pub fn view(&self, t: f64) -> View {
        let p = &self.params;
        let dt = t - p.epoch;
        let period = (p.orbit_minutes * 60.0).max(60.0);
        let i = p.inclination.to_radians();
        let lat0 = p.latitude.to_radians();
        let (lat, lon, sky_lon) = if i.sin().abs() < 1e-6 {
            let lam = TAU * dt / period;
            (lat0, p.longitude.to_radians() + lam - TAU * dt / SIDEREAL_DAY, lam)
        } else {
            let u0 = (lat0.sin() / i.sin()).clamp(-1.0, 1.0).asin();
            let u = u0 + TAU * dt / period;
            let lam = |u: f64| (i.cos() * u.sin()).atan2(u.cos());
            let lat = (i.sin() * u.sin()).clamp(-1.0, 1.0).asin();
            let lon = p.longitude.to_radians() + (lam(u) - lam(u0)) - TAU * dt / SIDEREAL_DAY;
            (lat, lon, lam(u))
        };
        let earth = if dt == 0.0 {
            camera_basis(p.longitude, p.latitude)
        } else {
            camera_basis(wrap_deg(lon.to_degrees()), lat.to_degrees())
        };
        let sky = camera_basis(sky_lon.to_degrees(), lat.to_degrees());
        let (sun, moon_sun) = if p.mode.real_light() {
            // The real subsolar point, seen from the camera's position.
            let ta = p.mode.astro_time(t);
            let s = crate::astro::sun_vector(ta);
            let sun = unit([dot(s, earth.east), dot(s, earth.north), dot(s, earth.center)]);
            (sun, crate::astro::moon_light(&crate::astro::moon_phase(ta)))
        } else {
            let swing = p.sun_swing.to_radians() * (TAU * dt / period).sin();
            let sun = if swing == 0.0 { unit(SUN0) } else { unit(rotate_y(unit(SUN0), swing)) };
            (sun, sun)
        };

        let ph = TAU * dt / (period * p.moon_period_factor.max(0.1));
        let mx = 0.825 + 1.775 * ph.cos();
        let my = 1.08 - 0.32 * (-(mx / 0.9).powi(2)).exp() + 0.08 * ph.sin();
        let mz = -ph.sin();
        let moon_basis = camera_basis(8.0 * ph.sin(), 5.0 + 3.0 * ((0.7 * ph).cos() - 1.0));
        View { t, earth, sky, sun, moon_sun, moon_x: mx, moon_y: my, moon_z: mz, moon_basis, cloud_hours: dt / 3600.0 }
    }

    /// Moon placement in pixels for a layout, including the controls guard.
    pub fn moon_pos(&self, v: &View, l: &Layout) -> MoonPos {
        let r = l.mr * (1.0 + 0.06 * v.moon_z);
        let x = l.ex + v.moon_x * l.er;
        let mut y = l.ey - v.moon_y * l.er;
        if self.params.reserve_controls {
            y = guard_reserved(x, y, r, &l.reserved, l.er * 0.04);
        }
        // Keep at least most of the disk on screen.
        y = y.max(r * 0.6);
        MoonPos { x, y, r, in_front: v.moon_z > 0.0, basis: v.moon_basis }
    }

    /// Animated frame: foreground (Earth, atmosphere, Moon) evaluated at
    /// `t` quantised to `earth_step`, sky at `t`. Both are pure functions of
    /// time, so the result is too; the foreground is cached in `scratch`.
    pub fn grid(&self, l: &Layout, t: f64, scratch: &mut Scratch) -> (Grid, Counts) {
        if self.params.kind == Kind::Planet {
            return self.planet_grid(l, t, scratch);
        }
        let p = &self.params;
        let n = (l.cols * l.rows) as usize;
        let step = p.earth_step.max(0.0);
        let te = if step > 0.0 { (t / step).floor() * step } else { t };
        let (clouds, generation) = self.clouds_now();
        let key = FgKey { scene: self.id, layout: l.key(), t: te.to_bits(), clouds: generation };
        let fi = match scratch.fg.iter().position(|f| f.key == key) {
            Some(i) => i,
            None => {
                let (cells, counts) = self.foreground(l, te, clouds.as_deref());
                if scratch.fg.len() >= 8 {
                    scratch.fg.remove(0);
                }
                // Replace an older entry for the same layout, if any.
                scratch.fg.retain(|f| !(f.key.scene == key.scene && f.key.layout == key.layout));
                scratch.fg.push(Fg { key, cells, depth: Vec::new(), counts });
                scratch.fg.len() - 1
            }
        };

        scratch.sky.clear();
        scratch.sky.resize(n, Cell::EMPTY);
        scratch.star.clear();
        scratch.star.resize(n, false);
        let mut counts = Counts::default();
        let v = self.view(t);
        self.draw_sky(&v, l, scratch, &mut counts);

        let fg = &scratch.fg[fi];
        let mut g = Grid::new(l.cols, l.rows);
        for (i, out) in g.cells.iter_mut().enumerate() {
            let f = fg.cells[i];
            if f.glyph != 0 {
                *out = f;
            } else {
                let c = scratch.sky[i];
                *out = c;
            }
        }
        // Sky cells hidden behind the foreground do not count.
        let mut sky_stars = 0;
        let mut sky_mw = 0;
        for (i, c) in scratch.sky.iter().enumerate() {
            if fg.cells[i].glyph == 0 && !c.is_empty() {
                if scratch.star[i] {
                    sky_stars += 1;
                } else {
                    sky_mw += 1;
                }
            }
        }
        let moment = match p.mode {
            Mode::Moment(m) => m.visitor(),
            _ => None,
        };
        if let Some(visit) = visitors::visit_at(t, p.seed, p.epoch, p.visitors, moment) {
            // Occlusion follows the foreground as drawn (time `te`).
            let moon = self.moon_pos(&self.view(te), l);
            visitors::draw(&visit, t, v.sun, l, &moon, p.reserve_controls, &fg.cells, &mut g);
        }
        if p.mode == Mode::Phosphor {
            phosphor(&mut g);
        }
        counts.stars = sky_stars;
        counts.milky_way = sky_mw;
        counts.earth = fg.counts.earth;
        counts.atmosphere = fg.counts.atmosphere;
        counts.moon = fg.counts.moon;
        (g, counts)
    }

    /// Earth, atmosphere and Moon cells; glyph 0 marks "sky shows through".
    fn foreground(&self, l: &Layout, t: f64, clouds: Option<&CloudMap>) -> (Vec<Cell>, Counts) {
        let v = self.view(t);
        let p = &self.params;
        let mut counts = Counts::default();
        let moon = self.moon_pos(&v, l);
        let land = geo::land();
        let albedo = geo::moon();
        let shift_hours = v.cloud_hours;
        let drift = p.cloud_drift;
        let cloud_shift = move |lat: f64| -> f64 {
            if drift == 0.0 || shift_hours == 0.0 {
                return 0.0;
            }
            let w = smoothstep(15.0, 35.0, lat.abs());
            let rate = drift * (1.5 * w - (1.0 - w));
            (rate * shift_hours).rem_euclid(360.0)
        };
        let ein = EarthInputs {
            basis: v.earth,
            sun: v.sun,
            seed: p.seed,
            cloud_amount: p.cloud_amount,
            land,
            cloud_shift: &cloud_shift,
            real: p.mode.real_light().then(|| RealInputs {
                clouds,
                lights: geo::night_lights(),
                lights_gain: p.night_lights,
                cloud_scale: (p.cloud_amount / 0.8).clamp(0.0, 1.25),
                moonlight: crate::astro::moon_phase(p.mode.astro_time(t)).illuminated,
            }),
        };
        const NONE: Cell = Cell { glyph: 0, rgb: BG, boost: 0 };
        let mut cells = vec![NONE; (l.cols * l.rows) as usize];
        // Only rows/cols that can touch the Earth or Moon disks are visited.
        let reach_e = l.er * 1.03;
        let reach_m = moon.r * 1.01;
        let row_range = |cy: f64, r: f64| -> (u32, u32) {
            let a = ((cy - r - l.oy as f64) / l.ch as f64).floor().max(0.0) as u32;
            let b = (((cy + r - l.oy as f64) / l.ch as f64).ceil().max(0.0) as u32).min(l.rows);
            (a, b)
        };
        let (er0, er1) = row_range(l.ey, reach_e);
        let (mr0, mr1) = row_range(moon.y, reach_m);
        for row in er0.min(mr0)..er1.max(mr1) {
            for col in 0..l.cols {
                let (px, py) = l.cell_center(col, row);
                let u = (px - l.ex) / l.er;
                let vv = (l.ey - py) / l.er;
                let r2 = u * u + vv * vv;
                let mu = (px - moon.x) / moon.r;
                let mv = (moon.y - py) / moon.r;
                let mr2 = mu * mu + mv * mv;
                if r2 >= 1.025 * 1.025 && mr2 > 1.0 {
                    continue;
                }
                let jitter = hash_noise(col as i64, row as i64, p.seed + 900);
                let cell = if mr2 <= 1.0 && (moon.in_front || r2 >= 1.025 * 1.025) {
                    counts.moon += 1;
                    let nrm = [mu, mv, (1.0 - mr2).max(0.0).sqrt()];
                    let (gl, c) = earth::moon_cell(nrm, albedo, &moon.basis, v.moon_sun, jitter);
                    Cell::new(gl, quantize(c))
                } else if r2 <= 1.0 {
                    counts.earth += 1;
                    let nrm = [u, vv, (1.0 - r2).max(0.0).sqrt()];
                    let (gl, c, glint) = earth::earth_cell(nrm, &ein, jitter);
                    Cell { glyph: gl, rgb: quantize(c), boost: (glint * 255.0).round() as u8 }
                } else {
                    counts.atmosphere += 1;
                    let (gl, c, glow) = earth::atmosphere_cell(u, vv, v.sun);
                    let boost = smoothstep(0.55, 0.95, glow) * 150.0;
                    Cell { glyph: gl, rgb: quantize(c), boost: boost.round() as u8 }
                };
                cells[(row * l.cols + col) as usize] = cell;
            }
        }
        (cells, counts)
    }

    /// Planet scene: foreground (planet, rings, moons, station, aurorae) at
    /// `t` quantised to `earth_step` and cached; sky, ferry and comets at `t`.
    fn planet_grid(&self, l: &Layout, t: f64, scratch: &mut Scratch) -> (Grid, Counts) {
        let p = &self.params;
        let n = (l.cols * l.rows) as usize;
        let step = p.earth_step.max(0.0);
        let te = if step > 0.0 { (t / step).floor() * step } else { t };
        let (flares, generation) = self.flares_now();
        let key = FgKey { scene: self.id, layout: l.key(), t: te.to_bits(), clouds: generation };
        let fi = match scratch.fg.iter().position(|f| f.key == key) {
            Some(i) => i,
            None => {
                let ve = self.view(te);
                let aurora = crate::flares::activity(&flares, te, &p.flare_filter);
                let geo = planet::Geo::new(p, &ve, l, te, aurora);
                let mut counts = Counts::default();
                let (cells, depth) = planet::foreground(&geo, l, p.seed, &mut counts);
                if scratch.fg.len() >= 8 {
                    scratch.fg.remove(0);
                }
                scratch.fg.retain(|f| !(f.key.scene == key.scene && f.key.layout == key.layout));
                scratch.fg.push(Fg { key, cells, depth, counts });
                scratch.fg.len() - 1
            }
        };
        scratch.sky.clear();
        scratch.sky.resize(n, Cell::EMPTY);
        scratch.star.clear();
        scratch.star.resize(n, false);
        let mut counts = Counts::default();
        let v = self.view(t);
        self.draw_sky(&v, l, scratch, &mut counts);
        let fg = &scratch.fg[fi];
        let mut g = Grid::new(l.cols, l.rows);
        let (mut sky_stars, mut sky_mw) = (0, 0);
        for (i, out) in g.cells.iter_mut().enumerate() {
            let f = fg.cells[i];
            if f.glyph != 0 {
                *out = f;
            } else {
                *out = scratch.sky[i];
                if !out.is_empty() {
                    if scratch.star[i] {
                        sky_stars += 1;
                    } else {
                        sky_mw += 1;
                    }
                }
            }
        }
        let fc = fg.counts;
        counts = Counts { stars: sky_stars, milky_way: sky_mw, ..fc };
        planet::overlay(p, &v, l, t, &fg.cells, &fg.depth, &mut g, &mut counts);
        if p.visitors {
            santa::draw(t, p.seed, l, &mut g);
        }
        if p.mode == Mode::Phosphor {
            phosphor(&mut g);
        }
        (g, counts)
    }

    fn draw_sky(&self, v: &View, l: &Layout, s: &mut Scratch, counts: &mut Counts) {
        let p = &self.params;
        let dh = l.design.y1 - l.design.y0;
        let f = (dh / 2.0) / (p.sky_fov.to_radians() / 2.0).tan();
        let (cx, cy) = (l.width as f64 / 2.0, l.height as f64 / 2.0);
        let (cw, ch) = (l.cw as f64, l.ch as f64);
        let fade_margin = 3.0 * cw;
        let fade = |x: f64, y: f64| -> f64 {
            // The planet scene does not reserve the controls column yet
            // (owner question: cinnamon-screensaver's layout is unknown).
            if !p.reserve_controls || p.kind == Kind::Planet {
                return 1.0;
            }
            let r = &l.reserved;
            let d = (r.x0 - x).max(x - r.x1).max(r.y0 - y).max(y - r.y1);
            smoothstep(0.0, fade_margin, d)
        };
        let to_cell = |x: f64, y: f64| -> Option<usize> {
            let c = ((x - l.ox as f64) / cw).floor();
            let r = ((y - l.oy as f64) / ch).floor();
            if c < 0.0 || r < 0.0 || c >= l.cols as f64 || r >= l.rows as f64 {
                return None;
            }
            Some((r as u32 * l.cols + c as u32) as usize)
        };

        // Milky Way particles accumulate into per-cell density.
        if !self.milky.is_empty() {
            s.acc.clear();
            s.acc.resize(s.sky.len(), 0.0);
            for m in &self.milky {
                if let Some((x, y)) = sky::project(m.dir, v.sky.east, v.sky.north, v.sky.center, f, cx, cy) {
                    if let Some(i) = to_cell(x, y) {
                        s.acc[i] += m.weight * fade(x, y) as f32;
                    }
                }
            }
            let tint = mix(MUTED, PURPLE, 0.35);
            let k = p.milky_way.min(3.0);
            for (i, &a) in s.acc.iter().enumerate() {
                if a < 0.45 {
                    continue;
                }
                let gl = if a < 1.3 {
                    b'.'
                } else if a < 2.4 {
                    b','
                } else {
                    b':'
                };
                let amt = (0.07 + 0.045 * (a as f64).min(4.0)) * k.min(1.5);
                s.sky[i] = Cell::new(gl, quantize(mix(BG, tint, amt)));
                counts.milky_way += 1;
            }
        }

        let tw = p.twinkle.clamp(0.0, 2.0);
        for st in &self.stars {
            let Some((x, y)) = sky::project(st.dir, v.sky.east, v.sky.north, v.sky.center, f, cx, cy) else {
                continue;
            };
            let Some(i) = to_cell(x, y) else { continue };
            let fd = fade(x, y);
            if fd < 0.2 {
                continue;
            }
            let wave = (TAU * (v.t / st.period + st.phase)).sin();
            let b = clamp01(st.bright + tw * 0.09 * wave);
            let gl = if b < 0.76 {
                b'.'
            } else if b < 0.94 {
                b'+'
            } else {
                b'*'
            };
            let c = quantize(mix(BG, st.hue, (0.22 + b * 0.48) * fd));
            let boost = if b > 0.9 && tw > 0.0 { ((b - 0.9) / 0.1 * 255.0 * fd).min(255.0) as u8 } else { 0 };
            if s.star[i] {
                if luminance(c) <= luminance(s.sky[i].rgb) {
                    continue;
                }
            } else {
                counts.stars += 1;
                if !s.sky[i].is_empty() {
                    counts.milky_way -= 1;
                }
                s.star[i] = true;
            }
            s.sky[i] = Cell { glyph: gl, rgb: c, boost };
        }
    }

    /// The original static artwork (generate.py `build_scene`), reproduced
    /// exactly, including its Mersenne-Twister star field.
    pub fn static_grid(&self, l: &Layout) -> (Grid, Counts) {
        if self.params.kind == Kind::Planet {
            // No separate static artwork yet: the scene at its epoch.
            return self.grid(l, self.params.epoch, &mut Scratch::default());
        }
        let p = &self.params;
        let basis = camera_basis(p.longitude, p.latitude);
        let moon_basis = camera_basis(0.0, 5.0);
        let sun = unit(SUN0);
        let (w, h) = (l.width as f64, l.height as f64);
        let mut rng = PyRandom::new(p.seed as u32);
        let n_stars = ((l.cols * l.rows) as f64 * 0.0040).round_ties_even() as u32;
        let mut stars: std::collections::HashMap<(u32, u32), Cell> = Default::default();
        const HUES: [Rgb; 5] = [TEXT, SUBTEXT, PURPLE, CYAN, YELLOW];
        for _ in 0..n_stars {
            let col = rng.randbelow(l.cols);
            let row = rng.randbelow(l.rows);
            let (px, py) = l.cell_center(col, row);
            if w * 0.58 < px && px < w * 0.84 && h * 0.33 < py && py < h * 0.72 {
                continue;
            }
            let bright = rng.random();
            let gl = if bright < 0.76 {
                b'.'
            } else if bright < 0.94 {
                b'+'
            } else {
                b'*'
            };
            let hue = *rng.choice(&HUES);
            stars.insert((col, row), Cell::new(gl, mix(BG, hue, 0.22 + bright * 0.48)));
        }
        let no_shift = |_: f64| 0.0;
        let ein = EarthInputs {
            basis,
            sun,
            seed: p.seed,
            cloud_amount: p.cloud_amount,
            land: geo::land(),
            cloud_shift: &no_shift,
            real: None,
        };
        let albedo = geo::moon();
        let mut counts = Counts::default();
        let mut g = Grid::new(l.cols, l.rows);
        for row in 0..l.rows {
            for col in 0..l.cols {
                let (px, py) = l.cell_center(col, row);
                let (u, v) = ((px - l.ex) / l.er, (l.ey - py) / l.er);
                let r2 = u * u + v * v;
                let (mu, mv) = ((px - l.mx) / l.mr, (l.my - py) / l.mr);
                let mr2 = mu * mu + mv * mv;
                let jitter = hash_noise(col as i64, row as i64, p.seed + 900);
                let (gl, c) = if r2 <= 1.0 {
                    counts.earth += 1;
                    let (gl, c, _) = earth::earth_cell([u, v, (1.0 - r2).max(0.0).sqrt()], &ein, jitter);
                    (gl, c)
                } else if r2 < 1.025 * 1.025 {
                    counts.atmosphere += 1;
                    let (gl, c, _) = earth::atmosphere_cell(u, v, sun);
                    (gl, c)
                } else if mr2 <= 1.0 {
                    counts.moon += 1;
                    earth::moon_cell([mu, mv, (1.0 - mr2).max(0.0).sqrt()], albedo, &moon_basis, sun, jitter)
                } else if let Some(s) = stars.get(&(col, row)) {
                    counts.stars += 1;
                    (s.glyph, s.rgb)
                } else {
                    (b' ', BG)
                };
                g.set(col, row, Cell::new(gl, quantize(c)));
            }
        }
        debug_assert!(g.cells.iter().all(|c| ALPHABET.contains(&c.glyph)));
        (g, counts)
    }
}

/// Monochrome green, like a 1960s console: each cell keeps its brightness,
/// in the palette's green.
fn phosphor(g: &mut Grid) {
    let (lo, hi) = (luminance(BG) as f64, luminance(BRIGHT) as f64);
    for c in g.cells.iter_mut().filter(|c| !c.is_empty()) {
        let k = ((luminance(c.rgb) as f64 - lo) / (hi - lo)).clamp(0.0, 1.0);
        c.rgb = quantize(mix(BG, GREEN, (k.powf(0.75) * 1.15).min(1.0)));
    }
}

#[inline]
fn luminance(c: Rgb) -> u32 {
    c[0] as u32 * 2 + c[1] as u32 * 5 + c[2] as u32
}

#[inline]
fn wrap_deg(d: f64) -> f64 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}

/// Lift a disk (pixel coords, y down) above a reserved rectangle when it
/// would overlap it, ramping smoothly as it approaches horizontally.
pub fn guard_reserved(x: f64, y: f64, r: f64, box_: &Rect, margin: f64) -> f64 {
    let overlap_x = (x + r - box_.x0).min(box_.x1 - (x - r));
    let s = smoothstep(-r * 0.8, 0.0, overlap_x + margin);
    if s <= 0.0 || y - r > box_.y1 + margin {
        return y;
    }
    let need = (y + r + margin - box_.y0).max(0.0);
    y - s * need
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_at_epoch_is_original() {
        let s = Scene::new(SceneParams::earth());
        let v = s.view(DEFAULT_EPOCH);
        let b = camera_basis(-30.0, 20.0);
        assert_eq!(v.earth.center, b.center);
        assert_eq!(v.sun, unit(SUN0));
    }

    #[test]
    fn ground_track_respects_inclination() {
        let s = Scene::new(SceneParams::earth());
        for k in 0..200 {
            let v = s.view(DEFAULT_EPOCH + k as f64 * 61.0);
            let lat = v.earth.center[2].asin().to_degrees();
            assert!(lat.abs() <= 51.6 + 1e-6);
        }
    }

    #[test]
    fn sun_never_behind_disk() {
        let s = Scene::new(SceneParams::earth());
        for k in 0..400 {
            let v = s.view(DEFAULT_EPOCH + k as f64 * 23.0);
            // Visible hemisphere is z > 0; sun must light part of it well.
            assert!(v.sun[2] > 0.0, "sun z={}", v.sun[2]);
        }
    }
}

#[cfg(test)]
mod matrix_tests {
    use super::*;
    use crate::font::{resolve_font, Atlas};
    use crate::scene::layout::font_px_for;

    const SIZES: &[(u32, u32)] = &[
        (1280, 720),
        (1366, 768),
        (1920, 1080),
        (1920, 1200),
        (2560, 1080),
        (2560, 1440),
        (2560, 1600),
        (3440, 1440),
        (3840, 1600),
        (3840, 2160),
        (5120, 1440),
        (5120, 2880),
        (7680, 4320),
        (1080, 1920),
        (2160, 3840),
        (15360, 8640),
    ];

    fn layout(w: u32, h: u32) -> Option<Layout> {
        let font = resolve_font(None).ok()?;
        let a = Atlas::new(&font, font_px_for(w, h, 1.0)).ok()?;
        Some(Layout::new(w, h, &a).unwrap())
    }

    #[test]
    fn moon_never_enters_reserved_column() {
        let s = Scene::new(SceneParams::earth());
        let period = s.params.orbit_minutes * 60.0 * s.params.moon_period_factor;
        for &(w, h) in SIZES {
            let Some(l) = layout(w, h) else { return };
            for k in 0..720 {
                let v = s.view(DEFAULT_EPOCH + period * k as f64 / 720.0);
                let m = s.moon_pos(&v, &l);
                let r = &l.reserved;
                let qx = m.x.clamp(r.x0, r.x1);
                let qy = m.y.clamp(r.y0, r.y1);
                let d = ((m.x - qx).powi(2) + (m.y - qy).powi(2)).sqrt();
                assert!(d >= m.r, "{w}x{h} k={k}: moon ({:.0},{:.0}) r={:.0} touches reserved box", m.x, m.y, m.r);
                assert!(m.y - m.r * 0.6 >= -0.5, "{w}x{h}: moon too far above the top edge");
            }
        }
    }

    #[test]
    fn every_size_renders_and_keeps_proportions() {
        let s = Scene::new(SceneParams::earth());
        let mut scratch = Scratch::default();
        for &(w, h) in SIZES {
            let Some(l) = layout(w, h) else { return };
            let (g, counts) = s.grid(&l, DEFAULT_EPOCH + 1234.0, &mut scratch);
            assert_eq!(g.cells.len(), (l.cols * l.rows) as usize);
            assert!(counts.earth > 0 && counts.atmosphere > 0, "{w}x{h}");
            assert!((l.mr / l.er - 0.273).abs() < 1e-9);
            assert!(l.ex - l.er > -1.0 && l.ey + l.er <= h as f64 + 1.0, "{w}x{h}: Earth off screen");
        }
    }

    fn real() -> SceneParams {
        SceneParams { mode: Mode::Real, ..SceneParams::earth() }
    }

    #[test]
    fn real_sun_is_the_subsolar_point_seen_from_the_camera() {
        let sc = Scene::with_cloud_map(real(), None);
        for k in 0..12 {
            let t = DEFAULT_EPOCH + k as f64 * 7_777.0;
            let v = sc.view(t);
            // The camera looks at earth.center: its sun elevation is
            // dot(center, sun) in the Earth frame, i.e. v.sun[2].
            let s = crate::astro::sun_vector(t);
            assert!((dot(v.earth.center, s) - v.sun[2]).abs() < 1e-9);
            assert!((dot(v.sun, v.sun) - 1.0).abs() < 1e-9);
            assert_eq!(v.moon_sun, crate::astro::moon_light(&crate::astro::moon_phase(t)));
        }
    }

    #[test]
    fn real_mode_without_a_cloud_map_says_why() {
        let dir = std::env::temp_dir().join(format!("qe-nocache-{}", std::process::id()));
        // Point the cache somewhere empty for this check only.
        std::env::set_var("XDG_CACHE_HOME", &dir);
        let st = Scene::new(real()).cloud_status();
        std::env::remove_var("XDG_CACHE_HOME");
        assert!(st.starts_with("synthetic clouds: no cloud map at"), "{st:?}");
    }

    #[test]
    fn classic_ignores_real_inputs() {
        let sc = Scene::new(SceneParams::earth());
        let v = sc.view(DEFAULT_EPOCH + 1234.0);
        assert_eq!(v.moon_sun, v.sun);
        assert!(sc.cloud_status().is_empty());
        assert_eq!(sc.clouds_now().1, 0);
    }

    #[test]
    fn real_night_side_shows_city_lights() {
        let Some(l) = layout(1280, 720) else { return };
        let sc = Scene::with_cloud_map(real(), None);
        // Over one orbit the camera passes the night side above land with
        // cities; city lights are the only cells in the Quasar yellow/orange.
        let lit = mix(YELLOW, ORANGE, 0.30);
        let mut best = 0;
        for k in 0..46 {
            let t = DEFAULT_EPOCH + k as f64 * 120.0;
            if sc.view(t).sun[2] > -0.3 {
                continue;
            }
            let (g, _) = sc.grid(&l, t, &mut Scratch::default());
            let n = g
                .cells
                .iter()
                .filter(|c| c.glyph != 0 && c.rgb[0] > c.rgb[2] + 40 && (c.rgb[0] as i32 - lit[0] as i32).abs() < 90)
                .count();
            best = best.max(n);
        }
        assert!(best >= 5, "no city lights on the night side ({best})");
    }

    #[test]
    fn real_cloud_map_changes_the_picture() {
        let Some(l) = layout(1280, 720) else { return };
        let n = 720 * 360;
        let map = |f: u8| CloudMap { width: 720, height: 360, frac: vec![f; n], valid: vec![255; n] };
        let overcast = Scene::with_cloud_map(real(), Some(map(255)));
        // A daytime instant: the sun well up over the camera's ground point.
        let t = (0..46).map(|k| DEFAULT_EPOCH + k as f64 * 120.0).find(|&t| overcast.view(t).sun[2] > 0.6).unwrap();
        let clear = Scene::with_cloud_map(real(), Some(map(0)));
        let (a, _) = overcast.grid(&l, t, &mut Scratch::default());
        let (b, _) = clear.grid(&l, t, &mut Scratch::default());
        let total = |g: &Grid| g.cells.iter().filter(|c| c.glyph != 0).map(|c| luminance(c.rgb) as u64).sum::<u64>();
        let changed = a.cells.iter().zip(&b.cells).filter(|(x, y)| x != y).count();
        assert!(changed > 1000, "only {changed} cells differ");
        assert!(total(&a) > total(&b) * 11 / 10, "overcast {} clear {}", total(&a), total(&b));
    }

    #[test]
    fn hidden_modes_parse_and_round_trip() {
        for name in ["classic", "real", "phosphor", "sputnik", "gagarin", "earthrise", "apollo11", "bluemarble"] {
            let m: Mode = name.parse().unwrap();
            assert_eq!(m.as_str(), name);
        }
        // The error message keeps the hidden values hidden.
        assert_eq!("nope".parse::<Mode>().unwrap_err(), "mode \"nope\" must be classic or real");
        let c = crate::config::Config::parse("mode = \"apollo11\"").unwrap();
        assert_eq!(c.mode, Mode::Moment(Moment::Apollo11));
    }

    #[test]
    fn moments_replay_their_day_continuously() {
        for m in Moment::ALL {
            let mode = Mode::Moment(m);
            // Every day at the moment's UTC time of day, it is exactly the moment.
            let t = m.time() + 20_000.0 * 86_400.0;
            assert_eq!(mode.astro_time(t), m.time());
            // Always within that day, so the sun is that day's.
            for k in 0..48 {
                let ta = mode.astro_time(DEFAULT_EPOCH + k as f64 * 1800.0);
                assert!(ta >= m.time() && ta < m.time() + 86_400.0);
            }
            // Across the daily wrap the sun direction barely moves.
            let a = crate::astro::sun_vector(mode.astro_time(t - 1.0));
            let b = crate::astro::sun_vector(mode.astro_time(t));
            assert!(dot(a, b) > 0.9999, "{m:?}: sun jumps at the daily wrap");
        }
        let sc =
            Scene::with_cloud_map(SceneParams { mode: Mode::Moment(Moment::Sputnik), ..SceneParams::earth() }, None);
        assert!(sc.cloud_status().starts_with("synthetic clouds"));
        // Classic and real are untouched.
        assert_eq!(Mode::Classic.astro_time(123.0), 123.0);
        assert_eq!(Mode::Real.astro_time(123.0), 123.0);
    }

    #[test]
    fn phosphor_is_monochrome_green() {
        let Some(l) = layout(1280, 720) else { return };
        let sc = Scene::new(SceneParams { mode: Mode::Phosphor, ..SceneParams::earth() });
        let (g, _) = sc.grid(&l, DEFAULT_EPOCH + 4321.0, &mut Scratch::default());
        let greens: std::collections::HashSet<Rgb> =
            (0..=200_000).map(|k| quantize(mix(BG, GREEN, k as f64 / 200_000.0))).collect();
        let lit = g.cells.iter().filter(|c| !c.is_empty()).collect::<Vec<_>>();
        assert!(lit.len() > 1000);
        assert!(lit.iter().all(|c| greens.contains(&c.rgb)), "a cell left the BG-to-GREEN ramp");
    }

    #[test]
    fn visitors_draw_small_and_outside_the_controls_column() {
        let Some(l) = layout(1920, 1080) else { return };
        let on = Scene::new(SceneParams::earth());
        let off = Scene::new(SceneParams { visitors: false, ..SceneParams::earth() });
        let mut seen = std::collections::HashSet::new();
        let mut t = DEFAULT_EPOCH + 86_400.0;
        while seen.len() < visitors::KINDS.len() && t < DEFAULT_EPOCH + 200.0 * 86_400.0 {
            match visitors::visit_at(t, on.params.seed, on.params.epoch, true, None) {
                Some(v) if !seen.contains(&format!("{:?}", v.kind)) => {
                    seen.insert(format!("{:?}", v.kind));
                    // Sample a few points of the pass.
                    for f in [0.2, 0.5, 0.8] {
                        let tt = v.start + v.dur * f;
                        let (a, _) = on.grid(&l, tt, &mut Scratch::default());
                        let (b, _) = off.grid(&l, tt, &mut Scratch::default());
                        let diff: Vec<usize> = (0..a.cells.len()).filter(|&i| a.cells[i] != b.cells[i]).collect();
                        assert!(diff.len() <= 60, "{:?}: {} cells changed", v.kind, diff.len());
                        for i in diff {
                            let c = a.cells[i];
                            assert!(ALPHABET.contains(&c.glyph), "{:?}: glyph {:?}", v.kind, c.glyph as char);
                            let (px, py) = l.cell_center(i as u32 % l.cols, i as u32 / l.cols);
                            let r = &l.reserved;
                            assert!(
                                !(px > r.x0 && px < r.x1 && py > r.y0 && py < r.y1),
                                "{:?} in the controls column",
                                v.kind
                            );
                        }
                    }
                    t = v.start + v.dur;
                }
                _ => t += 20.0,
            }
        }
        assert_eq!(seen.len(), visitors::KINDS.len(), "kinds seen: {seen:?}");
    }

    #[test]
    fn deterministic() {
        let Some(l) = layout(1920, 1080) else { return };
        let a = Scene::new(SceneParams::earth()).grid(&l, DEFAULT_EPOCH + 999.5, &mut Scratch::default());
        let b = Scene::new(SceneParams::earth()).grid(&l, DEFAULT_EPOCH + 999.5, &mut Scratch::default());
        assert_eq!(a, b);
    }

    #[test]
    fn damage_per_tick_is_small() {
        let Some(l) = layout(3840, 2160) else { return };
        let s = Scene::new(SceneParams::earth());
        let mut scratch = Scratch::default();
        let mut prev = s.grid(&l, DEFAULT_EPOCH, &mut scratch).0;
        let mut changed = Vec::new();
        for k in 1..=120 {
            let g = s.grid(&l, DEFAULT_EPOCH + k as f64 * 0.5, &mut scratch).0;
            changed.push(g.diff(&prev, true).len());
            prev = g;
        }
        changed.sort_unstable();
        let median = changed[changed.len() / 2];
        let total = (l.cols * l.rows) as usize;
        eprintln!("changed cells per 2 Hz tick: median {median} of {total}, max {}", changed.last().unwrap());
        assert!(median * 20 < total, "median damage {median} >= 5% of {total}");
    }
}

#[cfg(test)]
mod planet_tests {
    use super::*;
    use crate::font::{resolve_font, Atlas};
    use crate::scene::layout::font_px_for;

    fn layout(w: u32, h: u32) -> Option<Layout> {
        let font = resolve_font(None).ok()?;
        let a = Atlas::new(&font, font_px_for(w, h, 1.0)).ok()?;
        Some(Layout::new(w, h, &a).unwrap())
    }

    fn planet(station: bool) -> SceneParams {
        SceneParams { station, ..SceneParams::default() }
    }

    #[test]
    fn default_is_the_planet_and_static_parity_stays_earth() {
        assert_eq!(SceneParams::default().kind, Kind::Planet);
        assert_eq!(SceneParams::earth().kind, Kind::Earth);
        assert!(!SceneParams::default().station, "the station is behind a flag");
    }

    #[test]
    fn deterministic_and_glyphs_from_the_ramp() {
        let Some(l) = layout(1920, 1080) else { return };
        let t = DEFAULT_EPOCH + 12_345.5;
        let a = Scene::with_flares(planet(true), vec![]).grid(&l, t, &mut Scratch::default());
        let b = Scene::with_flares(planet(true), vec![]).grid(&l, t, &mut Scratch::default());
        assert_eq!(a, b);
        assert!(a.0.cells.iter().all(|c| ALPHABET.contains(&c.glyph)));
        // The planet takes most of the display.
        assert!(a.1.earth + a.1.rings > (l.cols * l.rows) / 3, "{:?}", a.1);
    }

    #[test]
    fn every_size_renders() {
        let s = Scene::with_flares(planet(true), vec![]);
        let mut scratch = Scratch::default();
        for &(w, h) in &[(1280, 720), (1920, 1200), (3440, 1440), (1080, 1920), (7680, 4320)] {
            let Some(l) = layout(w, h) else { return };
            let (g, c) = s.grid(&l, DEFAULT_EPOCH + 999.0, &mut scratch);
            assert_eq!(g.cells.len(), (l.cols * l.rows) as usize);
            assert!(c.earth > 0 && c.rings > 0 && c.station > 0, "{w}x{h}: {c:?}");
        }
    }

    #[test]
    fn flares_draw_aurorae_only_while_active() {
        let Some(l) = layout(1920, 1080) else { return };
        let t = DEFAULT_EPOCH + 5_000.0;
        let x = crate::flares::Flare {
            id: "x".into(),
            begin: t - 1800.0,
            peak: t - 1700.0,
            submitted: t - 1600.0,
            flux: 2e-4,
            lon: Some(-10.0),
        };
        let quiet = Scene::with_flares(planet(false), vec![]).grid(&l, t, &mut Scratch::default());
        let storm = Scene::with_flares(planet(false), vec![x.clone()]).grid(&l, t, &mut Scratch::default());
        let later = Scene::with_flares(planet(false), vec![x]).grid(&l, t + 86_400.0, &mut Scratch::default());
        assert_eq!(quiet.1.aurora, 0);
        assert_eq!(later.1.aurora, 0);
        assert!(storm.1.aurora > 200, "{:?}", storm.1);
        // Bright: some cells are clearly green or pink.
        let vivid = storm
            .0
            .cells
            .iter()
            .filter(|c| (c.rgb[1] > c.rgb[2] + 20 && c.rgb[1] > c.rgb[0] + 10) || (c.rgb[0] > c.rgb[1] + 40))
            .count();
        assert!(vivid > 100, "only {vivid} vivid cells");
    }

    #[test]
    fn ferry_and_comets_change_few_cells() {
        let Some(l) = layout(1920, 1080) else { return };
        let seed = SceneParams::default().seed;
        let day = (DEFAULT_EPOCH / 86_400.0) as i64 + 3;
        let v = planet::ferry_visits(day, seed)[0];
        let on = Scene::with_flares(planet(true), vec![]);
        let off = Scene::with_flares(SceneParams { comets: false, ..planet(true) }, vec![]);
        // Mid-approach the ferry is drawn; it touches only a small area.
        let t = v.arrive + 150.0;
        let a = on.grid(&l, t, &mut Scratch::default()).0;
        let b = off.grid(&l, t, &mut Scratch::default()).0;
        let busy = planet::comet_at(t, seed).is_some();
        let diff = a.cells.iter().zip(&b.cells).filter(|(x, y)| x != y).count();
        assert!(busy || diff == 0, "comets off changed {diff} cells without a comet");
    }

    #[test]
    fn damage_per_tick_is_small() {
        let Some(l) = layout(3840, 2160) else { return };
        let s = Scene::with_flares(planet(true), vec![]);
        let mut scratch = Scratch::default();
        let mut prev = s.grid(&l, DEFAULT_EPOCH, &mut scratch).0;
        let mut changed = Vec::new();
        for k in 1..=120 {
            let g = s.grid(&l, DEFAULT_EPOCH + k as f64 * 0.5, &mut scratch).0;
            changed.push(g.diff(&prev, true).len());
            prev = g;
        }
        changed.sort_unstable();
        let median = changed[changed.len() / 2];
        assert!(median * 20 < (l.cols * l.rows) as usize, "median damage {median}");
    }
}
