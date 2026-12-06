//! Desktop detection: decide how `animated-space-background run` presents itself.

use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyDesktop {
    Gnome,
    Plasma5,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// wlr-layer-shell background surfaces (Hyprland, sway, river, niri...).
    Layer,
    /// xdg_toplevel windows adopted by the GNOME Shell extension.
    Window,
    /// Publish grids for the Plasma 6 wallpaper plugin.
    Export,
    /// Periodically re-render a static wallpaper (older GNOME / Plasma 5).
    StaticRefresh(LegacyDesktop),
    /// Cinnamon on X11: desktop-type windows through the X11 presenter.
    X11,
    /// Nothing to do in this session; the message says why.
    Exit(String),
}

pub const GNOME_MIN_EXTENSION: u32 = 47;
pub const PLASMA_PLUGIN_ID: &str = "com.github.battlestarsc.animatedspacebackground";

fn desktops() -> Vec<String> {
    std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

/// First integer in `<prog> --version` output, e.g. "GNOME Shell 47.2" -> 47.
fn major_version(prog: &str) -> Option<u32> {
    let out = Command::new(prog).arg("--version").output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    s.split(|c: char| !c.is_ascii_digit()).find(|t| !t.is_empty())?.parse().ok()
}

pub fn gnome_shell_major() -> Option<u32> {
    major_version("gnome-shell")
}

pub fn plasma_major() -> Option<u32> {
    major_version("plasmashell")
}

/// "plasmashell 6.6.2" -> (6, 6).
pub fn parse_major_minor(s: &str) -> Option<(u32, u32)> {
    let v = s.split_whitespace().find(|t| t.starts_with(|c: char| c.is_ascii_digit()))?;
    let mut it = v.split('.').map(|n| n.parse::<u32>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0)))
}

pub fn plasma_version() -> Option<(u32, u32)> {
    let out = Command::new("plasmashell").arg("--version").output().ok()?;
    parse_major_minor(&String::from_utf8_lossy(&out.stdout))
}

/// Marker written by `animated-space-background enable`: the user opted in on desktops
/// where starting would otherwise change their wallpaper uninvited.
pub fn opted_in() -> bool {
    crate::config::config_dir().is_some_and(|d| d.join("enabled").exists())
}

/// `run --autostart` (the XDG autostart entry, installed for every user)
/// must never take over a wallpaper the user did not ask for.
pub fn detect_autostart() -> Plan {
    match detect() {
        Plan::Export => Plan::Export, // idles until the plugin is selected
        Plan::Exit(m) => Plan::Exit(m),
        _ if opted_in() => detect(),
        _ => Plan::Exit("not enabled for this user (run `animated-space-background enable`)".into()),
    }
}

/// The session is Cinnamon (Linux Mint).
pub fn is_cinnamon() -> bool {
    desktops().iter().any(|x| x == "x-cinnamon" || x == "cinnamon")
}

pub fn detect() -> Plan {
    let d = desktops();
    let has = |n: &str| d.iter().any(|x| x == n);
    let gnome = has("gnome") || (has("ubuntu") && !has("kde"));
    if gnome {
        // Launched by the extension through Meta.WaylandClient (it passes the
        // connection as WAYLAND_SOCKET).
        if std::env::var_os("WAYLAND_SOCKET").is_some() {
            return Plan::Window;
        }
        return match gnome_shell_major() {
            Some(v) if v >= GNOME_MIN_EXTENSION => Plan::Exit(format!(
                "GNOME Shell {v}: the animated-space-background GNOME extension runs the wallpaper \
                 (enable it with `animated-space-background enable`)"
            )),
            _ => Plan::StaticRefresh(LegacyDesktop::Gnome),
        };
    }
    if has("x-cinnamon") || has("cinnamon") {
        // Cinnamon 6.8+ on Wayland: Muffin has wlr-layer-shell, so the
        // layer-shell daemon (untested on Muffin). On X11: the X11 presenter.
        if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some() {
            return Plan::X11;
        }
        return Plan::Layer;
    }
    if has("kde") {
        return match plasma_major() {
            Some(v) if v < 6 => Plan::StaticRefresh(LegacyDesktop::Plasma5),
            _ => Plan::Export,
        };
    }
    Plan::Layer
}

/// Whether the Plasma wallpaper plugin is selected for the desktop or the
/// lock screen (cheap text search of Plasma's own config files).
pub fn plasma_plugin_selected() -> bool {
    let Some(dir) = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
    else {
        return true;
    };
    ["plasma-org.kde.plasma.desktop-appletsrc", "kscreenlockerrc"]
        .iter()
        .any(|f| std::fs::read_to_string(dir.join(f)).map(|t| t.contains(PLASMA_PLUGIN_ID)).unwrap_or(false))
}

/// Plasma 5: the lock-screen image `enable` points kscreenlocker at, in the
/// data dir; the static refresh replaces it with each new frame.
pub const PLASMA5_LOCK_IMAGE: &str = "lockscreen.png";

/// Static fallback: point the legacy desktop at a freshly rendered image.
/// GNOME 3.36 and newer draw the lock screen from the desktop picture
/// (blurred), so only org.gnome.desktop.background is set.
pub fn apply_static_wallpaper(desk: LegacyDesktop, path: &std::path::Path) -> Result<(), String> {
    let uri = format!("file://{}", path.display());
    let run = |args: &[&str]| -> Result<(), String> {
        let st = Command::new(args[0]).args(&args[1..]).status().map_err(|e| format!("{}: {e}", args[0]))?;
        if st.success() {
            Ok(())
        } else {
            Err(format!("{} exited with {st}", args.join(" ")))
        }
    };
    match desk {
        // Only while `enable` recorded the desktop part (or kept no record:
        // set up by 0.2.6 or older); a setting it did not record is never
        // changed.
        LegacyDesktop::Gnome if !crate::gnome::static_desktop_managed() => Ok(()),
        LegacyDesktop::Gnome => {
            run(&["gsettings", "set", "org.gnome.desktop.background", "picture-uri", &uri])?;
            // Absent on GNOME < 42; ignore failures.
            let _ = run(&["gsettings", "set", "org.gnome.desktop.background", "picture-uri-dark", &uri]);
            let _ = run(&["gsettings", "set", "org.gnome.desktop.background", "picture-options", "zoom"]);
            Ok(())
        }
        LegacyDesktop::Plasma5 => {
            if crate::kde::plasma5_desktop_managed() {
                run(&["plasma-apply-wallpaperimage", &path.display().to_string()])?;
            }
            // A stable path for the lock screen (kscreenlockerrc names one
            // file; the desktop alternates between two).
            let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let lock = path.with_file_name(PLASMA5_LOCK_IMAGE);
            crate::export::write_atomic(&lock, &bytes).map_err(|e| format!("{}: {e}", lock.display()))
        }
    }
}
