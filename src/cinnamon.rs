//! Linux Mint / Cinnamon: the interactive `enable`, and the root helper that
//! makes Wayland Cinnamon the default session.
//!
//! `enable` asks (at a terminal; flags answer without asking):
//! 1. show the 1952 ring station? (`[scene] station` in our config.toml);
//! 2. download NASA's solar-flare list hourly for the aurorae? (the opt-in
//!    `animated-space-background-flares.timer`);
//! 3. on an X11 session: keep X11 (the X11 presenter animates it), or make
//!    Wayland Cinnamon the default session from the next login.
//!
//! The session switch changes no desktop setting: Cinnamon keeps its
//! settings in dconf, shared by its X11 and Wayland sessions. It changes
//! only which session LightDM starts: the user's remembered session
//! (AccountsService `XSession`, which LightDM prefers over its own default)
//! and, for users who never logged in, a LightDM drop-in. Both are recorded
//! first in `/var/lib/animated-space-background/session-backup/manifest`, and `disable`
//! puts them back if they are still ours (3-way, as for KDE and GNOME).
//!
//! The helper (`animated-space-background session wayland|restore`) runs only as root
//! through sudo, takes the user from `SUDO_UID` (set by sudo, not by the
//! caller), writes only `/etc/lightdm/lightdm.conf.d/90-animated-space-background.conf`
//! (only if it carries our marker or does not exist) and
//! `/var/lib/animated-space-background/session-backup/`, and calls AccountsService's
//! `SetXSession` with `busctl`.
//!
//! Untested on a real Mint machine (AGENTS.md §6).

use std::path::{Path, PathBuf};
use std::process::Command;

pub const DROPIN: &str = "/etc/lightdm/lightdm.conf.d/90-animated-space-background.conf";
const DROPIN_MARK: &str = "# animated-space-background: default session";
const BACKUP_DIR: &str = "/var/lib/animated-space-background/session-backup";
const WAYLAND_SESSIONS: &str = "/usr/share/wayland-sessions";
const FLARE_TIMER: &str = "animated-space-background-flares.timer";

/// Answers given on the command line; `None` means ask (or keep, without a terminal).
#[derive(Clone, Copy, Debug, Default)]
pub struct Answers {
    pub station: Option<bool>,
    pub flares: Option<bool>,
    /// `Some(true)`: make Wayland the default; `Some(false)`: keep X11.
    pub wayland: Option<bool>,
}

// --- Pure helpers (tested) ---------------------------------------------------

/// The Cinnamon Wayland session among `*.desktop` file names, by preference
/// `cinnamon-wayland`, then any name containing "cinnamon".
pub fn pick_wayland_session(names: &[String]) -> Option<String> {
    let stems: Vec<&str> = names.iter().filter_map(|n| n.strip_suffix(".desktop")).collect();
    stems
        .iter()
        .find(|s| **s == "cinnamon-wayland")
        .or_else(|| stems.iter().find(|s| s.contains("cinnamon")))
        .map(|s| s.to_string())
}

/// `busctl get-property` prints `s "cinnamon"`; returns `cinnamon`.
pub fn parse_busctl_string(out: &str) -> Option<String> {
    let t = out.trim();
    let rest = t.strip_prefix("s ")?.trim();
    let inner = rest.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.replace("\\\"", "\""))
}

/// Session names go into a config file and a D-Bus call: keep them plain.
pub fn valid_session_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

pub fn dropin_text(session: &str) -> String {
    format!(
        "{DROPIN_MARK} (restore with `animated-space-background disable`).\n\
         # Users who never logged in get the Wayland Cinnamon session; the\n\
         # login screen's session menu still offers X11.\n\
         [Seat:*]\nuser-session={session}\n"
    )
}

/// What the helper changed: the user, the previous remembered session
/// (empty = none), whether the drop-in was ours to create, and our session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub uid: u32,
    pub old_xsession: String,
    pub created_dropin: bool,
    pub new_xsession: String,
}

impl Manifest {
    pub fn encode(&self) -> String {
        format!(
            "# animated-space-background session backup v1\nuid {}\nold_xsession {}\ncreated_dropin {}\nnew_xsession {}\n",
            self.uid,
            self.old_xsession,
            u8::from(self.created_dropin),
            self.new_xsession
        )
    }

