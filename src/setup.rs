//! Per-user activation: `animated-space-background enable|disable`, `outputs`,
//! `hyprlock-config`. Packages cannot (and must not) change a user's desktop
//! settings; these commands do it on request, touching only files that
//! animated-space-background owns plus each desktop's documented settings interface.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const GNOME_UUID: &str = "animated-space-background@battlestarsc.github.io";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Desk {
    Gnome,
    Plasma,
    Hyprland,
    Cinnamon,
    Other,
}

fn desk() -> Desk {
    let d = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_ascii_lowercase();
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() || d.contains("hyprland") {
        Desk::Hyprland
    } else if d.contains("kde") {
        Desk::Plasma
    } else if d.contains("cinnamon") {
        Desk::Cinnamon
    } else if d.contains("gnome") || d.split(':').any(|x| x == "ubuntu") {
        Desk::Gnome
    } else {
        Desk::Other
    }
}

fn run(args: &[&str]) -> Result<String, String> {
    let out = Command::new(args[0]).args(&args[1..]).output().map_err(|e| format!("{}: {e}", args[0]))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!("`{}` failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

pub fn hypr_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or("HOME is not set")?;
    let d = base.join("hypr");
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    Ok(d)
}

/// Quote a string as a Lua string literal.
pub fn lua_quote(v: &str) -> String {
    let mut o = String::from("\"");
    for c in v.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => o.push_str(&format!("\\{:03}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Quote a word for `sh -c` (hyprlang exec-once and hyprlock reload_cmd run
/// through a shell). Plain paths stay unquoted for readability.
pub fn sh_quote(v: &str) -> String {
    if !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+,:@%".contains(c)) {
        return v.to_string();
    }
    format!("'{}'", v.replace('\'', "'\\''"))
}

/// The binary path for configs, refusing what cannot be represented on a
/// single hyprlang/hyprlock line.
fn exe_checked() -> Result<String, String> {
    let e = exe();
    if e.contains('\n') || e.contains('\r') || e.contains('\0') {
        return Err(format!("refusing to write configs: binary path {e:?} contains a line break"));
    }
    Ok(e)
}

/// Command written into config files: the installed binary when running
/// from /usr, `animated-space-background` when that is on PATH, else this binary's path.
fn exe() -> String {
    let cur = std::env::current_exe().ok();
    if let Some(p) = cur.as_ref().filter(|p| p.starts_with("/usr")) {
        return p.display().to_string();
    }
    let on_path = std::env::var_os("PATH")
        .is_some_and(|ps| std::env::split_paths(&ps).any(|d| d.join("animated-space-background").is_file()));
    if on_path {
        return "animated-space-background".to_string();
    }
    cur.map(|p| p.display().to_string()).unwrap_or_else(|| "animated-space-background".to_string())
}

/// Start `animated-space-background run` detached from this terminal, unless one runs.
fn start_daemon() {
    let running = crate::config::runtime_dir()
        .ok()
        .map(|d| ["daemon.pid", "export.pid", "static.pid"].iter().any(|f| pid_alive(&d.join(f))))
        .unwrap_or(false);
    if running {
        println!("daemon: already running");
        return;
    }
    use std::os::unix::process::CommandExt;
    let me = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| exe());
    // Its messages go to a log file: with stderr discarded, a daemon that
    // failed or never drew left no trace.
    let log = daemon_log();
    let stderr = log.as_ref().and_then(|(_, f)| f.try_clone().ok()).map(Stdio::from).unwrap_or_else(Stdio::null);
    match Command::new(me).arg("run").stdin(Stdio::null()).stdout(Stdio::null()).stderr(stderr).process_group(0).spawn()
    {
        Ok(c) => match &log {
            Some((path, _)) => println!("daemon: started (pid {}); its messages go to {}", c.id(), path.display()),
            None => println!("daemon: started (pid {})", c.id()),
        },
        Err(e) => println!("daemon: could not start: {e}"),
    }
}

/// `$XDG_RUNTIME_DIR/animated-space-background/daemon.log`, created or
/// truncated, mode 0600, never through a symlink.
fn daemon_log() -> Option<(PathBuf, std::fs::File)> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = crate::config::runtime_dir().ok()?.join("daemon.log");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(&path)
        .ok()?;
    Some((path, file))
}

/// PID from a pid file, only if that process really is animated-space-background (the
/// file may be stale and its PID reused by an unrelated process).
fn own_pid(p: &Path) -> Option<rustix::process::Pid> {
    let raw = std::fs::read_to_string(p).ok()?.trim().parse::<i32>().ok()?;
    let pid = rustix::process::Pid::from_raw(raw)?;
    is_own_pid(raw).then_some(pid)
}

/// The binary's file name.
const BIN_NAME: &str = "animated-space-background";

/// True if /proc says `pid` runs the animated-space-background binary.
pub fn is_own_pid(pid: i32) -> bool {
    let proc = PathBuf::from(format!("/proc/{pid}"));
    match std::fs::read_link(proc.join("exe")) {
        Ok(exe) => {
            // A replaced binary shows as "/usr/bin/animated-space-background (deleted)".
            let name = exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            name == BIN_NAME || name.strip_suffix(" (deleted)") == Some(BIN_NAME)
        }
        Err(_) => std::fs::read_to_string(proc.join("comm")).is_ok_and(|c| comm_matches(c.trim_end_matches('\n'))),
    }
}

/// The kernel keeps only the first 15 bytes of a process name
/// (TASK_COMM_LEN 16), so /proc/<pid>/comm reads "animated-space-".
fn comm_matches(comm: &str) -> bool {
    comm == &BIN_NAME[..BIN_NAME.len().min(15)]
}

fn pid_alive(p: &Path) -> bool {
    own_pid(p).is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok())
}

