//! animated-space-background: animated ASCII Earth/Moon wallpaper in the Quasar palette.

mod astro;
mod cinnamon;
mod clouds;
mod config;
mod export;
mod flares;
mod font;
mod frame;
mod geo;
mod gnome;
mod grid;
mod gridexport;
mod hyprlock;
mod kconfig;
mod kde;
mod noise;
mod palette;
mod power;
mod pyrand;
mod raster;
mod scene;
mod session;
mod setup;
mod sha256;
mod term;
mod wayland;
mod x11;

#[cfg(test)]
mod man_tests;
#[cfg(test)]
mod version_tests;

use std::path::PathBuf;
use std::process::ExitCode;

use config::Config;
use font::Atlas;
use raster::Canvas;
use scene::layout::{font_px_for, Layout};
use scene::{Scene, Scratch};

const USAGE: &str = "\
animated-space-background — animated ASCII wallpaper: a blue ringed planet (Quasar palette)

USAGE:
    animated-space-background <COMMAND> [OPTIONS]

COMMANDS:
    render      Write PNG/TXT/ANSI/HTML/JSON for one frame
    frame       Write one PNG for hyprlock and print its path (reload_cmd)
    term        Animate in a 24-bit colour terminal (Ctrl-C to quit)
    run         Run the animated wallpaper (the daemon)
    enable      Turn the wallpaper on for this desktop (Cinnamon, GNOME, Plasma,
                Hyprland). It asks about the sunlight and the ring station; on
                Cinnamon (Linux Mint) also the solar-flare download and, on X11,
                the default session;
                on KDE and GNOME also the lock screen, the idle timeouts and the
                login screen (GNOME: only with --greeter)
    disable     Turn it off again and stop the daemon (KDE, GNOME: restore the
                backed-up settings, keeping changes made since)
    screensaver Full-screen animation until input (for hypridle)
    outputs     List monitors (connector, pixel size, scale)
    hyprlock-config  Print the hyprlock background block for every monitor
                     (--write to save it)
    mode        Show or switch the version: `mode classic`, `mode real`, `mode toggle`
                (updates config.toml and running wallpapers)
    check       Validate the configuration and font, print what would run
    fetch-clouds  Download the current real cloud cover (Earth scene, --mode real;
                  run hourly by the animated-space-background-clouds systemd user timer)
    fetch-flares  Download the last week of solar flares from NASA DONKI (aurorae
                  on the planet; run hourly by the animated-space-background-flares user timer)
    bench       Measure the per-update cost (--size WxH)
    greeter enable|disable  Set up or undo the login screen: SDDM, Plasma Login
                Manager or GDM (as root; `enable`/`disable` run it through sudo)
    session wayland|restore  Cinnamon: make Wayland Cinnamon the default session,
                or put the recorded one back (as root; `enable`/`disable` run it
                through sudo; desktop settings are not changed)

COMMON OPTIONS:
    --config PATH         Config file (default: $XDG_CONFIG_HOME/animated-space-background/config.toml)
    --mode classic|real   classic: the original stylised scene (default). real: real
                          sun and day/night, real Moon phase, night lights, and
                          real cloud cover once `fetch-clouds` has run. Overrides
                          `mode` in config.toml for this command
    --clouds FILE         real mode, one-shot commands: use this fetch-clouds
                          map instead of the cached one
    -h, --help            Show this help
    -V, --version         Show the version

RENDER OPTIONS:
    --output-dir DIR      Output directory (default: ./output)
    --width N --height N  Pixel size (default 3840x2160)
    --font-size PX        Glyph size (default: 14 px per 2160 px of height)
    --font PATH           Monospaced TTF/OTF (default: DejaVu Sans Mono Bold)
    --static              Reproduce the original static Earth artwork exactly
                          (the parity reference; ignores the config)
    --time UNIX           Scene time (default: now)
    --force               Overwrite existing outputs

FRAME OPTIONS:
    --size WxH|auto       Size in pixels (default 3840x2160); auto = the largest
                          connected monitor (what hyprlock-config uses)
    --out PATH            Output file (default: $XDG_RUNTIME_DIR/animated-space-background/frame-WxH-{a,b}.png)
    --time UNIX           Scene time (default: now)