    pub fn decode(text: &str) -> Result<Manifest, String> {
        let mut uid = None;
        let mut old = None;
        let mut created = None;
        let mut new = None;
        for l in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let (k, v) = l.split_once(' ').map(|(k, v)| (k, v.trim())).unwrap_or((l.trim(), ""));
            match k {
                "uid" => uid = v.parse().ok(),
                "old_xsession" => old = Some(v.to_string()),
                "created_dropin" => created = Some(v == "1"),
                "new_xsession" => new = Some(v.to_string()),
                _ => return Err(format!("unknown line {l:?}")),
            }
        }
        let m = Manifest {
            uid: uid.ok_or("no uid")?,
            old_xsession: old.ok_or("no old_xsession")?,
            created_dropin: created.ok_or("no created_dropin")?,
            new_xsession: new.ok_or("no new_xsession")?,
        };
        let ok = |s: &str| s.is_empty() || valid_session_name(s);
        if !ok(&m.old_xsession) || !valid_session_name(&m.new_xsession) {
            return Err("bad session name".into());
        }
        Ok(m)
    }
}

/// 3-way restore decision for the remembered session: put the old value
/// back only if the current one is still ours.
pub fn restore_xsession(m: &Manifest, current: &str) -> Option<String> {
    (current == m.new_xsession).then(|| m.old_xsession.clone())
}

/// Set `key = value` (a TOML literal) in `[table]` of our own config.toml,
/// keeping every other line; adds the table if missing.
pub fn set_config_key(text: &str, table: &str, key: &str, literal: &str) -> String {
    let header = format!("[{table}]");
    let line = format!("{key} = {literal}");
    let mut out: Vec<String> = Vec::new();
    let mut in_table = false;
    let mut seen_table = false;
    let mut done = false;
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with('[') {
            if in_table && !done {
                // Insert before the next table, after the last non-blank line.
                let at = out.iter().rposition(|x| !x.trim().is_empty()).map_or(out.len(), |i| i + 1);
                out.insert(at, line.clone());
                done = true;
            }
            in_table = t == header;
            seen_table |= in_table;
        }
        if in_table && !done {
            if let Some(rest) = t.strip_prefix(key) {
                if rest.trim_start().starts_with('=') {
                    out.push(line.clone());
                    done = true;
                    continue;
                }
            }
        }
        out.push(l.to_string());
    }
    if !done {
        if !seen_table {
            if out.last().is_some_and(|l| !l.trim().is_empty()) {
                out.push(String::new());
            }
            out.push(header);
        }
        out.push(line);
    }
    out.join("\n") + "\n"
}

// --- User side ---------------------------------------------------------------

fn interactive() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

fn ask_yes_no(question: &str, default: bool) -> bool {
    use std::io::Write;
    print!("{question} {} ", if default { "[Y/n]" } else { "[y/N]" });
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).unwrap_or(0) == 0 {
        return default;
    }
    match line.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" => true,
        "n" | "no" => false,
        _ => default,
    }
}