pub(crate) fn stop_daemons() {
    let Ok(d) = crate::config::runtime_dir() else { return };
    stop_daemons_in(&d);
}

fn stop_daemons_in(d: &Path) {
    for f in ["daemon.pid", "export.pid", "static.pid", "screensaver.pid"] {
        let p = d.join(f);
        if !p.exists() {
            continue;
        }
        match own_pid(&p) {
            Some(pid) => {
                if rustix::process::kill_process(pid, rustix::process::Signal::Term).is_ok() {
                    println!("stopped {} (pid {})", f.trim_end_matches(".pid"), pid.as_raw_nonzero());
                }
            }
            None => {
                // Stale: the process is gone or the PID now belongs to something else.
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

pub fn outputs() -> Result<(), String> {
    for o in crate::wayland::list_outputs()? {
        println!("{:<12} {}x{}  scale {}  {}", o.name, o.width, o.height, o.scale, o.description);
    }
    Ok(())
}

/// The frames-mode `background` block (pure; paths and command given).
///
/// One block for **every** monitor (`monitor =` is empty), never tied to a
/// display name: hyprlock creates a widget per connected output from it,
/// including outputs plugged in while locked. `frame --size auto` renders at
/// the largest connected output; hyprlock scales the image to cover each
/// output (centre crop when the aspect ratio differs).
pub fn frames_block(
    first_frame: &Path,
    exe: &str,
    mode: Option<crate::scene::Mode>,
    lock: &crate::config::LockConfig,
) -> String {
    let mode = mode.map(|m| format!(" --mode {}", m.as_str())).unwrap_or_default();
    let (reload, fade) = lock_reload(lock);
    format!(
        "\nbackground {{\n    monitor =\n    path = {first}\n    color = rgb(0F0E14)\n    \
         reload_time = {reload}\n    reload_cmd = {exe} frame --size auto{mode}\n    crossfade_time = {fade:.1}\n    \
         blur_passes = 0\n}}\n",
        first = first_frame.display(),
    )
}

/// hyprlock `reload_time` (whole seconds) and `crossfade_time` for the
/// `[lock]` settings. Adaptive: hyprlock asks every second and `frame`
/// decides whether there is a new frame. Fixed: ask every `slow_interval`.
pub fn lock_reload(lock: &crate::config::LockConfig) -> (u32, f64) {
    if lock.adaptive {
        (1, 0.5)
    } else {
        ((lock.slow_interval.round() as u32).max(1), 1.0)
    }
}

/// Set the top-level `mode` key in animated-space-background's own config.toml (created
/// if missing), keeping every other line and comment. Only this program's
/// config is touched, never a desktop's.
pub fn set_config_mode(text: &str, mode: crate::scene::Mode) -> String {
    let line = format!("mode = \"{}\"", mode.as_str());
    let mut out = Vec::new();
    let mut done = false;
    let mut in_table = false;
    for l in text.lines() {
        let t = l.trim_start();
        if t.starts_with('[') {
            if !done {
                out.push(line.clone());
                out.push(String::new());
                done = true;
            }
            in_table = true;
        }
        if !in_table && !done && t.starts_with("mode") && t[4..].trim_start().starts_with('=') {
            out.push(line.clone());
            done = true;
            continue;
        }
        out.push(l.to_string());
    }
    if !done {
        out.push(line);
    }
    out.join("\n") + "\n"
}

/// SIGHUP every running daemon (verified by /proc/<pid>/exe), so they
/// re-read config.toml.
fn reload_daemons() {
    let Ok(d) = crate::config::runtime_dir() else { return };
    for f in ["daemon.pid", "export.pid", "static.pid"] {
        if let Some(pid) = own_pid(&d.join(f)) {
            if rustix::process::kill_process(pid, rustix::process::Signal::Hup).is_ok() {
                println!("reloaded {} (pid {})", f.trim_end_matches(".pid"), pid.as_raw_nonzero());
            }
        }
    }
}

fn write_config_mode(mode: crate::scene::Mode) -> Result<(), String> {
    let path = crate::config::default_path().ok_or("HOME is not set")?;
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let new = set_config_mode(&old, mode);
    crate::config::Config::parse(&new).map_err(|e| format!("{}: {e}", path.display()))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    crate::export::write_atomic(&path, new.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("{}: mode = \"{}\"", path.display(), mode.as_str());
    reload_daemons();
    Ok(())
}

const CLOUD_TIMER: &str = "animated-space-background-clouds.timer";

/// Prompts only when a person is at a terminal; scripts, packaging hooks
/// and autostart never block on input.
fn interactive() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

fn ask(question: &str) -> Option<String> {
    use std::io::Write;
    print!("{question} ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).ok().filter(|n| *n > 0)?;
    Some(line.trim().to_lowercase())
}

fn ask_yes_no(question: &str, default: bool) -> bool {
    let hint = if default { "[Y/n]" } else { "[y/N]" };
    match ask(&format!("{question} {hint}")).as_deref() {
        Some("y") | Some("yes") => true,
        Some("n") | Some("no") => false,
        _ => default,
    }
}

/// Which style to set up; Enter keeps `current`.
fn ask_mode(current: crate::scene::Mode) -> crate::scene::Mode {
    use crate::scene::Mode;
    let planet = crate::config::Config::load(None).map(|c| c.scene_params().kind).unwrap_or_default()
        == crate::scene::Kind::Planet;
    if planet {
        println!(
            "Which sunlight?\n  \
             1) classic  a slowly swinging sun, as in the original artwork (default)\n  \
             2) real     the real sun's direction, as seen from a satellite in Earth orbit"
        );
    } else {
        println!(
            "Which version of the wallpaper?\n  \
             1) classic  the original stylised Earth and Moon (default)\n  \
             2) real     real sun and day/night, real Moon phase, city lights, real cloud cover"
        );
    }
    let def = if current == Mode::Real { "2" } else { "1" };
    match ask(&format!("Choose 1 or 2 [{def}]:")).as_deref() {
        Some("1") | Some("classic") => Mode::Classic,
        Some("2") | Some("real") => Mode::Real,
        _ => current,
    }
}

/// A systemd user manager is reachable (not the case under OpenRC or in
/// some containers).
fn systemd_user() -> bool {
    Command::new("systemctl")
        .args(["--user", "show-environment"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn cloud_timer_enabled() -> bool {
    systemd_user()
        && Command::new("systemctl")
            .args(["--user", "is-enabled", "--quiet", CLOUD_TIMER])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
}

/// The hourly real-cloud download: on (`Some(true)`), off, or ask.
fn set_cloud_download(on: bool) -> Result<(), String> {
    if !on {
        if cloud_timer_enabled() {
            run(&["systemctl", "--user", "disable", "--now", CLOUD_TIMER])?;
            println!("Hourly cloud download turned off ({CLOUD_TIMER}).");
        }
        return Ok(());
    }
    // One download now, so real clouds appear without waiting an hour.
    match crate::clouds::fetch(crate::clouds::CLOUD_URL) {
        Ok(line) => println!("{line}"),
        Err(e) => println!("First cloud download failed ({e}); synthetic clouds until the next try."),
    }
    if systemd_user() {
        match run(&["systemctl", "--user", "enable", "--now", CLOUD_TIMER]) {
            Ok(_) => println!("Hourly cloud download turned on ({CLOUD_TIMER})."),
            Err(e) => println!("Could not enable {CLOUD_TIMER} ({e}). Add the cron line below instead."),
        }
        if cloud_timer_enabled() {
            return Ok(());
        }
    }
    println!(
        "No systemd user session: add this line with `crontab -e` for the hourly download:\n    \
         7 * * * * {} fetch-clouds >/dev/null 2>&1",
        sh_quote(&exe_checked()?)
    );
    Ok(())
}

/// Set the style everywhere (config.toml, running daemons) and handle the
/// cloud download for it. `fetch`: `Some` from --fetch/--no-fetch, else
/// ask at a terminal (default yes) or leave it as it is.
fn apply_mode(mode: crate::scene::Mode, fetch: Option<bool>) -> Result<(), String> {
    use crate::scene::Mode;
    write_config_mode(mode)?;
    let planet = crate::config::Config::load(None).map(|c| c.scene_params().kind).unwrap_or_default()
        == crate::scene::Kind::Planet;
    if planet && fetch.is_none() {
        // The planet has no clouds to download; only its sunlight changes.
        return Ok(());
    }
    match (mode, fetch) {
        (Mode::Classic, _) => set_cloud_download(false),
        (Mode::Real, Some(on)) => set_cloud_download(on),
        (Mode::Real, None) if interactive() => set_cloud_download(ask_yes_no(
            "Download real cloud cover from NOAA every hour (about 0.6 MB, needs curl)?",
            true,
        )),
        (Mode::Real, None) => {
            if !cloud_timer_enabled() {
                println!(
                    "Clouds stay synthetic until you turn on the hourly download: \
                     `animated-space-background mode real --fetch`."
                );
            }
            Ok(())
        }
        // The undocumented modes need no download; leave it as it is.
        (Mode::Phosphor | Mode::Moment(_), _) => Ok(()),
    }
}

/// `animated-space-background mode [classic|real|toggle] [--fetch|--no-fetch]`.
pub fn mode_cmd(target: Option<&str>, fetch: Option<bool>) -> Result<(), String> {
    use crate::scene::Mode;
    let current = crate::config::Config::load(None)?.mode;
    let target = match target {
        None => {
            println!("mode: {}", current.as_str());
            if current == Mode::Real {
                let status = crate::scene::Scene::new(crate::config::Config::load(None)?.scene_params()).cloud_status();
                println!("clouds: {status}");
                println!(
                    "hourly download: {}",
                    if cloud_timer_enabled() {
                        "on"
                    } else {
                        "off (turn on: animated-space-background mode real --fetch)"
                    }
                );
            }
            println!("switch: animated-space-background mode classic | real | toggle");
            return Ok(());
        }
        Some("toggle") => {
            if current == Mode::Real {
                Mode::Classic
            } else {
                Mode::Real
            }
        }
        Some(s) => s.parse::<Mode>()?,
    };
    apply_mode(target, fetch)
}

/// hyprlock `background` blocks.
///
/// Frames mode (default, private): one block for all monitors with a
/// persistent first frame (so the lock never starts blank) and `reload_cmd`
/// for motion (see `frames_block`).
/// Live mode (opt-in): a transparent background, so with Hyprland's
/// `misc.session_lock_xray` the running wallpaper shows through the lock;
/// this also shows open windows, hence opt-in only.
pub fn hyprlock_config(write: bool, live: bool, mode: Option<crate::scene::Mode>) -> Result<String, String> {
    let mut text = String::from(
        "# Generated by `animated-space-background hyprlock-config`. Load it from hyprlock.conf with\n\
         #     source = ~/.config/hypr/animated-space-background-hyprlock.conf\n\
         # and remove the other `background` blocks there. Works with any set of\n\
         # monitors; no need to re-run after docking or plugging in a display.\n\
         # Needs hyprlock 0.7 or newer. Diagnose problems with `animated-space-background check --hyprlock`.\n",
    );
    if live {
        text.push_str(LIVE_LOCK);
    } else {
        let mut cfg = crate::config::Config::load(None)?;
        if let Some(m) = mode {
            cfg.mode = m;
        }
        let scene = crate::scene::Scene::new(cfg.scene_params());
        let first = crate::frame::first_frame_path()?;
        let (w, h) = crate::frame::auto_size();
        crate::frame::write_frame_png(&cfg, &scene, w, h, crate::now(), Some(first.clone()))?;
        text.push_str(&frames_block(&first, &sh_quote(&exe_checked()?), mode, &cfg.lock));
    }
    if write {
        let p = hypr_dir()?.join("animated-space-background-hyprlock.conf");
        std::fs::write(&p, &text).map_err(|e| format!("{}: {e}", p.display()))?;
        println!("wrote {}", p.display());
    }
    Ok(text)
}

const LIVE_LOCK: &str = "\
#
# LIVE mode: hyprlock draws nothing, so the desktop behind the lock - including
# the running animated-space-background wallpaper - stays visible and animated.
#
# WARNING: this also shows everything else on your visible workspaces, including
# open windows, while the screen is locked (blurred, not hidden, with
# session_lock_blur). Use frames mode (`animated-space-background hyprlock-config --write`)
# if anyone else can see your screen.
#
# Requires, in hyprland.lua:
#     hl.config({ misc = { session_lock_xray = true, session_lock_blur = true } })

background {
    monitor =
    path =
    color = rgba(0, 0, 0, 0.0)
}
";

/// Which Hyprland configuration language the user runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HyprFlavour {
    /// Hyprland >= 0.55: `hyprland.lua`.
    Lua,
    /// Hyprland < 0.55: hyprlang `hyprland.conf`.
    Legacy,
}

/// `hyprland.lua` present -> Lua; only `hyprland.conf` -> legacy; neither -> Lua
/// (current Hyprland creates and reads only `hyprland.lua`).
pub fn hypr_flavour(dir: &Path) -> HyprFlavour {
    if dir.join("hyprland.lua").exists() {
        HyprFlavour::Lua
    } else if dir.join("hyprland.conf").exists() {
        HyprFlavour::Legacy
    } else {
        HyprFlavour::Lua
    }
}

pub fn hypr_lua_snippet() -> Result<String, String> {
    // hl.exec_cmd runs its argument through a shell: shell-quote the path,
    // then Lua-quote the whole command.
    let cmd = lua_quote(&format!("{} run", sh_quote(&exe_checked()?)));
    Ok(format!(
        "-- Managed by `animated-space-background enable`; `animated-space-background disable` empties it.\n\
         -- Load it from ~/.config/hypr/hyprland.lua with:\n\
         --     pcall(require, \"animated-space-background\")\n\
         -- (pcall keeps the rest of hyprland.lua working if this file goes away.)\n\
         \n\
         -- Start the wallpaper once per Hyprland session (not on every config reload).\n\
         hl.on(\"hyprland.start\", function()\n    hl.exec_cmd({cmd})\n\
         end)\n\
         \n\
         -- The wallpaper is a background layer named \"animated-space-background\" (see `hyprctl layers`);\n\
         -- the screensaver is an overlay layer named \"animated-space-background-screensaver\".\n\
         hl.layer_rule({{\n    name = \"animated-space-background-wallpaper\",\n    match = {{ namespace = \"^animated-space-background$\" }},\n    no_anim = true,\n}})\n\
         hl.layer_rule({{\n    name = \"animated-space-background-screensaver\",\n    match = {{ namespace = \"^animated-space-background-screensaver$\" }},\n    no_anim = true,\n    no_screen_share = true,\n}})\n\
         \n\
         -- Quasar crust behind the wallpaper instead of the default Hyprland\n\
         -- wallpaper, so nothing else flashes up before the first frame.\n\
         hl.config({{\n    misc = {{\n        disable_hyprland_logo = true,\n        force_default_wallpaper = 0,\n        background_color = \"rgb(0F0E14)\",\n    }},\n}})\n",
        cmd = cmd
    ))
}

pub fn hypr_legacy_snippet() -> Result<String, String> {
    let exe = sh_quote(&exe_checked()?);
    Ok(format!(
        "# Managed by `animated-space-background enable`; `animated-space-background disable` empties it.\n\
         # Hyprland < 0.55 (hyprlang). Load from hyprland.conf with:\n\
         #     source = ~/.config/hypr/animated-space-background.conf\n\
         exec-once = {exe} run\n\
         layerrule = noanim, ^animated-space-background$\n\
         layerrule = noanim, ^animated-space-background-screensaver$\n\
         misc {{\n    disable_hyprland_logo = true\n    force_default_wallpaper = 0\n    background_color = rgb(0F0E14)\n}}\n",
        exe = exe
    ))
}

const HYPRIDLE_EXAMPLE: &str = "\
# Optional, in ~/.config/hypr/hypridle.conf: screensaver after 5 min idle
# (see /usr/share/animated-space-background/hyprland/hypridle.conf.example for the full chain).
listener {
    timeout = 300
    on-timeout = animated-space-background screensaver
    on-resume = pkill -TERM -f '^([^ ]*/)?animated-space-background screensaver'
}";

fn set_opt_in(on: bool) {
    if let Some(d) = crate::config::config_dir() {
        let p = d.join("enabled");
        if on {
            let _ = std::fs::create_dir_all(&d);
            let _ = std::fs::write(
                &p,
                "written by `animated-space-background enable`; removed by `animated-space-background disable`\n",
            );
        } else {
            let _ = std::fs::remove_file(&p);
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct EnableOptions {
    /// Force the Hyprland config flavour instead of detecting it.
    pub hypr: Option<HyprFlavour>,
    /// `--mode`: stored in config.toml, so every animated-space-background process (the
    /// GNOME/Plasma-launched daemon, hyprlock's reload_cmd) agrees.
    pub mode: Option<crate::scene::Mode>,
    /// `--fetch` / `--no-fetch`: the hourly real-cloud download.
    pub fetch: Option<bool>,
    /// KDE: `--desktop`, `--lock-screen`, `--greeter` (none given: all).
    pub parts: crate::kde::Parts,
    /// KDE: `--lock-after`, `--saver-after`, `--off-after` (minutes).
    pub lock_after: Option<u32>,
    pub saver_after: Option<u32>,
    pub off_after: Option<u32>,
    /// Answers to the station question (every desktop) and, on Cinnamon,
    /// the flares and session questions.
    pub cinnamon: crate::cinnamon::Answers,
}

impl EnableOptions {
    fn kde_flags(&self) -> bool {
        self.parts.any() || self.lock_after.is_some() || self.saver_after.is_some() || self.off_after.is_some()
    }
    fn timeouts(&self) -> crate::kde::Timeouts {
        let d = crate::kde::Timeouts::default();
        crate::kde::Timeouts {
            lock: self.lock_after.unwrap_or(d.lock),
            saver: self.saver_after.unwrap_or(d.saver),
            off: self.off_after.unwrap_or(d.off),
        }
    }
}

const KDE_ONLY: &str = "--desktop, --lock-screen, --greeter and the --*-after timeouts are for KDE Plasma and \
                        GNOME; on Hyprland the idle chain lives in hypridle.conf (see `animated-space-background enable` output)";

/// KDE and GNOME get the full setup with backups (kde.rs, gnome.rs).
fn managed_desk(d: Desk) -> bool {
    matches!(d, Desk::Plasma | Desk::Gnome)
}

fn report_failed(failed: &[String]) -> Result<(), String> {
    if failed.is_empty() {
        return Ok(());
    }
    Err(format!("some parts were not set up:\n  {}\nThe parts that succeeded stay enabled.", failed.join("\n  ")))
}

pub fn enable(opts: EnableOptions) -> Result<(), String> {
    let managed = managed_desk(desk());
    if opts.kde_flags() && !managed {
        return Err(KDE_ONLY.into());
    }
    if managed && rustix::process::geteuid().is_root() {
        return Err(
            "run `animated-space-background enable` as your own user, not as root: it changes your desktop settings \
                    and asks for sudo itself, only for the login screen"
                .into(),
        );
    }
    // KDE and GNOME opt in below, only when a recorded part needs the
    // wallpaper process.
    if !managed {
        set_opt_in(true);
    }
    // Which version to set up: --mode, else ask at a terminal; without a
    // terminal (scripts) the configured mode is kept.
    let mode = match opts.mode {
        Some(m) => Some(m),
        None if interactive() => Some(ask_mode(crate::config::Config::load(None)?.mode)),
        None => None,
    };
    if let Some(m) = mode {
        apply_mode(m, opts.fetch)?;
    }
    // The station, on every desktop, so one `enable` sets everything up;
    // a running wallpaper re-reads config.toml right away.
    if crate::cinnamon::station_step(opts.cinnamon.station)? {
        reload_daemons();
    }
    match desk() {
        Desk::Gnome => {
            let mode = crate::config::Config::load(None).map(|c| c.mode).unwrap_or_default();
            let out = crate::gnome::enable(opts.parts, opts.timeouts(), mode, interactive())?;
            set_opt_in(out.needs_daemon);
            if out.needs_daemon {
                // GNOME 40–46: the static refresh (GNOME 47+ runs the
                // renderer from the extension).
                start_daemon();
            }
            println!(
                "\nUndo with `animated-space-background disable` (add --desktop, --lock-screen or --greeter for one part). \
                 Settings you change later in GNOME Settings are kept."
            );
            report_failed(&out.failed)?;
        }
        Desk::Plasma => {
            let mode = crate::config::Config::load(None).map(|c| c.mode).unwrap_or_default();
            let out = crate::kde::enable(opts.parts, opts.timeouts(), mode, interactive())?;
            set_opt_in(out.needs_daemon);
            if out.needs_daemon {
                start_daemon();
            }
            println!(
                "\nUndo with `animated-space-background disable` (add --desktop, --lock-screen or --greeter for one part). \
                 Settings you change later in System Settings are kept."
            );
            report_failed(&out.failed)?;
        }
        Desk::Hyprland => {
            let d = hypr_dir()?;
            let flavour = opts.hypr.unwrap_or_else(|| hypr_flavour(&d));
            let (file, body, main, line) = match flavour {
                HyprFlavour::Lua => (
                    "animated-space-background.lua",
                    hypr_lua_snippet()?,
                    "hyprland.lua",
                    "pcall(require, \"animated-space-background\")".to_string(),
                ),
                HyprFlavour::Legacy => (
                    "animated-space-background.conf",
                    hypr_legacy_snippet()?,
                    "hyprland.conf",
                    format!("source = {}", d.join("animated-space-background.conf").display()),
                ),
            };
            let p = d.join(file);
            std::fs::write(&p, body).map_err(|e| format!("{}: {e}", p.display()))?;
            println!("wrote {} ({:?} config)", p.display(), flavour);
            hyprlock_config(true, false, None)?;
            start_daemon();
            println!(
                "\nanimated-space-background never edits your own configs. To finish:\n\n\
                 1. {main}: add this line (anywhere at top level):\n       {line}\n\
                 2. {main}: remove the old wallpaper from your autostart\n       \
                 (hyprpaper / swww-daemon / swaybg / mpvpaper), then stop it now:\n       \
                 pkill -x hyprpaper; pkill -x swww-daemon; pkill -x swaybg\n\
                 3. hyprlock.conf: add\n       source = {}\n   \
                 and delete its other `background` blocks.\n\
                 4. Optional screensaver:\n\n{HYPRIDLE_EXAMPLE}\n\n\
                 Full guide: setup/hyprland.md under /usr/share/doc/animated-space-background*/ (or docs/ in the source).",
                d.join("animated-space-background-hyprlock.conf").display()
            );
        }
        Desk::Cinnamon => {
            crate::cinnamon::enable(opts.cinnamon, &sh_quote(&exe_checked()?))?;
            start_daemon();
            println!(
                "\nThe wallpaper starts at every login (XDG autostart). Undo with `animated-space-background disable`."
            );
        }
        Desk::Other => {
            start_daemon();
            println!(
                "Started on this compositor via wlr-layer-shell. Add `animated-space-background run` to your \
                 compositor's autostart to keep it across logins."
            );
        }
    }
    Ok(())
}

pub fn disable(parts: crate::kde::Parts) -> Result<(), String> {
    let d = desk();
    if parts.any() && !managed_desk(d) {
        return Err(KDE_ONLY.into());
    }
    let stop = match d {
        Desk::Plasma => Some(crate::kde::disable(parts, interactive())?),
        Desk::Gnome => Some(crate::gnome::disable(parts, interactive())?),
        _ => None,
    };
    if let Some(stop) = stop {
        if stop {
            set_opt_in(false);
            stop_daemons();
        }
        return Ok(());
    }
    set_opt_in(false);
    match d {
        Desk::Gnome | Desk::Plasma => {}
        Desk::Cinnamon => crate::cinnamon::disable(),
        Desk::Hyprland => {
            // Leave harmless stubs instead of deleting: a `require`/`source`
            // line still in the user's config must never break Hyprland or
            // stop hyprlock from locking.
            if let Ok(d) = hypr_dir() {
                let stubs = [
                    (
                        "animated-space-background.lua",
                        "-- animated-space-background disabled (`animated-space-background enable` restores it).\n",
                    ),
                    (
                        "animated-space-background.conf",
                        "# animated-space-background disabled (`animated-space-background enable` restores it).\n",
                    ),
                    (
                        "animated-space-background-hyprlock.conf",
                        "# animated-space-background disabled: plain Quasar crust lock background.\n\
                         background {\n    monitor =\n    path =\n    color = rgb(0F0E14)\n}\n",
                    ),
                ];
                for (f, stub) in stubs {
                    let p = d.join(f);
                    if p.exists() && std::fs::write(&p, stub).is_ok() {
                        println!("reset {}", p.display());
                    }
                }
                println!(
                    "You can now delete the `pcall(require, \"animated-space-background\")` / `source = ...` lines from \
                     hyprland.lua / hyprland.conf / hyprlock.conf, then those files."
                );
            }
        }
        Desk::Other => {}
    }
    stop_daemons();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_mode_is_set_without_touching_the_rest() {
        use crate::scene::Mode;
        assert_eq!(set_config_mode("", Mode::Real), "mode = \"real\"\n");
        let text = "# mine\nfps = 3.0\n\n[scene]\nseed = 7  # keep\n";
        let out = set_config_mode(text, Mode::Real);
        assert_eq!(out, "# mine\nfps = 3.0\n\nmode = \"real\"\n\n[scene]\nseed = 7  # keep\n");
        // replacing an existing top-level key, not one inside a table
        let out2 = set_config_mode(&out, Mode::Classic);
        assert_eq!(out2.matches("mode = ").count(), 1);
        assert!(out2.contains("mode = \"classic\"") && out2.contains("seed = 7  # keep"));
        let c = crate::config::Config::parse(&out2).unwrap();
        assert_eq!((c.mode, c.fps, c.scene_params().seed), (Mode::Classic, 3.0, 7));
        assert!(frames_block(Path::new("/l.png"), "q", Some(Mode::Real), &crate::config::LockConfig::default())
            .contains("frame --size auto --mode real\n"));
    }

    #[test]
    fn hyprlock_frames_block_covers_every_monitor() {
        let text = frames_block(
            Path::new("/d/lock.png"),
            "'/usr/bin/animated-space-background'",
            None,
            &crate::config::LockConfig::default(),
        );
        let bgs = crate::hyprlock::backgrounds(&crate::hyprlock::parse(&text));
        assert_eq!(bgs.len(), 1);
        assert_eq!(bgs[0].monitor, "", "never tied to a display name");
        assert_eq!(bgs[0].path, "/d/lock.png");
        assert_eq!(bgs[0].reload_cmd, "'/usr/bin/animated-space-background' frame --size auto");
        // Any monitor set passes the check: laptop alone, docked, other dock.
        for outs in [
            vec![("eDP-1", "LG")],
            vec![("eDP-1", "LG"), ("DVI-I-1", "Dell")],
            vec![("DP-3", "BenQ"), ("HDMI-A-1", "LG"), ("eDP-1", "LG")],
        ] {
            let pairs: Vec<(String, String)> = outs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            let (f, _) = crate::hyprlock::check_generated("g", &text, Some(&pairs));
            assert!(f.iter().all(|f| f.level != crate::hyprlock::Level::Fail), "{f:?}");
        }
    }

    #[test]
    fn flavour_detection() {
        let d = std::env::temp_dir().join(format!("qe-hypr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(hypr_flavour(&d), HyprFlavour::Lua, "neither: current Hyprland");
        std::fs::write(d.join("hyprland.conf"), "").unwrap();
        assert_eq!(hypr_flavour(&d), HyprFlavour::Legacy, "conf only");
        std::fs::write(d.join("hyprland.lua"), "").unwrap();
        assert_eq!(hypr_flavour(&d), HyprFlavour::Lua, "both: lua wins");
        std::fs::remove_file(d.join("hyprland.conf")).unwrap();
        assert_eq!(hypr_flavour(&d), HyprFlavour::Lua, "lua only");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn snippets_mention_namespaces() {
        let lua = hypr_lua_snippet().unwrap();
        assert!(lua.contains("hl.on(\"hyprland.start\"") && lua.contains("^animated-space-background$"));
        let conf = hypr_legacy_snippet().unwrap();
        assert!(conf.contains("exec-once") && conf.contains("layerrule = noanim, ^animated-space-background$"));
    }

    #[test]
    fn quoting() {
        assert_eq!(sh_quote("/usr/bin/animated-space-background"), "/usr/bin/animated-space-background");
        assert_eq!(sh_quote("/opt/my apps/q"), "'/opt/my apps/q'");
        assert_eq!(sh_quote("/x/it's $(id)"), "'/x/it'\\''s $(id)'");
        assert_eq!(lua_quote(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(lua_quote("x\ny"), "\"x\\ny\"");
        // Combined, as written into animated-space-background.lua.
        let cmd = lua_quote(&format!("{} run", sh_quote("/opt/it's \"odd\"/animated-space-background")));
        assert_eq!(cmd, r#""'/opt/it'\\''s \"odd\"/animated-space-background' run""#);
    }

    #[test]
    fn comm_is_compared_truncated() {
        // /proc/<pid>/comm holds at most 15 bytes.
        assert!(comm_matches("animated-space-"));
        assert!(!comm_matches("animated-space-background"));
        assert!(!comm_matches("animated-space"));
    }

    #[test]
    fn stale_pid_files_never_signal_other_processes() {
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let d = std::env::temp_dir().join(format!("qe-pid-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("daemon.pid"), format!("{}\n", child.id())).unwrap();
        assert!(!is_own_pid(child.id() as i32));
        stop_daemons_in(&d);
        assert!(child.try_wait().unwrap().is_none(), "unrelated process was signalled");
        assert!(!d.join("daemon.pid").exists(), "stale pid file removed");
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&d);
    }
}