RUN OPTIONS:
    --role ROLE           auto (default), layer (Hyprland/wlroots, Cinnamon on
                          Wayland), x11 (Cinnamon on X11), window (GNOME
                          extension), export (Plasma 6 plugin), static (GNOME < 47),
                          static-plasma5
    --autostart           Used by the XDG autostart entry: only start where the
                          user opted in (`enable`) or selected the Plasma plugin

HYPRLOCK-CONFIG OPTIONS:
    --write               Write ~/.config/hypr/animated-space-background-hyprlock.conf
    --live                Transparent lock background for Hyprland's session_lock_xray
                          (animated, but open windows show through the lock)

ENABLE OPTIONS (Hyprland):
    --hypr-lua            Write animated-space-background.lua (Hyprland >= 0.55; default if
                          hyprland.lua exists or no config exists yet)
    --hypr-conf           Write animated-space-background.conf (hyprlang, Hyprland < 0.55)

ENABLE OPTIONS (answer the questions without asking):
    --station / --no-station   Show the 1952 ring station and its ferry, or not
                               (every desktop; a running wallpaper follows at once)
    --flares / --no-flares     Cinnamon: turn the hourly NASA solar-flare
                               download on / off
    --wayland / --x11          Cinnamon on X11: make Wayland Cinnamon the default
                               session from the next login / keep X11

ENABLE / DISABLE OPTIONS (KDE Plasma, GNOME):
    --desktop             Only the desktop wallpaper
    --lock-screen         Only the lock screen and its idle timeouts
    --greeter             Only the login screen (asks for sudo; a still image)
                          (none of the three: all of them; on GNOME the GDM
                          login screen only with --greeter)
    --lock-after MIN      Lock after MIN idle minutes (default 15; 0 = never)
    --saver-after MIN     Then MIN minutes of screensaver (default 10; KDE)
    --off-after MIN       Then displays off after MIN more minutes (default 45;
                          0 = never; KDE. GNOME blanks when it locks)

GREETER OPTIONS:
    --size WxH            Login screen image size (enable passes the largest monitor)

