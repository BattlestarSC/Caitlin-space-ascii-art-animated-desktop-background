//! GNOME setup for `enable` / `disable`: the desktop (the Shell extension on
//! GNOME 47–50, a refreshed still on GNOME 40–46), the idle chain, and, on
//! request only, the GDM login screen.
//!
//! Settings live in dconf. Every key is recorded in a manifest before it is
//! written (`~/.local/share/animated-space-background/gnome-backup/manifest`, the same
//! format and 3-way restore as on KDE, see `kde.rs`); `disable` puts a key
//! back only while it still holds animated-space-background's value.
//!
//! GNOME's lock model (gnome-shell `screenShield.js`): when the session goes
//! idle (`idle-delay`) the shield fades to black and locks; a lock always
//! ends with the screen faded to black, and gnome-settings-daemon then turns
//! the displays off (`SCREENSAVER_TIMEOUT_BLANK`, 30 s). So GNOME has no
//! visible screensaver stage while locked: the animated lock screen shows
//! whenever the user wakes the screen.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::kde::{self, Change, Manifest, Outcome, Part, Parts, Restored, Timeouts, DCONF, WALLPAPER_MARK};

pub const UUID: &str = crate::setup::GNOME_UUID;

/// `org.gnome.settings-daemon.plugins.power` default (gsd schema).
const GSD_AC_SUSPEND_DEFAULT: i64 = 900;

fn dconf_path(schema: &str, key: &str) -> String {
    format!("/{}/{key}", schema.replace('.', "/"))
}

