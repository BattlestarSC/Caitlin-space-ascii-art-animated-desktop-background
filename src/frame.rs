//! Shared one-shot frame helpers used by `render`, `frame` and the daemon's
//! static-refresh fallback.

use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::font::Atlas;
use crate::raster::{self, Canvas};
use crate::scene::layout::{font_px_for, Layout};
use crate::scene::{Scene, Scratch};

pub struct Prepared {
    pub atlas: Atlas,
    pub layout: Layout,
}

pub fn prepare(
    font: &Path,
    width: u32,
    height: u32,
    font_scale: f64,
    font_px: Option<u32>,
) -> Result<Prepared, String> {
    let px = font_px.unwrap_or_else(|| font_px_for(width, height, font_scale));
    let atlas = Atlas::new(font, px)?;
    let layout = Layout::new(width, height, &atlas)?;
    Ok(Prepared { atlas, layout })
}

/// Render the animated scene at time `t` to an XRGB8888 pixel buffer.
pub fn render_pixels(scene: &Scene, p: &Prepared, t: f64) -> Vec<u32> {
    let (w, h) = (p.layout.width, p.layout.height);
    let (grid, _) = scene.grid(&p.layout, t, &mut Scratch::default());
    let mut px = vec![0u32; (w as usize) * (h as usize)];
    raster::render_full(&grid, &p.layout, &p.atlas, &mut Canvas { width: w, height: h, stride: w, px: &mut px });
    px
}

pub fn parse_size(s: &str) -> Result<(u32, u32), String> {
    let (w, h) = s.split_once(['x', 'X']).ok_or_else(|| format!("size {s:?} must look like 3840x2160"))?;
    let w: u32 = w.trim().parse().map_err(|_| format!("bad width in {s:?}"))?;
    let h: u32 = h.trim().parse().map_err(|_| format!("bad height in {s:?}"))?;
    check_size(w, h)?;
    Ok((w, h))
}

pub fn check_size(w: u32, h: u32) -> Result<(), String> {
    if !(320..=15360).contains(&w) || !(200..=15360).contains(&h) || (w as u64 * h as u64) > 15360 * 8640 {
        return Err(format!("{w}x{h} is outside the supported range (320x200 .. 15360x8640)"));
    }
    Ok(())
}

/// Write a PNG for hyprlock's `reload_cmd` and return its path. Two files
/// alternate (…-a.png / …-b.png) so hyprlock always sees a changed path and
/// never reads a file that is being replaced.
pub fn write_frame_png(
    cfg: &Config,
    scene: &Scene,
    w: u32,
    h: u32,
    t: f64,
    out: Option<PathBuf>,
) -> Result<PathBuf, String> {
    let font = crate::font::resolve_font(cfg.font.as_deref())?;
    let p = prepare(&font, w, h, cfg.font_scale, None)?;
    let px = render_pixels(scene, &p, t);
    let png = crate::export::encode_png(w, h, &px, w, true);
    let path = match out {
        Some(p) => p,
        None => {
            let dir = crate::config::runtime_dir()?;
            let a = dir.join(format!("frame-{w}x{h}-a.png"));
            let b = dir.join(format!("frame-{w}x{h}-b.png"));
            let mtime = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
            // Overwrite whichever is older (or missing).
            match (mtime(&a), mtime(&b)) {
                (None, _) => a,
                (Some(_), None) => b,
                (Some(ta), Some(tb)) => {
                    if ta <= tb {
                        a
                    } else {
                        b
                    }
                }
            }
        }
    };
    crate::export::write_atomic(&path, &png).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Size used when no output can be listed and no frame exists yet.
pub const DEFAULT_SIZE: (u32, u32) = (3840, 2160);

/// The frame size for a lock background shared by every monitor: the
/// largest output by pixel area (pixel-exact there; hyprlock scales and
/// centre-crops it on the others). Ties prefer landscape, then list order.
pub fn pick_size(sizes: &[(u32, u32)]) -> Option<(u32, u32)> {
    let mut best: Option<(u32, u32)> = None;
    for &(w, h) in sizes.iter().filter(|&&(w, h)| check_size(w, h).is_ok()) {
        let key = |(w, h): (u32, u32)| (w as u64 * h as u64, w >= h);
        if best.map_or(true, |b| key((w, h)) > key(b)) {
            best = Some((w, h));
        }
    }
    best
}

fn runtime_frames_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(|rt| PathBuf::from(rt).join("animated-space-background"))
}