FETCH-CLOUDS OPTIONS:
    --url URL             Source (default: NOAA GMGSI infrared mosaic via nowCOAST;
                          file:///path for a local copy)

FETCH-FLARES OPTIONS:
    --url URL             Source (default: NASA DONKI FLR at ccmc.gsfc.nasa.gov;
                          file:///path for a saved DONKI answer)

MODE / ENABLE OPTIONS:
    --fetch / --no-fetch  real mode: turn the hourly cloud download on / off
                          without asking (default: ask at a terminal)
    (enable asks which version to set up when run at a terminal without --mode)

CHECK OPTIONS:
    --hyprlock            Only the hyprlock checks (run automatically when
                          ~/.config/hypr/hyprlock.conf exists): source line,
                          monitor coverage, first frame, reload_cmd, lock
                          refresh, hyprlock version

TERM OPTIONS:
    --once                Print one frame and exit

See animated-space-background(1), animated-space-background-config(5) and animated-space-background-setup(7).
";

pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

#[derive(Default)]
struct Args {
    config: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    out: Option<PathBuf>,
    width: Option<u32>,
    height: Option<u32>,
    size: Option<(u32, u32)>,
    font_px: Option<u32>,
    font: Option<PathBuf>,
    static_mode: bool,
    time: Option<f64>,
    force: bool,
    once: bool,
    role: Option<String>,
    write: bool,
    autostart: bool,
    live: bool,
    hypr_lua: bool,
    hypr_conf: bool,
    hyprlock: bool,
    size_auto: bool,
    mode: Option<scene::Mode>,
    fetch: Option<bool>,
    positional: Vec<String>,
    url: Option<String>,
    clouds: Option<PathBuf>,
    parts: kde::Parts,
    lock_after: Option<u32>,
    saver_after: Option<u32>,
    off_after: Option<u32>,
    cinnamon: cinnamon::Answers,
}

fn parse_args(mut p: lexopt::Parser) -> Result<Args, String> {
    use lexopt::prelude::*;
    let mut a = Args::default();
    let e = |e: lexopt::Error| e.to_string();
    while let Some(arg) = p.next().map_err(e)? {
        match arg {
            Long("config") => a.config = Some(p.value().map_err(e)?.into()),
            Long("output-dir") => a.out_dir = Some(p.value().map_err(e)?.into()),
            Long("out") => a.out = Some(p.value().map_err(e)?.into()),
            Long("width") => a.width = Some(p.value().map_err(e)?.parse().map_err(e)?),
            Long("height") => a.height = Some(p.value().map_err(e)?.parse().map_err(e)?),
            Long("size") => {
                let v = p.value().map_err(e)?.string().map_err(e)?;
                if v == "auto" {
                    a.size_auto = true;
                } else {
                    a.size = Some(frame::parse_size(&v)?);
                }
            }
            Long("font-size") => a.font_px = Some(p.value().map_err(e)?.parse().map_err(e)?),
            Long("font") => a.font = Some(p.value().map_err(e)?.into()),
            Long("static") => a.static_mode = true,
            Long("time") => a.time = Some(p.value().map_err(e)?.parse().map_err(e)?),
            Long("force") => a.force = true,
            Long("once") => a.once = true,
            Long("write") => a.write = true,
            Long("autostart") => a.autostart = true,
            Long("live") => a.live = true,
            Long("mode") => a.mode = Some(p.value().map_err(e)?.string().map_err(e)?.parse()?),
            Long("url") => a.url = Some(p.value().map_err(e)?.string().map_err(e)?),
            Long("fetch") => a.fetch = Some(true),
            Long("no-fetch") => a.fetch = Some(false),
            Long("station") => a.cinnamon.station = Some(true),
            Long("no-station") => a.cinnamon.station = Some(false),
            Long("flares") => a.cinnamon.flares = Some(true),
            Long("no-flares") => a.cinnamon.flares = Some(false),
            Long("wayland") => a.cinnamon.wayland = Some(true),
            Long("x11") => a.cinnamon.wayland = Some(false),
            Value(v) => a.positional.push(v.string().map_err(e)?),
            Long("clouds") => a.clouds = Some(p.value().map_err(e)?.into()),
            Long("hypr-lua") => a.hypr_lua = true,
            Long("hypr-conf") => a.hypr_conf = true,
            Long("hyprlock") => a.hyprlock = true,
            Long("role") => a.role = Some(p.value().map_err(e)?.string().map_err(e)?),
            Long("desktop") => a.parts.desktop = true,
            Long("lock-screen") => a.parts.lock = true,
            Long("greeter") => a.parts.greeter = true,
            Long("lock-after") => {
                a.lock_after = Some(kde::parse_minutes("--lock-after", &p.value().map_err(e)?.string().map_err(e)?)?)
            }
            Long("saver-after") => {
                a.saver_after = Some(kde::parse_minutes("--saver-after", &p.value().map_err(e)?.string().map_err(e)?)?)
            }
            Long("off-after") => {
                a.off_after = Some(kde::parse_minutes("--off-after", &p.value().map_err(e)?.string().map_err(e)?)?)
            }
            _ => return Err(arg.unexpected().to_string()),
        }
    }
    Ok(a)
}

fn load_config(a: &Args) -> Result<Config, String> {
    let mut c = Config::load(a.config.as_deref())?;
    if a.font.is_some() {
        c.font = a.font.clone();
    }
    if let Some(m) = a.mode {
        c.mode = m;
    }
    Ok(c)
}

/// The scene for one-shot commands; `--clouds FILE` fixes the real-mode
/// cloud map (a `fetch-clouds` output) instead of reading the cache.
fn make_scene(a: &Args, cfg: &Config) -> Result<Scene, String> {
    match &a.clouds {
        Some(p) => {
            let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let map = clouds::CloudMap::decode_png(&bytes).map_err(|e| format!("{}: {e}", p.display()))?;
            Ok(Scene::with_cloud_map(cfg.scene_params(), Some(map)))
        }
        None => Ok(Scene::new(cfg.scene_params())),
    }
}

fn cmd_render(a: Args) -> Result<(), String> {
    let cfg = load_config(&a)?;
    let (width, height) = (a.width.unwrap_or(3840), a.height.unwrap_or(2160));
    frame::check_size(width, height)?;
    let out_dir = a.out_dir.clone().unwrap_or_else(|| PathBuf::from("output"));
    let stem = "animated-space-background";
    let outs: Vec<PathBuf> =
        ["png", "txt", "ansi", "json", "html"].iter().map(|e| out_dir.join(format!("{stem}.{e}"))).collect();
    if !a.force && outs.iter().any(|p| p.exists()) {
        return Err("an output already exists; choose another --output-dir or pass --force".into());
    }
    let font_path = font::resolve_font(cfg.font.as_deref())?;
    let px = a.font_px.unwrap_or_else(|| font_px_for(width, height, cfg.font_scale));
    let atlas = Atlas::new(&font_path, px)?;
    let layout = Layout::new(width, height, &atlas)?;
    // --static ignores the config so it always reproduces the original.
    let scene = if a.static_mode { Scene::new(scene::SceneParams::earth()) } else { make_scene(&a, &cfg)? };
    let t = a.time.unwrap_or_else(now);
    let (grid, counts) =
        if a.static_mode { scene.static_grid(&layout) } else { scene.grid(&layout, t, &mut Scratch::default()) };
    let mut px_buf = vec![0u32; (width * height) as usize];
    raster::render_full(&grid, &layout, &atlas, &mut Canvas { width, height, stride: width, px: &mut px_buf });
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let mode = if a.static_mode { "static" } else { "animated" };
    let w = |p: &PathBuf, b: &[u8]| std::fs::write(p, b).map_err(|e| format!("{}: {e}", p.display()));
    w(&outs[0], &export::encode_png(width, height, &px_buf, width, false))?;
    w(&outs[1], export::text(&grid).as_bytes())?;
    w(&outs[2], export::ansi(&grid).as_bytes())?;
    let tt = if a.static_mode { None } else { Some(t) };
    w(&outs[3], export::json(&grid, &layout, &atlas, &scene.params, &counts, mode, tt).as_bytes())?;
    w(&outs[4], export::html(&grid, &layout, &atlas).as_bytes())?;
    println!("Rendered {width}x{height}, {}x{} ASCII cells ({mode})", layout.cols, layout.rows);
    println!("Font: {} ({px} px)", font_path.display());
    println!("ASCII glyphs: {}", grid.glyph_count());
    println!("Output: {}", out_dir.display());
    Ok(())
}

fn cmd_frame(a: Args) -> Result<(), String> {
    // As hyprlock's reload_cmd (no --out/--time): hyprlock calls this every
    // `reload_time` seconds and once per monitor. The `[lock]` policy picks
    // how often a new frame is actually rendered; in between, hand back the
    // current one without rendering.
    let hyprlock = a.out.is_none() && a.time.is_none();
    let (w, h) = if a.size_auto { frame::auto_size() } else { a.size.unwrap_or(frame::DEFAULT_SIZE) };
    if hyprlock {
        if let Ok(cfg) = load_config(&a) {
            if let Some(p) = frame::frame_within(w, h, frame::current_lock_rate(&cfg.lock).interval) {
                println!("{}", p.display());
                return Ok(());
            }
        }
    }
    let rendered = load_config(&a).and_then(|cfg| {
        let tick = config::tick_time(now(), cfg.fps);
        // Several monitors in the same tick share one render.
        if hyprlock {
            if let Some(p) = frame::frame_from_this_tick(w, h, tick) {
                return Ok(p);
            }
        }
        let scene = make_scene(&a, &cfg)?;
        let t = a.time.unwrap_or(tick);
        frame::write_frame_png(&cfg, &scene, w, h, t, a.out.clone())
    });
    match rendered {
        Ok(path) => {
            println!("{}", path.display());
            Ok(())
        }
        // As hyprlock's reload_cmd (no --out): keep the lock showing the last
        // good frame instead of handing hyprlock nothing, and leave a trace
        // where `check --hyprlock` finds it.
        Err(e) if a.out.is_none() => {
            frame::log_failure(&format!("frame --size {w}x{h}: {e}"));
            match frame::last_good_frame(w, h) {
                Some(p) => {
                    eprintln!("animated-space-background frame: {e} (showing the last good frame)");
                    println!("{}", p.display());
                    Ok(())
                }
                None => Err(e),
            }
        }
        Err(e) => Err(e),
    }
}

fn cmd_term(a: Args) -> Result<(), String> {
    let cfg = load_config(&a)?;
    let scene = make_scene(&a, &cfg)?;
    term::run(&scene, cfg.fps, a.once)
}

fn cmd_run(a: Args) -> Result<(), String> {
    let cfg = load_config(&a)?;
    let plan = match a.role.as_deref() {
        None | Some("auto") if a.autostart => session::detect_autostart(),
        None | Some("auto") => session::detect(),
        Some("layer") => session::Plan::Layer,
        Some("window") => session::Plan::Window,
        Some("export") => session::Plan::Export,
        Some("static") => session::Plan::StaticRefresh(session::LegacyDesktop::Gnome),
        Some("static-plasma5") => session::Plan::StaticRefresh(session::LegacyDesktop::Plasma5),
        Some("x11") => session::Plan::X11,
        Some(r) => {
            return Err(format!("unknown role {r:?} (auto, layer, x11, window, export, static, static-plasma5)"))
        }
    };
    let role = match plan {
        session::Plan::Layer => wayland::RoleKind::Layer,
        session::Plan::Window => wayland::RoleKind::Window,
        session::Plan::Export => wayland::RoleKind::Export,
        session::Plan::StaticRefresh(d) => wayland::RoleKind::Static(d),
        session::Plan::X11 => return x11::run(cfg, a.config.clone(), a.mode),
        session::Plan::Exit(why) => {
            eprintln!("animated-space-background: {why}");
            return Ok(());
        }
    };
    // Cinnamon on Wayland before 6.8 (Mint 22.x) has no wlr-layer-shell: draw
    // through XWayland with the X11 version instead of showing nothing.
    let fallback = role == wayland::RoleKind::Layer
        && session::is_cinnamon()
        && std::env::var_os("DISPLAY").is_some()
        && a.role.as_deref().map_or(true, |r| r == "auto");
    let backup = fallback.then(|| cfg.clone());
    match wayland::run(cfg, wayland::RunOptions { role, config_path: a.config.clone(), mode: a.mode }) {
        Err(e) if e.contains("wlr-layer-shell") && backup.is_some() => {
            eprintln!(
                "animated-space-background: this Cinnamon has no layer shell; using the X11 version through XWayland"
            );
            x11::run(backup.unwrap(), a.config.clone(), a.mode)
        }
        r => r,
    }
}

/// Hidden: publish one grid (Plasma transport) for a size/time; used by tests.
fn cmd_publish(a: Args) -> Result<(), String> {
    let cfg = load_config(&a)?;
    let (w, h) = a.size.unwrap_or((1920, 1080));
    let font = font::resolve_font(cfg.font.as_deref())?;
    let p = frame::prepare(&font, w, h, cfg.font_scale, None)?;
    let scene = make_scene(&a, &cfg)?;
    let t = a.time.unwrap_or_else(now);
    let (g, _) = scene.grid(&p.layout, t, &mut Scratch::default());
    gridexport::Publisher::default().publish(&p.layout, &p.atlas, &g)?;
    println!("{}", gridexport::grid_dir()?.display());
    Ok(())
}

/// Hidden: measure per-tick costs of the pipeline at a given size.
fn cmd_bench(a: Args) -> Result<(), String> {
    use std::time::Instant;
    let cfg = load_config(&a)?;
    let (w, h) = a.size.unwrap_or((3840, 2160));
    let font = font::resolve_font(cfg.font.as_deref())?;
    let p = frame::prepare(&font, w, h, cfg.font_scale, None)?;
    let scene = make_scene(&a, &cfg)?;
    let mut scratch = Scratch::default();
    let t0 = a.time.unwrap_or(scene::DEFAULT_EPOCH + 600.0);
    let mut px = vec![0u32; (w * h) as usize];
    let st = Instant::now();
    let (mut prev, _) = scene.grid(&p.layout, t0, &mut scratch);
    raster::render_full(&prev, &p.layout, &p.atlas, &mut Canvas { width: w, height: h, stride: w, px: &mut px });
    println!("first frame (grid + full raster): {:.1} ms", st.elapsed().as_secs_f64() * 1e3);
    let n = 40;
    let (mut tg, mut tr, mut cells, mut pixels) = (0.0, 0.0, 0usize, 0i64);
    for k in 1..=n {
        let s = Instant::now();
        let (g, _) = scene.grid(&p.layout, t0 + k as f64 / cfg.fps, &mut scratch);
        tg += s.elapsed().as_secs_f64();
        let s = Instant::now();
        let dirty = g.diff(&prev, true);
        let rects = raster::dirty_rects(&p.layout, &p.atlas, &dirty);
        raster::render_rects(
            &g,
            &p.layout,
            &p.atlas,
            &mut Canvas { width: w, height: h, stride: w, px: &mut px },
            &rects,
        );
        tr += s.elapsed().as_secs_f64();
        cells += dirty.len();
        pixels += rects.iter().map(|r| r.area()).sum::<i64>();
        prev = g;
    }
    let nf = n as f64;
    println!(
        "per tick at {w}x{h}: grid {:.2} ms, diff+raster {:.2} ms, {:.0} changed cells, {:.2} Mpx repainted",
        tg / nf * 1e3,
        tr / nf * 1e3,
        cells as f64 / nf,
        pixels as f64 / nf / 1e6
    );
    println!(
        "estimated CPU at {} Hz: {:.2}% of one core per distinct layout",
        cfg.fps,
        (tg + tr) / nf * cfg.fps * 100.0
    );
    Ok(())
}

fn cmd_check(a: Args) -> Result<(), String> {
    if a.hyprlock {
        return check_hyprlock_if_present(true);
    }
    let path = a.config.clone().or_else(config::default_path);
    let cfg = load_config(&a)?;
    println!(
        "config: {} ({})",
        path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "-".into()),
        if path.as_ref().is_some_and(|p| p.exists()) { "loaded" } else { "not present, using defaults" }
    );
    let font = font::resolve_font(cfg.font.as_deref())?;
    let atlas = Atlas::new(&font, 14)?;
    println!(
        "font: {} ({} {}), cell {}x{} at 14 px (advance {} px)",
        font.display(),
        atlas.family,
        atlas.style,
        atlas.cw,
        atlas.ch,
        atlas.advance
    );
    match config::runtime_dir() {
        Ok(d) => println!("runtime dir: {}", d.display()),
        Err(e) => println!("runtime dir: unavailable ({e})"),
    }
    println!("fps: {} (battery {})", cfg.fps, cfg.battery_fps);
    println!("mode: {}", cfg.mode.as_str());
    if cfg.mode.real_light() {
        let t = cfg.mode.astro_time(now());
        let (lat, lon) = astro::subsolar_point(t);
        let m = astro::moon_phase(t);
        println!(
            "  sun overhead at {lat:.1}°, {lon:.1}°; Moon {:.0} % lit, {}",
            m.illuminated * 100.0,
            if m.waxing { "waxing" } else { "waning" }
        );
        println!("  {}", make_scene(&a, &cfg)?.cloud_status());
        println!("  night lights: {}", if cfg.real.night_lights > 0.0 { "on" } else { "off" });
    }
    println!("scene: {}", cfg.scene_params().kind.as_str());
    let st = make_scene(&a, &cfg)?.flare_status();
    if !st.is_empty() {
        println!("  {st}");
    }
    println!("run plan for this session: {:?}", session::detect());
    println!(
        "session: XDG_CURRENT_DESKTOP={} WAYLAND_DISPLAY={}",
        std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        std::env::var("WAYLAND_DISPLAY").unwrap_or_default()
    );
    // Exercise the full pipeline once at a small size.
    let scene = make_scene(&a, &cfg)?;
    let p = frame::prepare(&font, 1280, 720, cfg.font_scale, None)?;
    let px = frame::render_pixels(&scene, &p, now());
    println!("self-test: rendered 1280x720 ({} px) ok", px.len());
    check_hyprlock_if_present(false)
}

/// The hyprlock section of `check`: always with `--hyprlock`, otherwise only
/// when hyprlock.conf exists. Fails the command if a check failed.
fn check_hyprlock_if_present(forced: bool) -> Result<(), String> {
    let dir = setup::hypr_dir()?;
    if !forced && !dir.join("hyprlock.conf").exists() {
        return Ok(());
    }
    println!();
    if hyprlock::run_and_print(&dir) {
        Ok(())
    } else {
        Err("hyprlock: a check failed (see above)".into())
    }
}

fn main() -> ExitCode {
    let mut p = lexopt::Parser::from_env();
    let sub = match p.next() {
        Ok(Some(lexopt::Arg::Value(v))) => v.to_string_lossy().into_owned(),
        Ok(Some(lexopt::Arg::Long("help"))) | Ok(Some(lexopt::Arg::Short('h'))) | Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Some(lexopt::Arg::Long("version"))) | Ok(Some(lexopt::Arg::Short('V'))) => {
            println!("animated-space-background {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(Some(other)) => {
            eprintln!("unexpected argument {other:?}\n\n{USAGE}");
            return ExitCode::from(2);
        }
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let args = parse_args(p).and_then(|a| {
        let max = if matches!(sub.as_str(), "mode" | "greeter" | "kde-greeter" | "session") { 1 } else { 0 };
        match a.positional.get(max) {
            Some(extra) => Err(format!("unexpected argument {extra:?}")),
            None => Ok(a),
        }
    });
    let result = args.and_then(|a| match sub.as_str() {
        "render" => cmd_render(a),
        "frame" => cmd_frame(a),
        "term" => cmd_term(a),
        "check" => cmd_check(a),
        "run" => cmd_run(a),
        "screensaver" => load_config(&a).and_then(|cfg| {
            wayland::run(
                cfg,
                wayland::RunOptions { role: wayland::RoleKind::Overlay, config_path: a.config.clone(), mode: a.mode },
            )
        }),
        "outputs" => setup::outputs(),
        "fetch-flares" => load_config(&a).and_then(|cfg| {
            flares::fetch(a.url.as_deref().unwrap_or(flares::FLARE_URL), &cfg.scene_params().flare_filter)
                .map(|line| println!("{line}"))
        }),
        "fetch-clouds" => clouds::fetch(a.url.as_deref().unwrap_or(clouds::CLOUD_URL)).map(|line| println!("{line}")),
        "hyprlock-config" => setup::hyprlock_config(a.write, a.live, a.mode).map(|t| {
            if !a.write {
                print!("{t}");
            }
        }),
        "mode" => setup::mode_cmd(a.positional.first().map(String::as_str), a.fetch),
        "enable" => setup::enable(setup::EnableOptions {
            mode: a.mode,
            fetch: a.fetch,
            hypr: if a.hypr_lua {
                Some(setup::HyprFlavour::Lua)
            } else if a.hypr_conf {
                Some(setup::HyprFlavour::Legacy)
            } else {
                None
            },
            parts: a.parts,
            lock_after: a.lock_after,
            saver_after: a.saver_after,
            off_after: a.off_after,
            cinnamon: a.cinnamon,
        }),
        "session" => cinnamon::session_cmd(a.positional.first().map(String::as_str)),
        "disable" => setup::disable(a.parts),
        // `kde-greeter`: the 0.2.6 name, kept as an alias.
        "greeter" | "kde-greeter" => kde::greeter_cmd(
            a.positional.first().map(String::as_str),
            a.size.unwrap_or(frame::DEFAULT_SIZE),
            a.mode.unwrap_or_default(),
        ),
        "bench" => cmd_bench(a),
        "publish" => cmd_publish(a),
        "help" => {
            print!("{USAGE}");
            Ok(())
        }
        _ => Err(format!("unknown command {sub:?}; see --help")),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("animated-space-background: {e}");
            ExitCode::FAILURE
        }
    }
}