fn write_config_key(table: &str, key: &str, literal: &str) -> Result<(), String> {
    let path = crate::config::default_path().ok_or("HOME is not set")?;
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let new = set_config_key(&old, table, key, literal);
    crate::config::Config::parse(&new).map_err(|e| format!("{}: {e}", path.display()))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    crate::export::write_atomic(&path, new.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("{}: [{table}] {key} = {literal}", path.display());
    Ok(())
}

fn systemctl_user(args: &[&str]) -> bool {
    Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Turn the hourly flare download on or off (and fetch once when turning on).
pub fn set_flare_download(on: bool, exe: &str) {
    if !on {
        if systemctl_user(&["is-enabled", "--quiet", FLARE_TIMER]) && systemctl_user(&["disable", "--now", FLARE_TIMER])
        {
            println!("Hourly solar-flare download turned off ({FLARE_TIMER}).");
        }
        return;
    }
    let cfg = crate::config::Config::load(None).unwrap_or_default();
    match crate::flares::fetch(crate::flares::FLARE_URL, &cfg.scene_params().flare_filter) {
        Ok(line) => println!("{line}"),
        Err(e) => println!("First flare download failed ({e}); the timer retries hourly."),
    }
    if systemctl_user(&["show-environment"]) && systemctl_user(&["enable", "--now", FLARE_TIMER]) {
        println!("Hourly solar-flare download turned on ({FLARE_TIMER}).");
    } else {
        println!(
            "No systemd user session: add this line with `crontab -e` for the hourly download:\n    \
             17 * * * * {exe} fetch-flares >/dev/null 2>&1"
        );
    }
}

/// `cinnamon --version` prints e.g. "Cinnamon 6.6.4".
fn cinnamon_version() -> Option<(u32, u32)> {
    let out = Command::new("cinnamon").arg("--version").output().ok()?;
    crate::session::parse_major_minor(&String::from_utf8_lossy(&out.stdout))
}

fn wayland_session() -> Option<String> {
    let names: Vec<String> = std::fs::read_dir(WAYLAND_SESSIONS)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect();
    pick_wayland_session(&names)
}

/// `enable`'s station question, on every desktop (planet scene only):
/// `answer` from `--station`/`--no-station`, else asked at a terminal; a
/// script without the option keeps the configured value. Returns true when
/// config.toml changed, so the caller can reload running daemons.
pub fn station_step(answer: Option<bool>) -> Result<bool, String> {
    let cfg = crate::config::Config::load(None)?;
    if cfg.scene_params().kind != crate::scene::Kind::Planet {
        return Ok(false);
    }
    let current = cfg.scene.station.unwrap_or(false);
    let want = match answer {
        Some(v) => v,
        None if interactive() => ask_yes_no(
            "Show the 1952 von Braun ring station orbiting the planet (with a ferry that docks 1-3 times a day)?",
            current,
        ),
        None => return Ok(false),
    };
    if cfg.scene.station == Some(want) {
        return Ok(false);
    }
    write_config_key("scene", "station", if want { "true" } else { "false" })?;
    Ok(want != current)
}

/// The Cinnamon part of `enable`, after the mode and station questions. `exe` is the
/// shell-quoted path of this binary for printed commands.
pub fn enable(a: Answers, exe: &str) -> Result<(), String> {
    let tty = interactive();
    println!("Linux Mint / Cinnamon setup\n");

    let flares = match a.flares {
        Some(v) => Some(v),
        None if tty => Some(ask_yes_no(
            "Show aurorae for real solar flares (downloads NASA's flare list hourly, a few kB, needs curl)?",
            true,
        )),
        None => None,
    };
    if let Some(on) = flares {
        set_flare_download(on, exe);
    }

    let x11 = std::env::var("XDG_SESSION_TYPE").map(|s| s == "x11").unwrap_or(false)
        || (std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some());
    if x11 {
        let ver = cinnamon_version();
        let session = wayland_session();
        println!(
            "\nThis is an X11 session. The wallpaper animates here through its X11 version.\n\
             Wayland Cinnamon is {}.",
            match ver {
                Some((6, m)) if m >= 8 => "fully supported from Cinnamon 6.8 (Linux Mint 23)",
                Some(_) => "experimental before Cinnamon 6.8 (Linux Mint 22.x)",
                None => "supported from Cinnamon 6.8 (Linux Mint 23)",
            }
        );
        let want = match (a.wayland, &session) {
            (_, None) => {
                println!("No Wayland Cinnamon session is installed ({WAYLAND_SESSIONS}): keeping X11.");
                false
            }
            (Some(v), Some(_)) => v,
            (None, Some(_)) if tty => {
                let modern = matches!(ver, Some((6, m)) if m >= 8) || matches!(ver, Some((maj, _)) if maj > 6);
                ask_yes_no(
                    "Make Wayland Cinnamon your default session from the next login? Your settings, panels and \
                     applets stay as they are; X11 stays in the login screen's session menu (asks for sudo)",
                    modern,
                )
            }
            (None, Some(_)) => false,
        };
        if want {
            let args = ["sudo", "--", exe_unquoted().as_str(), "session", "wayland"].map(str::to_string);
            if tty {
                println!("running: {}", args.join(" "));
                let ok = Command::new(&args[0]).args(&args[1..]).status().is_ok_and(|s| s.success());
                if !ok {
                    println!("The session was not changed. To retry: {}", args.join(" "));
                }
            } else {
                println!("Changing the session needs root and a terminal. Run:\n    {}", args.join(" "));
            }
        } else if session.is_some() {
            println!("Keeping X11.");
        }
    }
    println!(
        "\nWhat runs where (chosen again at every login, so switching sessions needs no new setup):\n  \
         X11 session:     the X11 version (desktop windows behind your icons)\n  \
         Wayland session: the layer-shell wallpaper (Cinnamon 6.8+); without layer shell,\n                   \
         the X11 version through XWayland\n\
         This session: {}.",
        if x11 { "X11" } else { "Wayland" }
    );
    Ok(())
}

fn exe_unquoted() -> String {
    crate::kde::self_exe()
}

/// The Cinnamon part of `disable`: flare timer off, session restored.
pub fn disable() {
    set_flare_download(false, "");
    if Path::new(BACKUP_DIR).join("manifest").exists() {
        let args = ["sudo", "--", exe_unquoted().as_str(), "session", "restore"].map(str::to_string);
        if interactive() {
            println!("Restoring the default session: {}", args.join(" "));
            let _ = Command::new(&args[0]).args(&args[1..]).status();
        } else {
            println!("To restore the previous default session, run:\n    {}", args.join(" "));
        }
    }
}

// --- Root side -----------------------------------------------------------------

fn user_path(uid: u32) -> String {
    format!("/org/freedesktop/Accounts/User{uid}")
}

fn get_xsession(uid: u32) -> Result<String, String> {
    let out = Command::new("busctl")
        .args(["--system", "get-property", "org.freedesktop.Accounts", &user_path(uid)])
        .args(["org.freedesktop.Accounts.User", "XSession"])
        .output()
        .map_err(|e| format!("busctl: {e}"))?;
    if !out.status.success() {
        return Err(format!("AccountsService: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    parse_busctl_string(&String::from_utf8_lossy(&out.stdout)).ok_or_else(|| "AccountsService: odd reply".into())
}

fn set_xsession(uid: u32, s: &str) -> Result<(), String> {
    if !(s.is_empty() || valid_session_name(s)) {
        return Err(format!("refusing session name {s:?}"));
    }
    let st = Command::new("busctl")
        .args(["--system", "call", "org.freedesktop.Accounts", &user_path(uid)])
        .args(["org.freedesktop.Accounts.User", "SetXSession", "s", s])
        .status()
        .map_err(|e| format!("busctl: {e}"))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!("AccountsService SetXSession failed ({st})"))
    }
}

fn sudo_uid() -> Result<u32, String> {
    let uid: u32 = std::env::var("SUDO_UID")
        .ok()
        .and_then(|v| v.parse().ok())
        .ok_or("run this through sudo from your own account (SUDO_UID is not set)")?;
    if uid == 0 {
        return Err("SUDO_UID is root: run `animated-space-background enable` as your own user".into());
    }
    Ok(uid)
}

/// `animated-space-background session wayland|restore` (root, through sudo).
pub fn session_cmd(action: Option<&str>) -> Result<(), String> {
    if !rustix::process::geteuid().is_root() {
        return Err("`animated-space-background session` must run as root (enable/disable call it through sudo)".into());
    }
    let uid = sudo_uid()?;
    let manifest_path = PathBuf::from(BACKUP_DIR).join("manifest");
    match action {
        Some("wayland") => {
            let session = wayland_session().ok_or("no Cinnamon session in /usr/share/wayland-sessions")?;
            if !valid_session_name(&session) {
                return Err(format!("odd session name {session:?}"));
            }
            let current = get_xsession(uid)?;
            let dropin = Path::new(DROPIN);
            let lightdm = Path::new("/etc/lightdm").is_dir();
            let ours = |p: &Path| std::fs::read_to_string(p).is_ok_and(|t| t.starts_with(DROPIN_MARK));
            if dropin.exists() && !ours(dropin) {
                return Err(format!("{DROPIN} exists and is not ours; not touching it"));
            }
            // Record first; keep the first "old" on a repeated run.
            let m = match std::fs::read_to_string(&manifest_path).ok().map(|t| Manifest::decode(&t)) {
                Some(Ok(m)) if m.uid == uid => Manifest { new_xsession: session.clone(), ..m },
                _ => Manifest {
                    uid,
                    old_xsession: current.clone(),
                    created_dropin: lightdm && !dropin.exists(),
                    new_xsession: session.clone(),
                },
            };
            std::fs::create_dir_all(BACKUP_DIR).map_err(|e| format!("{BACKUP_DIR}: {e}"))?;
            crate::export::write_atomic(&manifest_path, m.encode().as_bytes())
                .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
            if lightdm {
                if let Some(dir) = dropin.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                crate::export::write_atomic(dropin, dropin_text(&session).as_bytes())
                    .map_err(|e| format!("{DROPIN}: {e}"))?;
                println!("wrote {DROPIN}");
            } else {
                println!("LightDM not found: only your own default session is changed");
            }
            set_xsession(uid, &session)?;
            println!(
                "Your default session is now {session:?} (was {:?}). Log out and back in to use it.",
                if current.is_empty() { "unset" } else { current.as_str() }
            );
            Ok(())
        }
        Some("restore") => {
            let text = match std::fs::read_to_string(&manifest_path) {
                Ok(t) => t,
                Err(_) => {
                    println!("No session change recorded; nothing to restore.");
                    return Ok(());
                }
            };
            let m = Manifest::decode(&text)?;
            if m.uid != uid {
                return Err(format!("the recorded change belongs to uid {}, not {uid}", m.uid));
            }
            let current = get_xsession(uid)?;
            match restore_xsession(&m, &current) {
                Some(old) => {
                    set_xsession(uid, &old)?;
                    println!("Default session restored to {:?}.", if old.is_empty() { "unset" } else { &old });
                }
                None => println!("Default session {current:?} was changed since; keeping it."),
            }
            let dropin = Path::new(DROPIN);
            if m.created_dropin && std::fs::read_to_string(dropin).is_ok_and(|t| t.starts_with(DROPIN_MARK)) {
                std::fs::remove_file(dropin).map_err(|e| format!("{DROPIN}: {e}"))?;
                println!("removed {DROPIN}");
            }
            let done = PathBuf::from(format!("{BACKUP_DIR}.restored-{}", crate::now() as u64));
            let _ = std::fs::rename(BACKUP_DIR, &done);
            Ok(())
        }
        _ => Err("usage: animated-space-background session wayland|restore (as root, through sudo)".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_cinnamon_wayland_session() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            pick_wayland_session(&v(&["gnome.desktop", "cinnamon-wayland.desktop", "cinnamon2d.desktop"])),
            Some("cinnamon-wayland".into())
        );
        assert_eq!(pick_wayland_session(&v(&["cinnamon-wayland-x.desktop"])), Some("cinnamon-wayland-x".into()));
        assert_eq!(pick_wayland_session(&v(&["gnome.desktop", "README"])), None);
    }

    #[test]
    fn busctl_strings() {
        assert_eq!(parse_busctl_string("s \"cinnamon\"\n"), Some("cinnamon".into()));
        assert_eq!(parse_busctl_string("s \"\""), Some(String::new()));
        assert_eq!(parse_busctl_string("b true"), None);
        assert!(valid_session_name("cinnamon-wayland"));
        assert!(!valid_session_name("x; rm -rf /"));
        assert!(!valid_session_name(""));
    }

    #[test]
    fn manifest_round_trip_and_three_way_restore() {
        let m = Manifest {
            uid: 1000,
            old_xsession: "cinnamon".into(),
            created_dropin: true,
            new_xsession: "cinnamon-wayland".into(),
        };
        assert_eq!(Manifest::decode(&m.encode()).unwrap(), m);
        assert_eq!(restore_xsession(&m, "cinnamon-wayland"), Some("cinnamon".into()));
        // The user picked another session since: keep theirs.
        assert_eq!(restore_xsession(&m, "xfce"), None);
        let unset = Manifest { old_xsession: String::new(), ..m.clone() };
        assert_eq!(Manifest::decode(&unset.encode()).unwrap(), unset);
        assert!(Manifest::decode("uid 1000\nold_xsession a;b\ncreated_dropin 0\nnew_xsession c\n").is_err());
        assert!(Manifest::decode("bogus 1\n").is_err());
    }

    #[test]
    fn dropin_is_marked() {
        let t = dropin_text("cinnamon-wayland");
        assert!(t.starts_with(DROPIN_MARK));
        assert!(t.contains("[Seat:*]\nuser-session=cinnamon-wayland\n"));
    }

    #[test]
    fn config_keys_are_set_in_their_table() {
        assert_eq!(set_config_key("", "scene", "station", "true"), "[scene]\nstation = true\n");
        let t = "mode = \"real\"\n\n[scene]\n# comment\nstation = false\nseed = 1\n\n[lock]\nfps = 1\n";
        assert_eq!(
            set_config_key(t, "scene", "station", "true"),
            "mode = \"real\"\n\n[scene]\n# comment\nstation = true\nseed = 1\n\n[lock]\nfps = 1\n"
        );
        let t2 = "[scene]\nseed = 1\n\n[lock]\nfps = 1\n";
        assert_eq!(
            set_config_key(t2, "scene", "station", "true"),
            "[scene]\nseed = 1\nstation = true\n\n[lock]\nfps = 1\n"
        );
        let t3 = "[lock]\nfps = 1\n";
        assert_eq!(set_config_key(t3, "scene", "station", "false"), "[lock]\nfps = 1\n\n[scene]\nstation = false\n");
        // `stations = …` is another key.
        let t4 = "[scene]\nstations = 1\n";
        assert_eq!(set_config_key(t4, "scene", "station", "true"), "[scene]\nstations = 1\nstation = true\n");
        for out in [set_config_key(t, "scene", "station", "true"), set_config_key(t3, "scene", "station", "false")] {
            crate::config::Config::parse(&out).unwrap();
        }
    }
}