fn dconf(args: &[&str]) -> Result<String, String> {
    let out = Command::new("dconf").args(args).output().map_err(|e| {
        format!(
            "dconf: {e}. Install it (Debian/Ubuntu: `sudo apt install dconf-cli`; EL: `sudo dnf install dconf`) \
             and run this again"
        )
    })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
    } else {
        Err(format!("dconf {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

fn need_dconf() -> Result<(), String> {
    match Command::new("dconf").arg("help").output() {
        Ok(_) => Ok(()),
        Err(e) => Err(format!(
            "dconf: {e}. Install it (Debian/Ubuntu: `sudo apt install dconf-cli`; EL: `sudo dnf install dconf`) \
             and run this again"
        )),
    }
}

/// The user's own value, as GVariant text; None when the key is unset (the
/// schema default applies).
fn read(schema: &str, key: &str) -> Result<Option<String>, String> {
    let v = dconf(&["read", &dconf_path(schema, key)])?;
    Ok((!v.is_empty()).then_some(v))
}

fn write(schema: &str, key: &str, value: Option<&str>) -> Result<(), String> {
    let path = dconf_path(schema, key);
    match value {
        Some(v) => dconf(&["write", &path, v]).map(|_| ()),
        None => dconf(&["reset", &path]).map(|_| ()),
    }
}

/// Whether this GNOME's schema has the key (`picture-uri-dark` is new in 42).
fn has_key(schema: &str, key: &str) -> bool {
    Command::new("gsettings").args(["range", schema, key]).output().map(|o| o.status.success()).unwrap_or(false)
}

fn gsettings_get(schema: &str, key: &str) -> Option<String> {
    let o = Command::new("gsettings").args(["get", schema, key]).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// GVariant text for a string.
pub fn gv_str(v: &str) -> String {
    format!("'{}'", v.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// What the lock part writes: (schema, key, GVariant value as `dconf read`
/// prints it). `suspend` is the current AC suspend (type, timeout).
pub fn lock_settings(t: Timeouts, suspend: (Option<String>, Option<i64>)) -> Vec<(&'static str, &'static str, String)> {
    let mut v = Vec::new();
    if t.lock > 0 {
        // GNOME fades to black and locks when the session goes idle.
        v.push(("org.gnome.desktop.session", "idle-delay", format!("uint32 {}", t.lock * 60)));
        v.push(("org.gnome.desktop.screensaver", "lock-enabled", "true".to_string()));
        v.push(("org.gnome.desktop.screensaver", "lock-delay", "uint32 0".to_string()));
    } else {
        // No automatic lock; the screen still blanks after saver + off.
        let blank = if t.off > 0 { (t.saver + t.off) * 60 } else { 0 };
        v.push(("org.gnome.desktop.session", "idle-delay", format!("uint32 {blank}")));
        v.push(("org.gnome.desktop.screensaver", "lock-enabled", "false".to_string()));
    }
    // Suspend never before 30 minutes after the whole chain (the same time as
    // on KDE). An earlier user setting is raised, a later one kept; "nothing"
    // (never suspend) stays.
    let (kind, timeout) = suspend;
    let chain_end = i64::from(t.lock + t.saver + t.off + 30) * 60;
    let never = kind.as_deref().is_some_and(|k| k.trim_matches('\'') == "nothing");
    let cur = timeout.unwrap_or(GSD_AC_SUSPEND_DEFAULT);
    if !never && cur > 0 && cur < chain_end {
        v.push(("org.gnome.settings-daemon.plugins.power", "sleep-inactive-ac-timeout", chain_end.to_string()));
    }
    v
}

/// Static wallpaper keys (GNOME 40–46). The values name the first of the two
/// files the refresh alternates between; `Change::is_ours` accepts either.
pub fn desktop_settings(data_dir: &Path, has_dark: bool) -> Vec<(&'static str, &'static str, String)> {
    let uri = gv_str(&format!("file://{}", data_dir.join("wallpaper-a.png").display()));
    let mut v = vec![("org.gnome.desktop.background", "picture-uri", uri.clone())];
    if has_dark {
        v.push(("org.gnome.desktop.background", "picture-uri-dark", uri));
    }
    v.push(("org.gnome.desktop.background", "picture-options", "'zoom'".to_string()));
    v
}

pub struct Paths {
    pub backup: PathBuf,
}

impl Paths {
    pub fn from_env() -> Result<Paths, String> {
        Ok(Paths { backup: crate::config::data_dir()?.join("gnome-backup") })
    }
    pub fn manifest(&self) -> PathBuf {
        self.backup.join("manifest")
    }
}

fn manifest_file_ok(f: &str) -> bool {
    f == DCONF
}

/// Record, then write, dconf settings. A value already pointing at a
/// animated-space-background wallpaper with no record of its own (a lost or deleted
/// manifest) is recorded as unset, so `disable` returns to GNOME's default.
fn apply(part: Part, settings: &[(&str, &str, String)], m: &mut Manifest, mpath: &Path) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    for (schema, key, value) in settings {
        let mut old = read(schema, key)?;
        if old.as_deref().is_some_and(|v| v.contains(WALLPAPER_MARK)) {
            old = None;
        }
        changes.push(Change {
            part,
            file: DCONF.into(),
            group: vec![schema.to_string()],
            key: key.to_string(),
            old,
            new: Some(value.clone()),
        });
    }
    let mut next = m.clone();
    next.merge(changes.clone());
    kde::save_manifest(mpath, &next)?;
    for c in &changes {
        write(&c.group[0], &c.key, c.new.as_deref())?;
        // dconf normalises GVariant text; keep exactly what it now holds.
        if let Ok(Some(now)) = read(&c.group[0], &c.key) {
            if Some(&now) != c.new.as_ref() {
                next.changes
                    .iter_mut()
                    .filter(|o| o.file == c.file && o.group == c.group && o.key == c.key)
                    .for_each(|o| o.new = Some(now.clone()));
                kde::save_manifest(mpath, &next)?;
            }
        }
    }
    *m = next;
    Ok(changes)
}

/// 3-way restore of dconf keys.
pub fn restore(changes: &[Change]) -> Result<Vec<(Change, Restored)>, String> {
    let mut out = Vec::new();
    for c in changes.iter().filter(|c| c.file == DCONF) {
        let (schema, key) = (&c.group[0], &c.key);
        let now = read(schema, key)?;
        if c.is_ours(&now) {
            write(schema, key, c.old.as_deref())?;
            out.push((c.clone(), Restored::Reverted));
        } else {
            out.push((c.clone(), Restored::Kept(now)));
        }
    }
    Ok(out)
}

fn extension_enabled() -> bool {
    read("org.gnome.shell", "enabled-extensions").ok().flatten().is_some_and(|v| v.contains(&gv_str(UUID)))
}

fn extension_installed() -> bool {
    let user =
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/gnome-shell/extensions").join(UUID));
    ["/usr/share/gnome-shell/extensions", "/usr/local/share/gnome-shell/extensions"]
        .iter()
        .map(|d| Path::new(d).join(UUID))
        .chain(user)
        .any(|d| d.join("metadata.json").is_file())
}

fn run(args: &[&str]) -> Result<(), String> {
    let out = Command::new(args[0]).args(&args[1..]).output().map_err(|e| format!("{}: {e}", args[0]))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("`{}` failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

fn print_chain(t: Timeouts) {
    if t.lock > 0 {
        println!("  idle chain (on mains power): GNOME locks after {} min without input.", t.lock);
        println!(
            "    GNOME always fades the screen to black when it locks, and the displays turn off 30 s later;\n    \
             the animated lock screen shows when you wake the screen. GNOME has no separate screensaver\n    \
             stage while locked, so --saver-after and --off-after only delay automatic suspend here."
        );
    } else if t.off > 0 {
        println!(
            "  idle chain (on mains power): no automatic lock; the screen blanks after {} min without input.",
            t.saver + t.off
        );
    } else {
        println!("  idle chain: no automatic lock and no automatic blanking.");
    }
}

/// Whether the still refresh (GNOME 40–46) may set the desktop background:
/// the record has the desktop part, or there is no record (0.2.6 and older).
pub fn static_desktop_managed() -> bool {
    let Ok(p) = Paths::from_env() else { return true };
    match kde::load_manifest(&p.manifest(), &manifest_file_ok) {
        Ok(Some(m)) => m.has_part(Part::Desktop),
        _ => true,
    }
}

/// `enable` on GNOME. `explicit.greeter` is required for the GDM login
/// screen; it is never part of the default.
pub fn enable(explicit: Parts, t: Timeouts, mode: crate::scene::Mode, interactive: bool) -> Result<Outcome, String> {
    if rustix::process::geteuid().is_root() {
        return Err(
            "run `animated-space-background enable` as your own user, not as root: it changes your GNOME settings and \
                    asks for sudo itself, only for the login screen"
                .into(),
        );
    }
    let parts = if explicit.any() { explicit } else { Parts { desktop: true, lock: true, greeter: false } };
    need_dconf()?;
    let paths = Paths::from_env()?;
    kde::ensure_private_dir(&paths.backup)?;
    let mpath = paths.manifest();
    let mut m = kde::load_manifest(&mpath, &manifest_file_ok)?.unwrap_or_default();
    println!("GNOME: backups and the restore record: {}", paths.backup.display());
    let mut failed = Vec::new();
    let version = crate::session::gnome_shell_major();
    let live = version.is_some_and(|v| v >= crate::session::GNOME_MIN_EXTENSION);

    if parts.desktop && live {
        let r = (|| -> Result<(), String> {
            if !extension_installed() {
                return Err(format!(
                    "the {UUID} extension is not installed; install the animated-space-background package, log out and \
                     back in once, then run this again"
                ));
            }
            if m.extension.is_none() {
                m.extension = Some(extension_enabled());
                kde::save_manifest(&mpath, &m)?;
            }
            run(&["gnome-extensions", "enable", UUID]).map_err(|e| {
                format!(
                    "{e}\nIf GNOME reports the extension as unknown, log out and back in once after installing \
                     animated-space-background (GNOME discovers new extensions at login)."
                )
            })
        })();
        match r {
            Ok(()) => println!(
                "  desktop: GNOME Shell {}: extension {UUID} enabled (desktop, overview, lock screen){}",
                version.unwrap_or(0),
                if m.extension == Some(true) { "; it was already enabled" } else { "" }
            ),
            Err(e) => failed.push(format!("desktop: {e}")),
        }
    } else if parts.desktop {
        let r = (|| -> Result<Vec<Change>, String> {
            let dir = crate::config::data_dir()?;
            let s = desktop_settings(&dir, has_key("org.gnome.desktop.background", "picture-uri-dark"));
            // The refresh writes the picture itself; the record comes first.
            let changes = apply(Part::Desktop, &s, &mut m, &mpath)?;
            Ok(changes)
        })();
        match r {
            Ok(changes) => {
                kde::report_enable(&changes);
                println!(
                    "  desktop: GNOME Shell {}: a still of the Earth, re-rendered every static_refresh seconds \
                     (also shown, blurred, on the lock screen)",
                    version.map(|v| v.to_string()).unwrap_or_else(|| "?".into())
                );
            }
            Err(e) => failed.push(format!("desktop: {e}")),
        }
    }

    if parts.lock {
        let r = (|| -> Result<Vec<Change>, String> {
            let p = "org.gnome.settings-daemon.plugins.power";
            let suspend = (
                read(p, "sleep-inactive-ac-type")?.or_else(|| gsettings_get(p, "sleep-inactive-ac-type")),
                read(p, "sleep-inactive-ac-timeout")?.and_then(|v| v.trim().parse().ok()),
            );
            apply(Part::Lock, &lock_settings(t, suspend), &mut m, &mpath)
        })();
        match r {
            Ok(changes) => {
                kde::report_enable(&changes);
                print_chain(t);
            }
            Err(e) => failed.push(format!("lock screen: {e}")),
        }
    }

    if parts.greeter {
        match kde::detect_dm(Path::new("/")) {
            Ok(kde::Dm::Gdm) if kde::gdm_style(Path::new("/"), version).is_err() => {
                failed.push(format!("login screen: {}", kde::gdm_style(Path::new("/"), version).unwrap_err()))
            }
            Ok(dm) => {
                let args = kde::greeter_sudo_args(&kde::self_exe(), "enable", crate::frame::auto_size(), mode);
                if kde::run_greeter_helper(&args, interactive) {
                    m.greeter = Some(dm.name().into());
                    kde::save_manifest(&mpath, &m)?;
                } else {
                    failed.push("login screen: not set up (see above)".into());
                }
            }
            Err(e) => failed.push(format!("login screen: {e}")),
        }
    } else if !explicit.any() {
        println!(
            "login screen: GDM is left unchanged by default; `animated-space-background enable --greeter` shows the Earth there"
        );
    }

    Ok(Outcome { needs_daemon: !live && m.has_part(Part::Desktop), failed })
}

/// `disable` on GNOME. Returns whether the wallpaper daemon can stop.
pub fn disable(explicit: Parts, interactive: bool) -> Result<bool, String> {
    if rustix::process::geteuid().is_root() {
        return Err("run `animated-space-background disable` as your own user, not as root".into());
    }
    let parts = explicit.or_all();
    let paths = Paths::from_env()?;
    let mpath = paths.manifest();
    let Some(mut m) = kde::load_manifest(&mpath, &manifest_file_ok)? else {
        return disable_unrecorded(explicit, &mpath);
    };
    let mut failed = Vec::new();
    let mut did = false;
    for p in [Part::Desktop, Part::Lock, Part::Greeter] {
        if explicit.has(p) && !m.has_part(p) {
            println!("{}: `enable` recorded no changes here; left as it is", p.name());
        }
    }

    if parts.desktop && m.has_part(Part::Desktop) {
        let mut ok = true;
        if m.extension == Some(false) {
            match run(&["gnome-extensions", "disable", UUID]) {
                Ok(()) => println!("  desktop: extension {UUID} disabled"),
                Err(e) => {
                    failed.push(format!("desktop: {e}"));
                    ok = false;
                }
            }
        } else if m.extension == Some(true) {
            println!("  desktop: extension {UUID} stays enabled (it was enabled before `enable`)");
        }
        let desk: Vec<Change> = m.changes.iter().filter(|c| c.part == Part::Desktop).cloned().collect();
        if !desk.is_empty() {
            // The static refresh would write its picture straight back.
            crate::setup::stop_daemons();
            match restore(&desk) {
                Ok(rs) => kde::report_restore(&rs),
                Err(e) => {
                    failed.push(format!("desktop: {e}"));
                    ok = false;
                }
            }
        }
        if ok {
            m.drop_part(Part::Desktop);
            did = true;
        }
    }

    if parts.lock && m.has_part(Part::Lock) {
        let lock: Vec<Change> = m.changes.iter().filter(|c| c.part == Part::Lock).cloned().collect();
        match restore(&lock) {
            Ok(rs) => {
                kde::report_restore(&rs);
                m.drop_part(Part::Lock);
                did = true;
            }
            Err(e) => failed.push(format!("lock screen: {e}")),
        }
    }

    if parts.greeter && m.has_part(Part::Greeter) {
        let args = kde::greeter_sudo_args(&kde::self_exe(), "disable", (0, 0), crate::scene::Mode::Classic);
        if kde::run_greeter_helper(&args, interactive) {
            m.greeter = None;
            did = true;
        } else {
            failed.push("login screen: not restored (see above)".into());
        }
    }

    if m.is_empty() {
        let done = kde::retire_dir(&paths.backup)?;
        println!("GNOME: everything restored; the record was moved to {}", done.display());
    } else {
        kde::save_manifest(&mpath, &m)?;
        println!("GNOME: still enabled and recorded in {}:", mpath.display());
        for p in [Part::Desktop, Part::Lock, Part::Greeter].into_iter().filter(|p| m.has_part(*p)) {
            println!("  {}", p.name());
        }
    }
    if !failed.is_empty() {
        return Err(format!("some parts were not restored:\n  {}", failed.join("\n  ")));
    }
    if !did && explicit.any() {
        return Err("nothing to restore for the parts given".into());
    }
    Ok(!m.has_part(Part::Desktop))
}

/// `disable` without a record: `enable` ran with 0.2.6 or older, which only
/// enabled the extension (GNOME 47+) or the opt-in still (GNOME 46 and
/// older) and changed no lock or power setting. Do what 0.2.6's `disable`
/// did; the caller then stops the wallpaper and clears the opt-in.
fn disable_unrecorded(explicit: Parts, mpath: &Path) -> Result<bool, String> {
    if explicit.any() && !explicit.desktop {
        return Err(manual_disable_help(mpath));
    }
    println!(
        "GNOME: no record of `enable` in {} (never run for this account, or the record was deleted).",
        mpath.display()
    );
    let live = crate::session::gnome_shell_major().is_some_and(|v| v >= crate::session::GNOME_MIN_EXTENSION);
    if live {
        match run(&["gnome-extensions", "disable", UUID]) {
            Ok(()) => println!("  desktop: extension {UUID} disabled"),
            Err(e) if extension_enabled() => return Err(format!("{e}\n\n{}", manual_disable_help(mpath))),
            Err(_) => println!("  desktop: extension {UUID} was not enabled"),
        }
    } else {
        println!("  desktop: the wallpaper stops; the background stays on the last still until you pick another");
        println!("    in Settings > Appearance");
    }
    println!("  lock screen and power settings: no record of changes; left as they are");
    Ok(true)
}

pub fn manual_disable_help(manifest: &Path) -> String {
    format!(
        "no record of `animated-space-background enable` for this GNOME account: {} does not exist.\n\
         \n\
         This happens when enable was never run by this user, or the record was deleted.\n\
         Nothing was changed.\n\
         \n\
         To turn animated-space-background off by hand:\n\
         \x20 1. GNOME 47 and newer: gnome-extensions disable {UUID}\n\
         \x20 2. GNOME 46 and older: pkill -f '^([^ ]*/)?animated-space-background run', then pick a background in Settings > Appearance.\n\
         \x20 3. Lock and blank times: Settings > Privacy & Security > Screen Lock, and Settings > Power.\n\
         \x20    Or reset them: gsettings reset org.gnome.desktop.session idle-delay\n\
         \x20 4. Login screen (if set up): sudo animated-space-background greeter disable\n\
         \x20 5. Stop the autostart: rm -f ~/.config/animated-space-background/enabled",
        manifest.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(v: &'a [(&str, &str, String)], key: &str) -> Option<&'a str> {
        v.iter().find(|s| s.1 == key).map(|s| s.2.as_str())
    }

    #[test]
    fn default_chain() {
        let s = lock_settings(Timeouts::default(), (None, None));
        assert_eq!(find(&s, "idle-delay"), Some("uint32 900"));
        assert_eq!(find(&s, "lock-enabled"), Some("true"));
        assert_eq!(find(&s, "lock-delay"), Some("uint32 0"));
        // gsd's default suspend (15 min) is moved past the chain: 100 min.
        assert_eq!(find(&s, "sleep-inactive-ac-timeout"), Some("6000"));
    }

    #[test]
    fn suspend_rules_and_no_lock() {
        let s = lock_settings(Timeouts::default(), (Some("'nothing'".into()), None));
        assert_eq!(find(&s, "sleep-inactive-ac-timeout"), None, "never-suspend stays");
        let s = lock_settings(Timeouts::default(), (None, Some(9000)));
        assert_eq!(find(&s, "sleep-inactive-ac-timeout"), None, "a later suspend stays");
        let s = lock_settings(Timeouts::default(), (None, Some(0)));
        assert_eq!(find(&s, "sleep-inactive-ac-timeout"), None, "0 = never suspend");
        let s = lock_settings(Timeouts { lock: 0, saver: 10, off: 45 }, (None, None));
        assert_eq!(find(&s, "lock-enabled"), Some("false"));
        assert_eq!(find(&s, "idle-delay"), Some("uint32 3300"));
        assert_eq!(find(&s, "lock-delay"), None);
        let s = lock_settings(Timeouts { lock: 0, saver: 10, off: 0 }, (None, None));
        assert_eq!(find(&s, "idle-delay"), Some("uint32 0"));
    }

    #[test]
    fn static_desktop_keys() {
        let s = desktop_settings(Path::new("/h/.local/share/animated-space-background"), false);
        assert_eq!(find(&s, "picture-uri"), Some("'file:///h/.local/share/animated-space-background/wallpaper-a.png'"));
        assert_eq!(find(&s, "picture-uri-dark"), None, "GNOME 40/41 have no dark key");
        assert_eq!(desktop_settings(Path::new("/x"), true).len(), 3);
        assert_eq!(gv_str("it's a\\b"), "'it\\'s a\\\\b'");
    }

    #[test]
    fn dconf_paths() {
        assert_eq!(dconf_path("org.gnome.desktop.session", "idle-delay"), "/org/gnome/desktop/session/idle-delay");
        assert_eq!(
            dconf_path("org.gnome.settings-daemon.plugins.power", "sleep-inactive-ac-timeout"),
            "/org/gnome/settings-daemon/plugins/power/sleep-inactive-ac-timeout"
        );
    }

    #[test]
    fn wallpaper_alternation_counts_as_ours() {
        let c = Change {
            part: Part::Desktop,
            file: DCONF.into(),
            group: vec!["org.gnome.desktop.background".into()],
            key: "picture-uri".into(),
            old: Some("'file:///usr/share/backgrounds/x.png'".into()),
            new: Some("'file:///h/.local/share/animated-space-background/wallpaper-a.png'".into()),
        };
        assert!(c.is_ours(&Some("'file:///h/.local/share/animated-space-background/wallpaper-b.png'".into())));
        assert!(!c.is_ours(&Some("'file:///srv/pics/mine.png'".into())));
        assert!(!c.is_ours(&None));
    }
}