fn data_frames_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .map(|d| d.join("animated-space-background"))
}

/// `frame --size auto`: the largest connected output (hyprlock runs
/// `reload_cmd` with the session's WAYLAND_DISPLAY), else the size of the
/// newest frame on disk, else `DEFAULT_SIZE`.
pub fn auto_size() -> (u32, u32) {
    if let Ok(outs) = crate::wayland::list_outputs() {
        let sizes: Vec<(u32, u32)> = outs.iter().map(|o| (o.width, o.height)).collect();
        if let Some(s) = pick_size(&sizes) {
            return s;
        }
    }
    newest_runtime_frame(None).and_then(|p| size_from_frame_name(&p)).unwrap_or(DEFAULT_SIZE)
}

/// `frame-WxH-a.png` -> (W, H).
fn size_from_frame_name(p: &Path) -> Option<(u32, u32)> {
    let stem = p.file_name()?.to_str()?.strip_prefix("frame-")?.strip_suffix(".png")?;
    let (size, _) = stem.rsplit_once('-')?;
    parse_size(size).ok()
}

/// Newest `frame-WxH-{a,b}.png` in the runtime dir (for one size, or any).
fn newest_runtime_frame(size: Option<(u32, u32)>) -> Option<PathBuf> {
    let d = runtime_frames_dir()?;
    let entries = std::fs::read_dir(&d).ok()?;
    entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| match (size, size_from_frame_name(p)) {
            (Some(want), Some(have)) => want == have,
            (None, Some(_)) => true,
            _ => false,
        })
        .filter_map(|p| std::fs::metadata(&p).and_then(|m| m.modified()).ok().map(|t| (t, p)))
        .max()
        .map(|(_, p)| p)
}

/// hyprlock runs `reload_cmd` once per output each cycle. If a frame of this
/// size was already rendered during the current animation tick (starting at
/// `tick_start`, UNIX seconds), reuse it instead of rendering again.
pub fn frame_from_this_tick(w: u32, h: u32, tick_start: f64) -> Option<PathBuf> {
    let p = newest_runtime_frame(Some((w, h)))?;
    let m = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
    let secs = m.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64();
    (secs >= tick_start).then_some(p)
}

/// How often the lock background gets a new frame, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct LockRate {
    pub interval: f64,
    pub reason: String,
}

/// The `[lock]` policy: `fps` while on mains power (or a desktop) and the
/// 1-minute load is below `load_factor` × cores; `slow_interval` otherwise.
pub fn lock_rate(lock: &crate::config::LockConfig, on_battery: bool, load: Option<f64>, cores: usize) -> LockRate {
    let slow = |why: String| LockRate { interval: lock.slow_interval, reason: why };
    if !lock.adaptive {
        return slow("adaptive refresh is off".into());
    }
    if on_battery {
        return slow("on battery".into());
    }
    let limit = lock.load_factor * cores.max(1) as f64;
    match load {
        None => slow("load average unavailable".into()),
        Some(l) if l >= limit => slow(format!("load {l:.2} >= {} × {cores} cores", lock.load_factor)),
        Some(l) => LockRate {
            interval: 1.0 / lock.fps,
            reason: format!("on mains power, load {l:.2} < {} × {cores} cores", lock.load_factor),
        },
    }
}

/// The lock rate right now on this machine.
pub fn current_lock_rate(lock: &crate::config::LockConfig) -> LockRate {
    lock_rate(lock, crate::power::on_battery(), crate::power::load_1m(), crate::power::cpu_count())
}

/// hyprlock's reload_cmd gate: the newest `w`x`h` frame on disk if it is
/// younger than `interval`. hyprlock then sees the same path and mtime and
/// keeps its texture, so a gated call costs a process start and the output
/// query, not a render. Per size, so a dock change gets a correctly sized
/// frame at once. 0.4 s of slack (at most 40 % of the interval) absorbs
/// render time, so "once per second" does not slip to every other call.
pub fn frame_within(w: u32, h: u32, interval: f64) -> Option<PathBuf> {
    let p = newest_runtime_frame(Some((w, h)))?;
    let age = std::fs::metadata(&p).ok()?.modified().ok()?.elapsed().ok()?.as_secs_f64();
    let slack = (interval * 0.4).min(0.4);
    (age + slack < interval).then_some(p)
}

/// The persistent first lock frame written by `hyprlock-config`.
pub fn first_frame_path() -> Result<PathBuf, String> {
    Ok(crate::config::data_dir()?.join("lock.png"))
}

/// The newest frame already on disk for `w`x`h`: the alternating runtime
/// frames, else the persistent first frame written by `hyprlock-config`.
/// Used when rendering fails inside hyprlock's `reload_cmd`, so the lock
/// keeps a picture. Does not create directories.
pub fn last_good_frame(w: u32, h: u32) -> Option<PathBuf> {
    if let Some(p) = newest_runtime_frame(Some((w, h))) {
        return Some(p);
    }
    let data = data_frames_dir()?;
    [data.join("lock.png"), data.join(format!("lock-{w}x{h}.png"))].into_iter().find(|p| p.is_file())
}

/// Append one line to `$XDG_RUNTIME_DIR/animated-space-background/frame.log` (0600, no
/// symlink following, reset once it passes 64 KiB). hyprlock only keeps a
/// `reload_cmd`'s stderr in its own log, which users rarely see.
pub fn log_failure(msg: &str) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) else { return };
    let dir = PathBuf::from(rt).join("animated-space-background");
    if !dir.is_dir() {
        return;
    }
    let p = dir.join("frame.log");
    let reset = std::fs::symlink_metadata(&p).is_ok_and(|m| m.len() > 64 * 1024);
    let f = std::fs::OpenOptions::new()
        .create(true)
        .append(!reset)
        .write(true)
        .truncate(reset)
        .mode(0o600)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(&p);
    if let Ok(mut f) = f {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = writeln!(f, "{t} {}", msg.replace('\n', " "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_largest_output() {
        assert_eq!(pick_size(&[(1920, 1200), (3840, 2160)]), Some((3840, 2160)));
        assert_eq!(pick_size(&[(3840, 2160), (1920, 1200)]), Some((3840, 2160)));
        assert_eq!(pick_size(&[(1920, 1200)]), Some((1920, 1200)));
        // equal area: landscape wins over portrait
        assert_eq!(pick_size(&[(1440, 2560), (2560, 1440)]), Some((2560, 1440)));
        assert_eq!(pick_size(&[(2560, 1440), (1440, 2560)]), Some((2560, 1440)));
        // nothing usable (no outputs, or a bogus size)
        assert_eq!(pick_size(&[]), None);
        assert_eq!(pick_size(&[(0, 0)]), None);
    }

    #[test]
    fn lock_rate_policy() {
        use crate::config::LockConfig;
        let l = LockConfig::default();
        // desktop / on AC, idle: fast (1 FPS)
        let r = lock_rate(&l, false, Some(0.5), 8);
        assert_eq!(r.interval, 1.0);
        assert!(r.reason.contains("load 0.50 < 0.25 × 8"), "{}", r.reason);
        // busy: 2.0 >= 0.25 × 8
        assert_eq!(lock_rate(&l, false, Some(2.0), 8).interval, 10.0);
        // on battery, however idle
        assert_eq!(lock_rate(&l, true, Some(0.0), 8).reason, "on battery");
        // no /proc/loadavg: stay slow
        assert_eq!(lock_rate(&l, false, None, 8).interval, 10.0);
        // configurable
        let custom = LockConfig { fps: 0.5, load_factor: 1.0, slow_interval: 30.0, adaptive: true };
        assert_eq!(lock_rate(&custom, false, Some(3.9), 4).interval, 2.0);
        assert_eq!(lock_rate(&custom, false, Some(4.0), 4).interval, 30.0);
        let off = LockConfig { adaptive: false, ..LockConfig::default() };
        assert_eq!(lock_rate(&off, false, Some(0.0), 8).interval, 10.0);
    }

    #[test]
    fn frame_names_carry_their_size() {
        assert_eq!(size_from_frame_name(Path::new("/r/frame-1920x1200-a.png")), Some((1920, 1200)));
        assert_eq!(size_from_frame_name(Path::new("/r/frame-3840x2160-b.png")), Some((3840, 2160)));
        assert_eq!(size_from_frame_name(Path::new("/r/frame.log")), None);
        assert_eq!(size_from_frame_name(Path::new("/r/lock.png")), None);
    }
}
