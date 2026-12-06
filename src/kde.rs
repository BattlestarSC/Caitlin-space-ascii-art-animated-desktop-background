//! KDE Plasma 6 setup for `enable` / `disable`: the desktop wallpaper, the
//! lock screen with its idle chain (lock -> screensaver -> displays off), and
//! the login screen (greeter).
//!
//! Every change is recorded before it is made. A full copy of each file is
//! taken the first time (`kde-backup/<file>.before-enable`), plus a
//! manifest of key / value before / value written. `disable` restores a key
//! only while it still holds the value animated-space-background wrote, so changes the
//! user made afterwards (in System Settings or by hand) are kept.
//!
//! Desktop and lock screen are per-user files under `$XDG_CONFIG_HOME`. The
//! greeter is system-wide: `greeter` runs as root through sudo and
//! writes only a drop-in file (Plasma Login Manager) or the theme's
//! `theme.conf.user` (SDDM), with its own manifest in `/var/lib/animated-space-background`.

use std::path::{Path, PathBuf};

use crate::kconfig::{self, Doc};
use crate::session::PLASMA_PLUGIN_ID;

pub const IMAGE_PLUGIN: &str = "org.kde.image";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Desktop,
    Lock,
    Greeter,
}

impl Part {
    pub fn name(self) -> &'static str {
        match self {
            Part::Desktop => "desktop",
            Part::Lock => "lock",
            Part::Greeter => "greeter",
        }
    }
    fn parse(s: &str) -> Option<Part> {
        match s {
            "desktop" => Some(Part::Desktop),
            "lock" => Some(Part::Lock),
            "greeter" => Some(Part::Greeter),
            _ => None,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Part::Desktop => "desktop",
            Part::Lock => "lock screen",
            Part::Greeter => "login screen",
        }
    }
}

/// Which parts `enable`/`disable` act on. No flag means all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Parts {
    pub desktop: bool,
    pub lock: bool,
    pub greeter: bool,
}

impl Parts {
    pub const ALL: Parts = Parts { desktop: true, lock: true, greeter: true };
    pub fn any(self) -> bool {
        self.desktop || self.lock || self.greeter
    }
    /// The parts given on the command line, or all of them.
    pub fn or_all(self) -> Parts {
        if self.any() {
            self
        } else {
            Parts::ALL
        }
    }
    pub fn has(self, p: Part) -> bool {
        match p {
            Part::Desktop => self.desktop,
            Part::Lock => self.lock,
            Part::Greeter => self.greeter,
        }
    }
}

/// The idle chain, in minutes. Each stage counts from the previous one:
/// lock after `lock` idle minutes, the screensaver `saver` minutes later,
/// displays off `off` minutes after that. 0 turns a stage off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
    pub lock: u32,
    pub saver: u32,
    pub off: u32,
}

impl Default for Timeouts {
    fn default() -> Self {
        Timeouts { lock: 15, saver: 10, off: 45 }
    }
}

pub const MAX_MINUTES: u32 = 24 * 60;

pub fn parse_minutes(flag: &str, v: &str) -> Result<u32, String> {
    match v.trim().parse::<u32>() {
        Ok(m) if m <= MAX_MINUTES => Ok(m),
        _ => Err(format!("{flag}: expected whole minutes from 0 to {MAX_MINUTES}, got {v:?}")),
    }
}

impl Timeouts {
    /// Minutes after the last input when the displays turn off (0 = never).
    pub fn off_total(self) -> u32 {
        if self.off == 0 {
            0
        } else {
            self.lock + self.saver + self.off
        }
    }
}

/// One key animated-space-background set: its value before the first `enable` (None:
/// absent) and the value written (None: deleted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub part: Part,
    pub file: String,
    pub group: Vec<String>,
    pub key: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

impl Change {
    fn group_refs(&self) -> Vec<&str> {
        self.group.iter().map(String::as_str).collect()
    }
    fn same_key(&self, o: &Change) -> bool {
        self.file == o.file && self.group == o.group && self.key == o.key
    }
    fn describe(&self) -> String {
        if self.file == DCONF {
            return format!("{} {}", self.group.first().map(String::as_str).unwrap_or(""), self.key);
        }
        format!("{} {} {}", self.file, kconfig::header(&self.group_refs()), self.key)
    }

    /// The current value still counts as animated-space-background's: equal to what was
    /// written, or (static wallpapers, which alternate between two files)
    /// another of animated-space-background's wallpaper files.
    pub fn is_ours(&self, now: &Option<String>) -> bool {
        if *now == self.new {
            return true;
        }
        let ours = |v: &Option<String>| v.as_deref().is_some_and(|v| v.contains(WALLPAPER_MARK));
        ours(&self.new) && ours(now)
    }
}

/// `file` of a change kept in dconf (GNOME settings): `group` is the
/// GSettings schema, values are GVariant text as `dconf read` prints it.
pub const DCONF: &str = "dconf";

/// Part of every static wallpaper path (`~/.local/share/animated-space-background/wallpaper-{a,b}.png`).
pub const WALLPAPER_MARK: &str = "/animated-space-background/wallpaper-";

/// A desktop (one per screen and activity) and its wallpaper plugin before
/// `enable`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopChange {
    pub id: u32,
    pub old: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Manifest {
    pub changes: Vec<Change>,
    pub desktops: Vec<DesktopChange>,
    /// Plasma 5: each desktop's Image wallpaper file before `enable`.
    pub desktop_images: Vec<(u32, String)>,
    /// GNOME: whether the extension was already enabled before `enable`.
    pub extension: Option<bool>,
    /// The display manager whose greeter `enable` set up.
    pub greeter: Option<String>,
}

const MANIFEST_HEAD: &str = "\
# animated-space-background KDE manifest, format 1. Written by `animated-space-background enable`;
# `animated-space-background disable` restores from it. Do not edit.
# key  <part> <file> <group> <key> <value before enable> <value written>
#      values: `-` = absent / deleted, `=text` = that text (KConfig escapes)
# desktop  <desktop id> <wallpaper plugin before enable>
# desktop-image  <desktop id> <Image wallpaper file before enable> (Plasma 5)
# extension  <1 if the GNOME extension was enabled before enable, else 0>
# greeter  <display manager>
";

fn enc(v: &Option<String>) -> String {
    match v {
        None => "-".into(),
        Some(s) => format!("={}", kconfig::escape(s)),
    }
}

fn dec(v: &str) -> Result<Option<String>, String> {
    match v {
        "-" => Ok(None),
        _ => v.strip_prefix('=').map(|s| Some(kconfig::unescape(s))).ok_or_else(|| format!("bad value {v:?}")),
    }
}

/// GSettings schema ids animated-space-background may change (and nothing else, so a
/// tampered manifest cannot reach other settings).
pub const SCHEMAS: [&str; 5] = [
    "org.gnome.desktop.session",
    "org.gnome.desktop.screensaver",
    "org.gnome.desktop.background",
    "org.gnome.settings-daemon.plugins.power",
    "org.gnome.shell",
];

fn schema_ok(s: &str) -> bool {
    SCHEMAS.contains(&s)
}

/// Plugin ids are reverse-DNS names; anything else is refused, so a value
/// from plasmashell or the manifest can be put in a script safely.
fn plugin_id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 200 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl Manifest {
    pub fn render(&self) -> String {
        let mut s = String::from(MANIFEST_HEAD);
        for c in &self.changes {
            s.push_str(&format!(
                "key\t{}\t{}\t{}\t{}\t{}\t{}\n",
                c.part.name(),
                c.file,
                kconfig::header(&c.group_refs()),
                c.key,
                enc(&c.old),
                enc(&c.new)
            ));
        }
        for d in &self.desktops {
            s.push_str(&format!("desktop\t{}\t{}\n", d.id, d.old));
        }
        for (id, img) in &self.desktop_images {
            s.push_str(&format!("desktop-image\t{id}\t{}\n", enc(&Some(img.clone()))));
        }
        if let Some(e) = self.extension {
            s.push_str(&format!("extension\t{}\n", u8::from(e)));
        }
        if let Some(g) = &self.greeter {
            s.push_str(&format!("greeter\t{g}\n"));
        }
        s
    }

    /// `files`: the file names allowed in `key` lines (user manifest: the
    /// rc names; root manifest: absolute paths it wrote itself).
    pub fn parse(text: &str, file_ok: &dyn Fn(&str) -> bool) -> Result<Manifest, String> {
        let mut m = Manifest::default();
        for (n, line) in text.lines().enumerate() {
            let err = |what: &str| format!("line {}: {what}", n + 1);
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            match f[0] {
                "key" if f.len() == 7 => {
                    let part = Part::parse(f[1]).ok_or_else(|| err("unknown part"))?;
                    if !file_ok(f[2]) {
                        return Err(err(&format!("unexpected file {:?}", f[2])));
                    }
                    let group = if f[2] == DCONF {
                        // A GSettings schema id, kept in KConfig header form.
                        crate::kconfig::parse_group(f[3])
                            .filter(|g| g.len() == 1 && schema_ok(&g[0]))
                            .ok_or_else(|| err("bad schema"))?
                    } else {
                        crate::kconfig::parse_group(f[3]).ok_or_else(|| err("bad group"))?
                    };
                    m.changes.push(Change {
                        part,
                        file: f[2].to_string(),
                        group,
                        key: f[4].to_string(),
                        old: dec(f[5]).map_err(|e| err(&e))?,
                        new: dec(f[6]).map_err(|e| err(&e))?,
                    });
                }
                "desktop" if f.len() == 3 => {
                    let id = f[1].parse().map_err(|_| err("bad desktop id"))?;
                    if !plugin_id_ok(f[2]) {
                        return Err(err("bad plugin id"));
                    }
                    m.desktops.push(DesktopChange { id, old: f[2].to_string() });
                }
                "desktop-image" if f.len() == 3 => {
                    let id = f[1].parse().map_err(|_| err("bad desktop id"))?;
                    let img = dec(f[2]).map_err(|e| err(&e))?.unwrap_or_default();
                    m.desktop_images.push((id, img));
                }
                "extension" if f.len() == 2 => m.extension = Some(f[1] == "1"),
                "greeter" if f.len() == 2 => m.greeter = Some(f[1].to_string()),
                _ => return Err(err("unrecognised line")),
            }
        }
        Ok(m)
    }

    /// Add this enable's changes. A key recorded by an earlier enable keeps
    /// its original "before" value; only the written value is updated.
    pub fn merge(&mut self, changes: Vec<Change>) {
        for c in changes {
            match self.changes.iter_mut().find(|o| o.same_key(&c)) {
                Some(o) => {
                    o.new = c.new;
                    o.part = c.part;
                }
                None => self.changes.push(c),
            }
        }
    }

    pub fn has_part(&self, p: Part) -> bool {
        match p {
            Part::Desktop => {
                !self.desktops.is_empty()
                    || self.extension.is_some()
                    || self.changes.iter().any(|c| c.part == Part::Desktop)
            }
            Part::Greeter => self.greeter.is_some(),
            Part::Lock => self.changes.iter().any(|c| c.part == Part::Lock),
        }
    }

    /// Forget a part after it was restored.
    pub fn drop_part(&mut self, p: Part) {
        self.changes.retain(|c| c.part != p);
        match p {
            Part::Desktop => {
                self.desktops.clear();
                self.desktop_images.clear();
                self.extension = None;
            }
            Part::Greeter => self.greeter = None,
            Part::Lock => {}
        }
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
            && self.desktops.is_empty()
            && self.desktop_images.is_empty()
            && self.extension.is_none()
            && self.greeter.is_none()
    }
}

/// What a lock-screen enable writes, given the current files.
/// Returned as (file, group, key, value to write).
pub fn lock_settings(
    t: Timeouts,
    power: &Doc,
    plasma: Option<(u32, u32)>,
) -> Vec<(&'static str, Vec<&'static str>, &'static str, Option<String>)> {
    let mut v: Vec<(&'static str, Vec<&'static str>, &'static str, Option<String>)> = vec![
        ("kscreenlockerrc", vec!["Greeter"], "WallpaperPlugin", Some(PLASMA_PLUGIN_ID.into())),
        ("kscreenlockerrc", vec!["Daemon"], "Autolock", Some((t.lock > 0).to_string())),
    ];
    // The Breeze lock screen hides its password field 10 s after the last
    // input. Hiding the clock with it leaves only the Earth: the screensaver.
    // Plasma 6.6 added `hideClockWhenIdle` and made `alwaysShowClock=false`
    // mean "never show a clock"; before 6.6 that was the only switch.
    let lnf = vec!["Greeter", "LnF", "General"];
    if plasma.map_or(true, |v| v >= (6, 6)) {
        v.push(("kscreenlockerrc", lnf, "hideClockWhenIdle", Some("true".into())));
    } else {
        v.push(("kscreenlockerrc", lnf, "alwaysShowClock", Some("false".into())));
    }
    if t.lock > 0 {
        v.push(("kscreenlockerrc", vec!["Daemon"], "Timeout", Some(t.lock.to_string())));
    }
    // PowerDevil, "AC" profile (mains power, and machines without a
    // battery). Its defaults would turn the displays off after 10 minutes
    // and suspend after 15, before the lock screen is ever seen.
    let disp = vec!["AC", "Display"];
    if t.off > 0 {
        let total = t.off_total() * 60;
        v.push(("powerdevilrc", disp.clone(), "TurnOffDisplayWhenIdle", Some("true".into())));
        v.push(("powerdevilrc", disp.clone(), "TurnOffDisplayIdleTimeoutSec", Some(total.to_string())));
        // Counted from the moment the screen locks (PowerDevil's dpms action).
        v.push((
            "powerdevilrc",
            disp.clone(),
            "TurnOffDisplayIdleTimeoutWhenLockedSec",
            Some(((t.saver + t.off) * 60).to_string()),
        ));
        // Dim one minute before the displays go off, not over the animation.
        if total >= 120 {
            v.push(("powerdevilrc", disp.clone(), "DimDisplayIdleTimeoutSec", Some((total - 60).to_string())));
        }
    } else {
        v.push(("powerdevilrc", disp.clone(), "TurnOffDisplayWhenIdle", Some("false".into())));
        v.push(("powerdevilrc", disp.clone(), "DimDisplayWhenIdle", Some("false".into())));
    }
    // Never suspend before the chain has finished: at least 30 minutes after
    // its last stage. An earlier user setting is raised, a later one kept;
    // whether to suspend at all stays the user's choice.
    let chain_end = (t.lock + t.saver + t.off + 30) * 60;
    let susp = vec!["AC", "SuspendAndShutdown"];
    let current = power
        .get(&susp, "AutoSuspendIdleTimeoutSec")
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(POWERDEVIL_AC_SUSPEND_DEFAULT);
    if current < chain_end {
        v.push(("powerdevilrc", susp, "AutoSuspendIdleTimeoutSec", Some(chain_end.to_string())));
    }
    v
}

/// PowerDevil's built-in AC auto-suspend delay on desktops and laptops
/// (powerdevilsettingsdefaults.cpp), used when powerdevilrc does not set one.
const POWERDEVIL_AC_SUSPEND_DEFAULT: u32 = 900;

/// Plasma 5 (5.27, Kubuntu 24.04): what a lock-screen enable writes.
/// The lock screen shows the static frame `lock_image` (Plasma 5 cannot run
/// the Plasma 6 plugin). PowerDevil 5 keeps its profiles in
/// powermanagementprofilesrc: `[AC][DPMSControl] idleTime` in seconds,
/// `[AC][DimDisplay]` and `[AC][SuspendSession] idleTime` in milliseconds,
/// all counted from the last input (it has no separate timer after locking).
/// `pm` is None when that file does not exist yet: PowerDevil writes its
/// defaults there at the first login, and a file holding only our keys
/// would drop all its other defaults, so the power keys are left out.
pub fn lock_settings_plasma5(
    t: Timeouts,
    pm: Option<&Doc>,
    lock_image: &Path,
) -> Vec<(&'static str, Vec<&'static str>, &'static str, Option<String>)> {
    let mut v: Vec<(&'static str, Vec<&'static str>, &'static str, Option<String>)> = vec![
        ("kscreenlockerrc", vec!["Greeter"], "WallpaperPlugin", Some(IMAGE_PLUGIN.into())),
        (
            "kscreenlockerrc",
            vec!["Greeter", "Wallpaper", IMAGE_PLUGIN, "General"],
            "Image",
            Some(format!("file://{}", lock_image.display())),
        ),
        ("kscreenlockerrc", vec!["Greeter", "LnF", "General"], "alwaysShowClock", Some("false".into())),
        ("kscreenlockerrc", vec!["Daemon"], "Autolock", Some((t.lock > 0).to_string())),
    ];
    if t.lock > 0 {
        v.push(("kscreenlockerrc", vec!["Daemon"], "Timeout", Some(t.lock.to_string())));
    }
    let Some(pm) = pm else { return v };
    if t.off > 0 {
        let total = t.off_total() * 60;
        v.push((PM5, vec!["AC", "DPMSControl"], "idleTime", Some(total.to_string())));
        if total >= 120 {
            v.push((PM5, vec!["AC", "DimDisplay"], "idleTime", Some(((total - 60) * 1000).to_string())));
        }
    } else {
        v.push((PM5, vec!["AC", "DPMSControl"], "idleTime", None));
        v.push((PM5, vec!["AC", "DimDisplay"], "idleTime", None));
    }
    // Suspend only when configured (PowerDevil 5 needs idleTime and
    // suspendType); raised to 30 minutes after the chain, never lowered.
    let susp = vec!["AC", "SuspendSession"];
    let chain_end_ms = u64::from(t.lock + t.saver + t.off + 30) * 60_000;
    if let Some(cur) = pm.get(&susp, "idleTime").and_then(|v| v.trim().parse::<u64>().ok()) {
        if cur > 0 && cur < chain_end_ms {
            v.push((PM5, susp, "idleTime", Some(chain_end_ms.to_string())));
        }
    }
    v
}

/// The user files animated-space-background may change.
pub const USER_FILES: [&str; 3] = ["kscreenlockerrc", "powerdevilrc", PM5];

/// Plasma 5's PowerDevil profiles.
pub const PM5: &str = "powermanagementprofilesrc";

pub fn user_file_ok(f: &str) -> bool {
    USER_FILES.contains(&f)
}

/// Where the per-user files live.
#[derive(Debug, Clone)]
pub struct Paths {
    pub config_home: PathBuf,
    pub backup: PathBuf,
}

impl Paths {
    pub fn from_env() -> Result<Paths, String> {
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .ok_or("neither XDG_CONFIG_HOME nor HOME is set")?;
        Ok(Paths { config_home, backup: crate::config::data_dir()?.join("kde-backup") })
    }
    pub fn manifest(&self) -> PathBuf {
        self.backup.join("manifest")
    }
    fn file(&self, name: &str) -> PathBuf {
        self.config_home.join(name)
    }
}

fn read_opt(p: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(p) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

/// Replace a file atomically, keeping its permissions; a symlink (dotfile
/// managers) is followed so the link itself survives.
pub fn write_keep(path: &Path, text: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let target = match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => {
            std::fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?
        }
        _ => path.to_path_buf(),
    };
    let mode = std::fs::metadata(&target).ok().map(|m| m.permissions().mode() & 0o7777);
    if let Some(d) = target.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    crate::export::write_atomic(&target, text.as_bytes()).map_err(|e| format!("{}: {e}", target.display()))?;
    if let Some(m) = mode {
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(m))
            .map_err(|e| format!("{}: {e}", target.display()))?;
    }
    Ok(())
}

pub fn ensure_private_dir(d: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().mode(0o700).recursive(true).create(d).map_err(|e| format!("{}: {e}", d.display()))
}

/// Copy `src` to `<backup>/<name>.before-enable` unless that copy exists:
/// the first copy is the state before animated-space-background ever changed anything.
pub fn backup_once(backup: &Path, name: &str, src: &Path) -> Result<Option<PathBuf>, String> {
    let dst = backup.join(format!("{name}.before-enable"));
    if dst.exists() {
        return Ok(None);
    }
    match read_opt(src)? {
        Some(text) => {
            crate::export::write_atomic(&dst, text.as_bytes()).map_err(|e| format!("{}: {e}", dst.display()))?;
            Ok(Some(dst))
        }
        None => Ok(None),
    }
}

pub fn load_manifest(p: &Path, file_ok: &dyn Fn(&str) -> bool) -> Result<Option<Manifest>, String> {
    match read_opt(p)? {
        Some(t) => Manifest::parse(&t, file_ok).map(Some).map_err(|e| format!("{}: {e}", p.display())),
        None => Ok(None),
    }
}

pub fn save_manifest(p: &Path, m: &Manifest) -> Result<(), String> {
    crate::export::write_atomic(p, m.render().as_bytes()).map_err(|e| format!("{}: {e}", p.display()))
}

/// Record and apply settings to rc files. Returns the changes (with their
/// values before) for the manifest; the files are written only after
/// `record` has saved them, so an interrupted enable can still be undone.
pub fn apply_settings(
    part: Part,
    settings: &[(String, Vec<String>, String, Option<String>)],
    path_of: &dyn Fn(&str) -> PathBuf,
    record: &mut dyn FnMut(&[Change]) -> Result<(), String>,
) -> Result<Vec<Change>, String> {
    let mut files: Vec<(String, Doc)> = Vec::new();
    let mut changes = Vec::new();
    for (file, group, key, new) in settings {
        if !files.iter().any(|(f, _)| f == file) {
            let text = read_opt(&path_of(file))?.unwrap_or_default();
            files.push((file.clone(), Doc::parse(&text)));
        }
        let doc = &files.iter().find(|(f, _)| f == file).unwrap().1;
        let g: Vec<&str> = group.iter().map(String::as_str).collect();
        changes.push(Change {
            part,
            file: file.clone(),
            group: group.clone(),
            key: key.clone(),
            old: doc.get(&g, key),
            new: new.clone(),
        });
    }
    record(&changes)?;
    for (file, doc) in files.iter_mut() {
        let before = doc.render();
        for c in changes.iter().filter(|c| &c.file == file) {
            doc.put(&c.group_refs(), &c.key, c.new.as_deref())
                .map_err(|e| format!("{}: {e}", path_of(file).display()))?;
        }
        if doc.render() != before {
            write_keep(&path_of(file), &doc.render())?;
        }
    }
    Ok(changes)
}

/// Outcome of restoring one key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restored {
    /// Still held animated-space-background's value: put back what was there before.
    Reverted,
    /// Changed since enable: the user's value is kept.
    Kept(Option<String>),
}

/// Restore `changes` in their files (3-way: before / written / now).
pub fn restore_changes(
    changes: &[Change],
    path_of: &dyn Fn(&str) -> PathBuf,
) -> Result<Vec<(Change, Restored)>, String> {
    let mut out = Vec::new();
    let mut files: Vec<String> = changes.iter().map(|c| c.file.clone()).collect();
    files.dedup();
    files.sort();
    files.dedup();
    for file in files {
        let p = path_of(&file);
        let text = read_opt(&p)?;
        let mut doc = Doc::parse(text.as_deref().unwrap_or(""));
        let before = doc.render();
        for c in changes.iter().filter(|c| c.file == file) {
            let now = doc.get(&c.group_refs(), &c.key);
            if c.is_ours(&now) {
                doc.put(&c.group_refs(), &c.key, c.old.as_deref()).map_err(|e| format!("{}: {e}", p.display()))?;
                out.push((c.clone(), Restored::Reverted));
            } else {
                out.push((c.clone(), Restored::Kept(now)));
            }
        }
        let after = doc.render();
        if after != before {
            if after.is_empty() && text.is_some() && !before.is_empty() && changes_created_file(changes, &file) {
                // The file did not exist before enable and holds nothing else.
                std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            } else {
                write_keep(&p, &after)?;
            }
        }
    }
    Ok(out)
}

/// Every recorded key in this file was absent before (the file may have been
/// created by enable).
fn changes_created_file(changes: &[Change], file: &str) -> bool {
    changes.iter().filter(|c| c.file == file).all(|c| c.old.is_none())
}

fn show(v: &Option<String>) -> String {
    match v {
        None => "(unset)".into(),
        Some(s) => s.clone(),
    }
}

pub fn report_enable(changes: &[Change]) {
    for c in changes {
        if c.old == c.new {
            println!("  {:<12} {} = {} (unchanged)", c.part.label(), c.describe(), show(&c.new));
        } else {
            println!("  {:<12} {}: {} -> {}", c.part.label(), c.describe(), show(&c.old), show(&c.new));
        }
    }
}

pub fn report_restore(rs: &[(Change, Restored)]) {
    for (c, r) in rs {
        match r {
            Restored::Reverted => println!("  {:<12} {}: restored {}", c.part.label(), c.describe(), show(&c.old)),
            Restored::Kept(now) => println!(
                "  {:<12} {}: kept {} (changed since enable; animated-space-background had set {})",
                c.part.label(),
                c.describe(),
                show(now),
                show(&c.new)
            ),
        }
    }
}

// ----------------------------------------------------------------------------
// Session side: plasmashell scripting and service reloads.

fn dbus_call(dest: &str, path: &str, method: &str, args: &[String]) -> Result<String, String> {
    let mut cmd = vec![
        "dbus-send".to_string(),
        "--session".into(),
        "--print-reply".into(),
        format!("--dest={dest}"),
        path.into(),
        method.into(),
    ];
    cmd.extend(args.iter().cloned());
    let out = std::process::Command::new(&cmd[0]).args(&cmd[1..]).output().map_err(|e| format!("dbus-send: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!("{method}: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

fn plasma_script(script: &str) -> Result<String, String> {
    let reply = dbus_call(
        "org.kde.plasmashell",
        "/PlasmaShell",
        "org.kde.PlasmaShell.evaluateScript",
        &[format!("string:{script}")],
    )
    .map_err(|e| format!("plasmashell scripting: {e}"))?;
    Ok(reply_string(&reply))
}

/// The string in a `dbus-send --print-reply` answer.
fn reply_string(reply: &str) -> String {
    match (reply.find("string \""), reply.rfind('"')) {
        (Some(a), Some(b)) if b > a + 8 => reply[a + 8..b].to_string(),
        _ => String::new(),
    }
}

/// `id,plugin;id,plugin;…` from plasmashell, for every desktop.
pub fn parse_desktops(s: &str) -> Vec<(u32, String)> {
    s.trim()
        .split(';')
        .filter_map(|e| {
            let (id, plugin) = e.trim().split_once(',')?;
            let id = id.trim().parse().ok()?;
            plugin_id_ok(plugin.trim()).then(|| (id, plugin.trim().to_string()))
        })
        .collect()
}

pub fn list_desktops() -> Result<Vec<(u32, String)>, String> {
    let out = plasma_script(
        "var o = []; desktops().forEach(function (d) { o.push(d.id + \",\" + d.wallpaperPlugin); }); print(o.join(\";\"));",
    )?;
    Ok(parse_desktops(&out))
}

pub fn set_all_desktops(plugin: &str) -> Result<(), String> {
    debug_assert!(plugin_id_ok(plugin));
    plasma_script(&format!("desktops().forEach(function (d) {{ d.wallpaperPlugin = \"{plugin}\"; }});")).map(|_| ())
}

/// The script that puts each desktop still showing animated-space-background back to its
/// recorded plugin (desktops added since enable get the Image plugin).
pub fn restore_script(desktops: &[DesktopChange]) -> String {
    let map: Vec<String> =
        desktops.iter().filter(|d| plugin_id_ok(&d.old)).map(|d| format!("\"{}\": \"{}\"", d.id, d.old)).collect();
    format!(
        "var m = {{{}}}; var n = 0; desktops().forEach(function (d) {{ if (d.wallpaperPlugin != \"{PLASMA_PLUGIN_ID}\") return; \
         var o = m[String(d.id)]; d.wallpaperPlugin = o ? o : \"{IMAGE_PLUGIN}\"; n++; }}); print(n);",
        map.join(", ")
    )
}

/// Plasma 5: `id,plugin,image;…` with the Image wallpaper file percent-
/// encoded (encodeURIComponent), so it cannot contain `,` `;` or quotes.
pub fn parse_desktops5(s: &str) -> Vec<(u32, String, String)> {
    s.trim()
        .split(';')
        .filter_map(|e| {
            let mut it = e.trim().splitn(3, ',');
            let id = it.next()?.trim().parse().ok()?;
            let plugin = it.next()?.trim().to_string();
            let img = percent_decode(it.next().unwrap_or(""))?;
            plugin_id_ok(&plugin).then_some((id, plugin, img))
        })
        .collect()
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A JavaScript string literal for any text (JSON escaping).
pub fn js_string(v: &str) -> String {
    let mut out = String::from("\"");
    for c in v.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

const IMAGE_GROUP_JS: &str = "[\"Wallpaper\", \"org.kde.image\", \"General\"]";

pub fn list_desktops5() -> Result<Vec<(u32, String, String)>, String> {
    let out = plasma_script(&format!(
        "var o = []; desktops().forEach(function (d) {{ var i = \"\"; if (d.wallpaperPlugin == \"{IMAGE_PLUGIN}\") \
         {{ d.currentConfigGroup = {IMAGE_GROUP_JS}; i = d.readConfig(\"Image\", \"\"); }} \
         o.push(d.id + \",\" + d.wallpaperPlugin + \",\" + encodeURIComponent(String(i))); }}); print(o.join(\";\"));"
    ))?;
    Ok(parse_desktops5(&out))
}

/// Plasma 5: put back each desktop that still shows an animated-space-background static
/// wallpaper: its plugin, and its own image file for the Image plugin.
pub fn restore_script5(desktops: &[DesktopChange], images: &[(u32, String)]) -> String {
    let entries: Vec<String> = desktops
        .iter()
        .filter(|d| plugin_id_ok(&d.old))
        .map(|d| {
            let img = images.iter().find(|(i, _)| *i == d.id).map(|(_, v)| js_string(v)).unwrap_or("null".into());
            format!("\"{}\": [\"{}\", {img}]", d.id, d.old)
        })
        .collect();
    format!(
        "var m = {{{}}}; var n = 0; desktops().forEach(function (d) {{ if (d.wallpaperPlugin != \"{IMAGE_PLUGIN}\") return; \
         d.currentConfigGroup = {IMAGE_GROUP_JS}; var cur = String(d.readConfig(\"Image\", \"\")); \
         if (cur.indexOf(\"{WALLPAPER_MARK}\") < 0) return; var o = m[String(d.id)]; \
         d.writeConfig(\"Image\", o && o[1] !== null ? o[1] : \"\"); if (o && o[0] != \"{IMAGE_PLUGIN}\") d.wallpaperPlugin = o[0]; \
         n++; }}); print(n);",
        entries.join(", ")
    )
}

pub fn restore_desktops(desktops: &[DesktopChange]) -> Result<u32, String> {
    let out = plasma_script(&restore_script(desktops))?;
    Ok(out.trim().parse().unwrap_or(0))
}

pub fn reload_lock_services() {
    // kscreenlocker (in KWin) re-reads kscreenlockerrc; PowerDevil re-reads
    // powerdevilrc. Either may be missing in an unusual session.
    match dbus_call("org.kde.screensaver", "/ScreenSaver", "org.kde.screensaver.configure", &[]) {
        Ok(_) => println!("  reloaded the screen locker settings"),
        Err(e) => println!("  note: could not reload the screen locker ({e}); the change applies at next login"),
    }
    match dbus_call(
        "org.kde.Solid.PowerManagement",
        "/org/kde/Solid/PowerManagement",
        "org.kde.Solid.PowerManagement.refreshStatus",
        &[],
    ) {
        Ok(_) => println!("  reloaded power management"),
        Err(e) => println!("  note: could not reload power management ({e}); the change applies at next login"),
    }
}

// ----------------------------------------------------------------------------
// Greeter (root).

pub const GREETER_DIR: &str = "/var/lib/animated-space-background";
pub const PLM_DROPIN: &str = "/etc/plasmalogin.conf.d/90-animated-space-background.conf";
const PLM_MAIN: &str = "/etc/plasmalogin.conf";
const DROPIN_MARK: &str = "# Written by `animated-space-background enable`";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dm {
    Sddm,
    PlasmaLogin,
    Gdm,
}

impl Dm {
    pub fn name(self) -> &'static str {
        match self {
            Dm::Sddm => "sddm",
            Dm::PlasmaLogin => "plasmalogin",
            Dm::Gdm => "gdm",
        }
    }
}

/// The display manager systemd starts (the `display-manager.service` link).
pub fn detect_dm(root: &Path) -> Result<Dm, String> {
    let link = root.join("etc/systemd/system/display-manager.service");
    let target =
        std::fs::read_link(&link).map_err(|e| format!("{}: {e} (no display manager enabled?)", link.display()))?;
    let unit = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match unit.as_str() {
        "sddm.service" => Ok(Dm::Sddm),
        "plasmalogin.service" => Ok(Dm::PlasmaLogin),
        "gdm.service" | "gdm3.service" => Ok(Dm::Gdm),
        other => Err(format!(
            "the display manager is {other}; animated-space-background sets up the login screen only for SDDM, Plasma Login \
             Manager and GDM"
        )),
    }
}

/// Where GDM takes extra greeter settings from, and how they are compiled:
/// Debian/Ubuntu compile `/usr/share/gdm/dconf/*` into the greeter's
/// file-db with `generate-config` (run on every gdm start, and here);
/// EL patches a `system-db:gdm` into the profile, fed from
/// `/etc/dconf/db/gdm.d/` by `dconf update`.
pub fn gdm_target(root: &Path) -> Result<(PathBuf, Vec<String>), String> {
    let gen = root.join("usr/share/gdm/generate-config");
    if gen.is_file() && root.join("usr/share/gdm/dconf").is_dir() {
        return Ok((root.join("usr/share/gdm/dconf").join(GDM_DROPIN), vec![gen.display().to_string()]));
    }
    let d = root.join("etc/dconf/db/gdm.d");
    if d.is_dir() {
        return Ok((d.join(GDM_DROPIN), vec!["dconf".into(), "update".into()]));
    }
    Err("this GDM reads no settings drop-ins (neither /usr/share/gdm/dconf with generate-config nor \
         /etc/dconf/db/gdm.d exists)"
        .into())
}

pub const GDM_DROPIN: &str = "95-animated-space-background";

/// Extensions other drop-ins already enable on the login screen.
fn gdm_other_extensions(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return found };
    let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file()).collect();
    files.sort();
    for f in files.iter().filter(|f| f.file_name().is_some_and(|n| n != GDM_DROPIN)) {
        if let Ok(t) = std::fs::read_to_string(f) {
            if let Some(v) = Doc::parse(&t).get(&["org/gnome/shell"], "enabled-extensions") {
                found = gv_strings(&v);
            }
        }
    }
    found
}

/// `['a', 'b']` (GVariant string array text) -> ["a", "b"].
pub fn gv_strings(v: &str) -> Vec<String> {
    v.split('\'').skip(1).step_by(2).map(str::to_string).filter(|s| !s.is_empty()).collect()
}

/// How the GDM login screen gets its picture.
#[derive(Debug, PartialEq)]
pub enum GdmStyle {
    /// Ubuntu's gnome-shell patch reads `com.ubuntu.login-screen
    /// background-picture-uri` (Ubuntu 20.04 onwards; GNOME 46 and 50 checked).
    Ubuntu,
    /// Elsewhere: the Animated Space Background extension in GDM's "gdm" session mode
    /// (GNOME 47 or newer).
    Extension,
}

/// Which way this system supports, or why none.
pub fn gdm_style(root: &Path, shell_major: Option<u32>) -> Result<GdmStyle, String> {
    if root.join("usr/share/glib-2.0/schemas/com.ubuntu.login-screen.gschema.xml").is_file() {
        return Ok(GdmStyle::Ubuntu);
    }
    if shell_major.is_some_and(|v| v >= crate::session::GNOME_MIN_EXTENSION) {
        return Ok(GdmStyle::Extension);
    }
    Err(format!(
        "the GDM login screen needs GNOME 47 or newer, or Ubuntu's login-screen setting (this is GNOME {}); \
         left unchanged",
        shell_major.map(|v| v.to_string()).unwrap_or_else(|| "?".into())
    ))
}

pub fn gdm_dropin_text(style: &GdmStyle, others: &[String]) -> String {
    let image = greeter_image();
    match style {
        GdmStyle::Ubuntu => format!(
            "{DROPIN_MARK} for the login screen;\n# removed by `animated-space-background disable`. Ubuntu's login-screen background.\n\
             [com/ubuntu/login-screen]\nbackground-picture-uri='file://{}'\nbackground-size='cover'\n",
            image.display()
        ),
        GdmStyle::Extension => {
            let mut list = vec![crate::setup::GNOME_UUID.to_string()];
            list.extend(others.iter().filter(|e| *e != crate::setup::GNOME_UUID && !e.contains('\'')).cloned());
            let items: Vec<String> = list.iter().map(|e| format!("'{e}'")).collect();
            format!(
                "{DROPIN_MARK} for the login screen;\n# removed by `animated-space-background disable`. Runs the Animated Space Background \
                 extension on the GDM\n# login screen, which shows {} behind the login dialog.\n\
                 [org/gnome/shell]\nenabled-extensions=[{}]\n",
                image.display(),
                items.join(", ")
            )
        }
    }
}

fn gdm_enable(root: &Path) -> Result<(), String> {
    let style = gdm_style(root, crate::session::gnome_shell_major())?;
    if style == GdmStyle::Extension {
        let meta = root.join("usr/share/gnome-shell/extensions").join(crate::setup::GNOME_UUID).join("metadata.json");
        let text = std::fs::read_to_string(&meta).map_err(|e| {
            format!(
                "{}: {e} (install the animated-space-background package; on EL, animated-space-background-gnome)",
                meta.display()
            )
        })?;
        if !text.contains("\"gdm\"") {
            return Err(format!(
                "{} does not allow the login screen (\"gdm\" session mode); update the animated-space-background package (EL: animated-space-background-gnome) to this version",
                meta.display()
            ));
        }
    }
    let (dropin, compile) = gdm_target(root)?;
    if let Some(existing) = read_opt(&dropin)? {
        if !existing.starts_with(DROPIN_MARK) {
            return Err(format!(
                "{} exists and was not written by animated-space-background; not touching it",
                dropin.display()
            ));
        }
    }
    let others = match style {
        GdmStyle::Extension => gdm_other_extensions(dropin.parent().unwrap_or(Path::new("/"))),
        GdmStyle::Ubuntu => Vec::new(),
    };
    write_keep(&dropin, &gdm_dropin_text(&style, &others))?;
    println!(
        "login screen: wrote {} (GDM, {})",
        dropin.display(),
        match style {
            GdmStyle::Ubuntu => "Ubuntu's login-screen background",
            GdmStyle::Extension => "the Animated Space Background extension",
        }
    );
    if !others.is_empty() {
        println!("login screen: kept the other login-screen extensions: {}", others.join(", "));
    }
    gdm_compile(&compile);
    println!("login screen: GDM shows it from its next start (a reboot, or logging out of every session)");
    Ok(())
}

fn gdm_compile(cmd: &[String]) {
    match std::process::Command::new(&cmd[0]).args(&cmd[1..]).status() {
        Ok(st) if st.success() => println!("login screen: ran {}", cmd.join(" ")),
        Ok(st) => println!("login screen: WARNING: `{}` exited with {st}; restart GDM or reboot", cmd.join(" ")),
        Err(e) => println!("login screen: WARNING: {}: {e}; restart GDM or reboot", cmd[0]),
    }
}

fn gdm_disable(root: &Path) -> Result<bool, String> {
    let (dropin, compile) = gdm_target(root)?;
    match read_opt(&dropin)? {
        Some(t) if t.starts_with(DROPIN_MARK) => {
            std::fs::remove_file(&dropin).map_err(|e| format!("{}: {e}", dropin.display()))?;
            println!("login screen: removed {}", dropin.display());
            gdm_compile(&compile);
            Ok(true)
        }
        Some(_) => {
            println!("login screen: {} was not written by animated-space-background; left alone", dropin.display());
            Ok(false)
        }
        None => Ok(false),
    }
}

/// Move a fully restored backup directory aside as `<name>.restored-<time>`
/// (`-2`, `-3`, ... when an enable/disable cycle ends twice in one second).
pub fn retire_dir(dir: &Path) -> Result<PathBuf, String> {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stamp = crate::now() as u64;
    for n in 1..1000 {
        let suffix = if n == 1 { String::new() } else { format!("-{n}") };
        let done = dir.with_file_name(format!("{name}.restored-{stamp}{suffix}"));
        if done.symlink_metadata().is_ok() {
            continue;
        }
        return std::fs::rename(dir, &done).map(|_| done).map_err(|e| format!("{}: {e}", dir.display()));
    }
    Err(format!("{}: too many restored copies next to it", dir.display()))
}

pub fn greeter_image() -> PathBuf {
    Path::new(GREETER_DIR).join("greeter.png")
}

pub fn plm_dropin_text(image: &Path) -> String {
    format!(
        "{DROPIN_MARK} for the login screen;\n# removed by `animated-space-background disable`. A still of the animation.\n\
         [Greeter]\nWallpaperPluginId={IMAGE_PLUGIN}\n\n\
         [Greeter][Wallpaper][{IMAGE_PLUGIN}][General]\nImage=file://{}\n",
        image.display()
    )
}

/// Settings in /etc/plasmalogin.conf override every drop-in.
pub fn plm_overrides(main: &Doc) -> Vec<String> {
    let mut v = Vec::new();
    if let Some(p) = main.get(&["Greeter"], "WallpaperPluginId").filter(|p| p != IMAGE_PLUGIN) {
        v.push(format!("[Greeter] WallpaperPluginId={p}"));
    }
    if let Some(i) = main.get(&["Greeter", "Wallpaper", IMAGE_PLUGIN, "General"], "Image") {
        v.push(format!("[Greeter][Wallpaper][{IMAGE_PLUGIN}][General] Image={i}"));
    }
    v
}

/// SDDM's configuration in its read order; later files win.
fn sddm_conf_files(root: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for d in ["usr/lib/sddm/sddm.conf.d", "etc/sddm.conf.d"] {
        if let Ok(rd) = std::fs::read_dir(root.join(d)) {
            let mut fs: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "conf"))
                .collect();
            fs.sort();
            v.extend(fs);
        }
    }
    v.push(root.join("etc/sddm.conf"));
    v
}

/// The current SDDM theme's directory.
pub fn sddm_theme_dir(root: &Path) -> Result<PathBuf, String> {
    let (mut current, mut theme_dir) = (String::new(), "/usr/share/sddm/themes".to_string());
    for f in sddm_conf_files(root) {
        if let Ok(Some(t)) = read_opt(&f) {
            let d = Doc::parse(&t);
            if let Some(c) = d.get(&["Theme"], "Current") {
                current = c.trim().to_string();
            }
            if let Some(td) = d.get(&["Theme"], "ThemeDir") {
                theme_dir = td.trim().to_string();
            }
        }
    }
    if current.is_empty() || current.contains('/') || current.starts_with('.') {
        return Err(format!(
            "SDDM has no usable theme set ([Theme] Current = {current:?}); choose Breeze in System Settings > \
             Login Screen (SDDM), then run this again"
        ));
    }
    let dir = root.join(theme_dir.trim_start_matches('/')).join(&current);
    let conf = read_opt(&dir.join("theme.conf"))?.unwrap_or_default();
    if Doc::parse(&conf).get(&["General"], "background").is_none() {
        return Err(format!(
            "the SDDM theme {current:?} ({}) has no `background` setting; animated-space-background supports Breeze and themes \
             like it",
            dir.display()
        ));
    }
    Ok(dir)
}

fn greeter_backup_dir() -> PathBuf {
    Path::new(GREETER_DIR).join("greeter-backup")
}

fn is_root() -> bool {
    rustix::process::geteuid().is_root()
}

/// `animated-space-background greeter enable|disable` (run as root by `enable` and
/// `disable` through sudo).
pub fn greeter_cmd(action: Option<&str>, size: (u32, u32), mode: crate::scene::Mode) -> Result<(), String> {
    if !is_root() {
        return Err("greeter changes the system login screen and must run as root \
                    (`animated-space-background enable` runs it through sudo)"
            .into());
    }
    let dm = detect_dm(Path::new("/"))?;
    match action {
        Some("enable") => greeter_enable(dm, size, mode),
        Some("disable") => greeter_disable(dm),
        _ => Err("usage: animated-space-background greeter enable|disable [--size WxH] [--mode MODE]".into()),
    }
}

fn render_greeter_image(size: (u32, u32), mode: crate::scene::Mode) -> Result<PathBuf, String> {
    use std::os::unix::fs::DirBuilderExt;
    let dir = Path::new(GREETER_DIR);
    std::fs::DirBuilder::new()
        .mode(0o755)
        .recursive(true)
        .create(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    // The display manager's own user must read it, whatever root's umask.
    let world_readable = |p: &Path, m: u32| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).map_err(|e| format!("{}: {e}", p.display()))
    };
    world_readable(dir, 0o755)?;
    // Built-in defaults only: root reads nothing from the user's home.
    let cfg = crate::config::Config { mode, ..crate::config::Config::default() };
    // Synthetic clouds: never decode a cloud cache found through HOME.
    let scene = crate::scene::Scene::with_cloud_map(cfg.scene_params(), None);
    crate::frame::check_size(size.0, size.1)?;
    let path = greeter_image();
    crate::frame::write_frame_png(&cfg, &scene, size.0, size.1, crate::now(), Some(path.clone()))?;
    world_readable(&path, 0o644)?;
    Ok(path)
}

fn greeter_enable(dm: Dm, size: (u32, u32), mode: crate::scene::Mode) -> Result<(), String> {
    let image = render_greeter_image(size, mode)?;
    println!("login screen: rendered {} ({}x{})", image.display(), size.0, size.1);
    let bdir = greeter_backup_dir();
    ensure_private_dir(&bdir)?;
    match dm {
        Dm::Gdm => {
            if let Err(e) = gdm_enable(Path::new("/")) {
                let _ = std::fs::remove_file(&image);
                return Err(e);
            }
            let m = Manifest { greeter: Some(dm.name().into()), ..Manifest::default() };
            save_manifest(&bdir.join("manifest"), &m)?;
        }
        Dm::PlasmaLogin => {
            if let Some(b) = backup_once(&bdir, "plasmalogin.conf", Path::new(PLM_MAIN))? {
                println!("login screen: saved {}", b.display());
            }
            let p = Path::new(PLM_DROPIN);
            if let Some(existing) = read_opt(p)? {
                if !existing.starts_with(DROPIN_MARK) {
                    return Err(format!(
                        "{} exists and was not written by animated-space-background; not touching it",
                        p.display()
                    ));
                }
            }
            std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| format!("{}: {e}", p.display()))?;
            write_keep(p, &plm_dropin_text(&image))?;
            println!("login screen: wrote {} (Plasma Login Manager)", p.display());
            let main = Doc::parse(&read_opt(Path::new(PLM_MAIN))?.unwrap_or_default());
            let over = plm_overrides(&main);
            if !over.is_empty() {
                println!(
                    "login screen: WARNING: {PLM_MAIN} sets\n    {}\n  which overrides drop-in files. Pick the Image \
                     wallpaper in System Settings > Login Screen, or delete those lines.",
                    over.join("\n    ")
                );
            }
            let m = Manifest { greeter: Some(dm.name().into()), ..Manifest::default() };
            save_manifest(&bdir.join("manifest"), &m)?;
        }
        Dm::Sddm => {
            let theme = sddm_theme_dir(Path::new("/"))?;
            let user = theme.join("theme.conf.user");
            if let Some(b) = backup_once(&bdir, "theme.conf.user", &user)? {
                println!("login screen: saved {}", b.display());
            }
            let mpath = bdir.join("manifest");
            let mut m = load_manifest(&mpath, &|f| f.starts_with('/'))?.unwrap_or_default();
            let file = user.display().to_string();
            let settings = vec![
                (
                    file.clone(),
                    vec!["General".to_string()],
                    "background".to_string(),
                    Some(image.display().to_string()),
                ),
                (file.clone(), vec!["General".to_string()], "type".to_string(), Some("image".to_string())),
            ];
            m.greeter = Some(dm.name().into());
            let changes = apply_settings(Part::Greeter, &settings, &|f| PathBuf::from(f), &mut |c| {
                let mut next = m.clone();
                next.merge(c.to_vec());
                save_manifest(&mpath, &next)
            })?;
            m.merge(changes.clone());
            report_enable(&changes);
            println!("login screen: SDDM theme {} now shows the Earth", theme.display());
        }
    }
    if dm != Dm::Gdm {
        println!("login screen: shown from the next time the login screen appears (log out to see it)");
    }
    Ok(())
}

fn greeter_disable(dm: Dm) -> Result<(), String> {
    let bdir = greeter_backup_dir();
    let mpath = bdir.join("manifest");
    let m = load_manifest(&mpath, &|f| f.starts_with('/'))?;
    match dm {
        Dm::Gdm => {
            if !gdm_disable(Path::new("/"))? && m.is_none() {
                return Err(format!(
                    "login screen: no record of `animated-space-background enable` ({} and the GDM drop-in are missing); \
                     nothing to undo",
                    mpath.display()
                ));
            }
        }
        Dm::PlasmaLogin => {
            let p = Path::new(PLM_DROPIN);
            match read_opt(p)? {
                Some(t) if t.starts_with(DROPIN_MARK) => {
                    std::fs::remove_file(p).map_err(|e| format!("{}: {e}", p.display()))?;
                    println!("login screen: removed {}", p.display());
                }
                Some(_) => {
                    println!("login screen: {} was not written by animated-space-background; left alone", p.display())
                }
                None if m.is_none() => {
                    return Err(format!(
                    "login screen: no record of `animated-space-background enable` ({} and {PLM_DROPIN} are missing); \
                         nothing to undo. Choose the login screen wallpaper in System Settings > Login Screen.",
                    mpath.display()
                ))
                }
                None => println!("login screen: {PLM_DROPIN} already gone"),
            }
        }
        Dm::Sddm => {
            let Some(m) = m.filter(|m| !m.changes.is_empty()) else {
                return Err(format!(
                    "login screen: no record of `animated-space-background enable` ({} is missing), so nothing is changed. \
                     To reset the SDDM background by hand: System Settings > Login Screen (SDDM) > Breeze > \
                     Background, or remove the `background=` and `type=` lines from \
                     /usr/share/sddm/themes/<theme>/theme.conf.user.",
                    mpath.display()
                ));
            };
            let rs = restore_changes(&m.changes, &|f| PathBuf::from(f))?;
            report_restore(&rs);
            // theme.conf.user created by enable and now holding only an empty
            // [General] group goes away too.
            for (c, _) in &rs {
                let p = Path::new(&c.file);
                if let Ok(Some(t)) = read_opt(p) {
                    if t.trim().is_empty() || t.trim() == "[General]" {
                        let _ = std::fs::remove_file(p);
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_file(greeter_image());
    if mpath.exists() {
        let done = retire_dir(&bdir)?;
        println!("login screen: backups kept in {}", done.display());
    }
    Ok(())
}

/// The command `enable`/`disable` run for the greeter part.
pub fn greeter_sudo_args(exe: &str, action: &str, size: (u32, u32), mode: crate::scene::Mode) -> Vec<String> {
    let mut v = vec!["sudo".into(), "--".into(), exe.into(), "greeter".into(), action.into()];
    if action == "enable" {
        v.extend(["--size".into(), format!("{}x{}", size.0, size.1), "--mode".into(), mode.as_str().into()]);
    }
    v
}

// ----------------------------------------------------------------------------
// `enable` / `disable` on Plasma 6 (run as the desktop user).

const APPLETSRC: &str = "plasma-org.kde.plasma.desktop-appletsrc";

fn owned_settings(
    v: Vec<(&'static str, Vec<&'static str>, &'static str, Option<String>)>,
) -> Vec<(String, Vec<String>, String, Option<String>)> {
    v.into_iter()
        .map(|(f, g, k, n)| (f.to_string(), g.into_iter().map(str::to_string).collect(), k.to_string(), n))
        .collect()
}

fn refuse_root(cmd: &str) -> Result<(), String> {
    if is_root() {
        return Err(format!(
            "run `animated-space-background {cmd}` as your own user, not as root: it changes your Plasma settings and asks \
             for sudo itself, only for the login screen"
        ));
    }
    Ok(())
}

pub fn self_exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "animated-space-background".into())
}

/// Run the greeter helper through sudo; false when it did not succeed.
pub fn run_greeter_helper(args: &[String], interactive: bool) -> bool {
    if !interactive {
        println!(
            "login screen: skipped: it needs root, and sudo needs a terminal. Run in a terminal:\n    {}",
            args.join(" ")
        );
        return false;
    }
    println!("login screen: needs root; running: {}", args.join(" "));
    match std::process::Command::new(&args[0]).args(&args[1..]).status() {
        Ok(s) if s.success() => true,
        Ok(s) => {
            println!("login screen: not changed (the helper exited with {s})");
            false
        }
        Err(e) => {
            println!("login screen: not changed ({}: {e})", args[0]);
            false
        }
    }
}

/// What `enable` did: whether the wallpaper daemon is needed, and the
/// parts that failed (reported after the daemon has been started).
pub struct Outcome {
    pub needs_daemon: bool,
    pub failed: Vec<String>,
}

/// `enable` on Plasma 6.
pub fn enable(explicit: Parts, t: Timeouts, mode: crate::scene::Mode, interactive: bool) -> Result<Outcome, String> {
    refuse_root("enable")?;
    let parts = explicit.or_all();
    let paths = Paths::from_env()?;
    ensure_private_dir(&paths.backup)?;
    let mpath = paths.manifest();
    let mut m = load_manifest(&mpath, &user_file_ok)?.unwrap_or_default();
    println!("KDE Plasma: backups and the restore record: {}", paths.backup.display());
    let mut failed = Vec::new();
    let plasma5 = is_plasma5();

    if parts.desktop && plasma5 {
        let r = (|| -> Result<usize, String> {
            if let Some(b) = backup_once(&paths.backup, APPLETSRC, &paths.file(APPLETSRC))? {
                println!("  saved {}", b.display());
            }
            let ds = list_desktops5()?;
            if ds.is_empty() {
                return Err("plasmashell listed no desktops".into());
            }
            for (id, plugin, img) in &ds {
                if m.desktops.iter().any(|d| d.id == *id) {
                    continue;
                }
                let ours = plugin == IMAGE_PLUGIN && img.contains(WALLPAPER_MARK);
                m.desktops.push(DesktopChange { id: *id, old: plugin.clone() });
                if plugin == IMAGE_PLUGIN && !ours {
                    m.desktop_images.push((*id, img.clone()));
                }
            }
            save_manifest(&mpath, &m)?;
            Ok(ds.len())
        })();
        match r {
            Ok(n) => {
                for d in &m.desktops {
                    let img = m.desktop_images.iter().find(|(i, _)| *i == d.id).map(|(_, v)| v.as_str());
                    println!(
                        "  desktop      desktop {}: {}{} -> an Animated Space Background image, re-rendered every static_refresh seconds",
                        d.id,
                        d.old,
                        img.map(|v| format!(" ({})", if v.is_empty() { "default picture" } else { v })).unwrap_or_default()
                    );
                }
                println!("  desktop: Plasma 5 has no live wallpaper plugin; all {n} desktops get a still, refreshed");
            }
            Err(e) => failed.push(format!("desktop: {e}")),
        }
    }

    if parts.desktop && !plasma5 {
        let r = (|| -> Result<usize, String> {
            if let Some(b) = backup_once(&paths.backup, APPLETSRC, &paths.file(APPLETSRC))? {
                println!("  saved {}", b.display());
            }
            let ds = list_desktops()?;
            if ds.is_empty() {
                return Err("plasmashell listed no desktops".into());
            }
            for (id, plugin) in &ds {
                if !m.desktops.iter().any(|d| d.id == *id) {
                    // A desktop already showing animated-space-background (set up by hand or
                    // by 0.2.5) has no known "before": the Image plugin.
                    let old = if plugin == PLASMA_PLUGIN_ID { IMAGE_PLUGIN.to_string() } else { plugin.clone() };
                    m.desktops.push(DesktopChange { id: *id, old });
                }
            }
            save_manifest(&mpath, &m)?;
            set_all_desktops(PLASMA_PLUGIN_ID)?;
            Ok(ds.len())
        })();
        match r {
            Ok(n) => {
                for d in &m.desktops {
                    println!("  desktop      desktop {}: {} -> {PLASMA_PLUGIN_ID}", d.id, d.old);
                }
                println!("  desktop: Animated Space Background on all {n} desktops (every screen and activity)");
            }
            Err(e) => failed.push(format!("desktop: {e}")),
        }
    }

    if parts.lock {
        let r = (|| -> Result<Vec<Change>, String> {
            for f in USER_FILES {
                if let Some(b) = backup_once(&paths.backup, f, &paths.file(f))? {
                    println!("  saved {}", b.display());
                }
            }
            let settings = if plasma5 {
                let pm = read_opt(&paths.file(PM5))?.map(|t| Doc::parse(&t));
                if pm.is_none() {
                    println!(
                        "  note: ~/.config/{PM5} does not exist yet (Plasma writes it at the first login), so the \
                         display-off and suspend times are not changed; log out and in, then run enable again"
                    );
                }
                let img = crate::config::data_dir()?.join(crate::session::PLASMA5_LOCK_IMAGE);
                owned_settings(lock_settings_plasma5(t, pm.as_ref(), &img))
            } else {
                let power = Doc::parse(&read_opt(&paths.file("powerdevilrc"))?.unwrap_or_default());
                owned_settings(lock_settings(t, &power, crate::session::plasma_version()))
            };
            apply_settings(Part::Lock, &settings, &|f| paths.file(f), &mut |c| {
                let mut next = m.clone();
                next.merge(c.to_vec());
                save_manifest(&mpath, &next)
            })
        })();
        match r {
            Ok(changes) => {
                m.merge(changes.clone());
                report_enable(&changes);
                reload_lock_services();
                if plasma5 {
                    print_chain5(t);
                } else {
                    print_chain(t);
                }
            }
            Err(e) => failed.push(format!("lock screen: {e}")),
        }
    }

    if parts.greeter {
        match detect_dm(Path::new("/")) {
            Ok(dm) => {
                let args = greeter_sudo_args(&self_exe(), "enable", crate::frame::auto_size(), mode);
                if run_greeter_helper(&args, interactive) {
                    m.greeter = Some(dm.name().into());
                    save_manifest(&mpath, &m)?;
                } else if explicit.greeter {
                    failed.push("login screen: not set up (see above)".into());
                }
            }
            // Asked for explicitly: a failure. As part of "all": a note,
            // since not every Plasma system uses SDDM or Plasma Login Manager.
            Err(e) if explicit.greeter => failed.push(format!("login screen: {e}")),
            Err(e) => println!("login screen: skipped: {e}"),
        }
    }

    Ok(Outcome { needs_daemon: m.has_part(Part::Desktop) || m.has_part(Part::Lock), failed })
}

/// Plasma 5.x (detected from `plasmashell --version`).
/// Whether the Plasma 5 still refresh may set the desktops' wallpaper: the
/// record has the desktop part, or there is no record (0.2.6 and older).
/// The lock-screen still is written either way.
pub fn plasma5_desktop_managed() -> bool {
    let Ok(p) = Paths::from_env() else { return true };
    match load_manifest(&p.manifest(), &user_file_ok) {
        Ok(Some(m)) => m.has_part(Part::Desktop),
        _ => true,
    }
}

pub fn is_plasma5() -> bool {
    crate::session::plasma_version().is_some_and(|v| v.0 < 6)
}

fn print_chain5(t: Timeouts) {
    let lock =
        if t.lock > 0 { format!("locks after {} min without input", t.lock) } else { "never locks by itself".into() };
    println!("  idle chain (on mains power): {lock}; the lock screen shows a still of the Earth,");
    println!("    and its clock and password field fade 10 s after the last input (the screensaver);");
    if t.off > 0 {
        println!("    displays off {} min after the last input; dimming 1 min before that.", t.off_total());
    } else {
        println!("    displays never turn off by themselves; no dimming.");
    }
    println!("    Battery profiles keep Plasma's own settings.");
}

fn print_chain(t: Timeouts) {
    let lock =
        if t.lock > 0 { format!("locks after {} min without input", t.lock) } else { "never locks by itself".into() };
    println!("  idle chain (on mains power): {lock};");
    println!(
        "    the lock screen's clock and password field fade 10 s after the last key or mouse movement,\n    \
         leaving only the Earth (the screensaver; the 10 s are fixed by Plasma's Breeze lock screen);"
    );
    if t.off > 0 {
        println!(
            "    displays off {} min after the last input ({} min after locking); dimming 1 min before that.",
            t.off_total(),
            t.saver + t.off
        );
    } else {
        println!("    displays never turn off by themselves; no dimming.");
    }
    println!("    Battery profiles keep Plasma's own settings (System Settings > Power Management).");
}

/// `disable` on Plasma 6. Returns whether the wallpaper daemon can stop
/// (neither desktop nor lock screen uses it any more).
pub fn disable(explicit: Parts, interactive: bool) -> Result<bool, String> {
    refuse_root("disable")?;
    let parts = explicit.or_all();
    let paths = Paths::from_env()?;
    let mpath = paths.manifest();
    let Some(mut m) = load_manifest(&mpath, &user_file_ok)? else {
        if is_plasma5() && (!explicit.any() || explicit.desktop) {
            // Without a record no setting is known to have changed; just stop
            // the refreshed still.
            println!(
                "KDE Plasma 5: no record of `enable` in {} (never run for this account, or the record \
                 was deleted).\n  desktop: the wallpaper stops; the desktop keeps the last still until you pick another \
                 (right-click the desktop > Configure Desktop and Wallpaper)",
                mpath.display()
            );
            return Ok(true);
        }
        return Err(manual_disable_help(&mpath));
    };
    let mut failed = Vec::new();
    let mut did = false;
    for p in [Part::Desktop, Part::Lock, Part::Greeter] {
        if explicit.has(p) && !m.has_part(p) {
            println!("{}: `enable` recorded no changes here; left as it is", p.label());
        }
    }

    if parts.desktop && m.has_part(Part::Desktop) && is_plasma5() {
        // The static refresh would put its image straight back.
        crate::setup::stop_daemons();
        match plasma_script(&restore_script5(&m.desktops, &m.desktop_images)) {
            Ok(out) => {
                println!("  desktop: {} desktops back to their earlier wallpaper", out.trim());
                m.drop_part(Part::Desktop);
                did = true;
                if m.has_part(Part::Lock) {
                    println!(
                        "  note: the lock screen keeps the last still of the Earth until `animated-space-background disable \
                         --lock-screen` (Plasma 5 refreshes it together with the desktop)"
                    );
                }
            }
            Err(e) => failed.push(format!("desktop: {e}")),
        }
    } else if parts.desktop && m.has_part(Part::Desktop) {
        match restore_desktops(&m.desktops) {
            Ok(n) => {
                println!("  desktop: {n} desktops back to their earlier wallpaper plugin");
                m.desktops.clear();
                did = true;
            }
            Err(e) => failed.push(format!("desktop: {e}")),
        }
    }

    if parts.lock && m.has_part(Part::Lock) {
        let lock: Vec<Change> = m.changes.iter().filter(|c| c.part == Part::Lock).cloned().collect();
        match restore_changes(&lock, &|f| paths.file(f)) {
            Ok(rs) => {
                report_restore(&rs);
                reload_lock_services();
                m.changes.retain(|c| c.part != Part::Lock);
                did = true;
            }
            Err(e) => failed.push(format!("lock screen: {e}")),
        }
    }

    if parts.greeter && m.has_part(Part::Greeter) {
        let args = greeter_sudo_args(&self_exe(), "disable", (0, 0), crate::scene::Mode::Classic);
        if run_greeter_helper(&args, interactive) {
            m.greeter = None;
            did = true;
        } else {
            failed.push("login screen: not restored (see above)".into());
        }
    }

    if m.is_empty() {
        // Everything restored: keep the copies under a dated name, so the
        // next enable starts from fresh backups.
        let done = retire_dir(&paths.backup)?;
        println!("KDE Plasma: everything restored; the backups were moved to {}", done.display());
    } else {
        save_manifest(&mpath, &m)?;
        println!("KDE Plasma: still enabled and recorded in {}:", mpath.display());
        for p in [Part::Desktop, Part::Lock, Part::Greeter].into_iter().filter(|p| m.has_part(*p)) {
            println!("  {}", p.label());
        }
    }
    if !failed.is_empty() {
        return Err(format!("some parts were not restored:\n  {}", failed.join("\n  ")));
    }
    if !did && explicit.any() {
        return Err("nothing to restore for the parts given".into());
    }
    Ok(!m.has_part(Part::Desktop) && !m.has_part(Part::Lock))
}

// ----------------------------------------------------------------------------
// The text `disable` prints when there is nothing to restore from.

pub fn manual_disable_help(manifest: &Path) -> String {
    format!(
        "no record of `animated-space-background enable` for this KDE account: {} does not exist.\n\
         \n\
         This happens when enable was never run by this user, or the backup directory was deleted.\n\
         Nothing was changed.\n\
         \n\
         To turn animated-space-background off by hand:\n\
         \x20 1. Desktop: right-click the desktop > Desktop and Wallpaper > Wallpaper type: Image\n\
         \x20    (once per screen).\n\
         \x20 2. Lock screen: System Settings > Screen Locking > Appearance: Configure... >\n\
         \x20    Wallpaper type: Image. On the same page, set \"Lock screen automatically\".\n\
         \x20    Or: kwriteconfig6 --file kscreenlockerrc --group Greeter --key WallpaperPlugin --delete\n\
         \x20 3. Lock screen clock: same page, Configure... > Clock: Always.\n\
         \x20 4. Dimming, display off and suspend: System Settings > Power Management > On AC Power.\n\
         \x20 5. Login screen: System Settings > Login Screen. A drop-in written by animated-space-background:\n\
         \x20    sudo rm -f {PLM_DROPIN}\n\
         \x20 6. Stop the animation: rm -f ~/.config/animated-space-background/enabled; pkill -f '^([^ ]*/)?animated-space-background run'\n\
         \n\
         Copies of files taken by a later enable are in {} (*.before-enable).",
        manifest.display(),
        manifest.parent().map(|p| p.display().to_string()).unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qe-kde-{tag}-{}-{}", std::process::id(), crate::now() as u64));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn find<'a>(v: &'a [(&str, Vec<&str>, &str, Option<String>)], key: &str) -> Option<&'a str> {
        v.iter().find(|s| s.2 == key).and_then(|s| s.3.as_deref())
    }

    #[test]
    fn default_chain_matches_the_request() {
        let s = lock_settings(Timeouts::default(), &Doc::parse(""), Some((6, 6)));
        assert_eq!(find(&s, "Timeout"), Some("15"));
        assert_eq!(find(&s, "Autolock"), Some("true"));
        assert_eq!(find(&s, "WallpaperPlugin"), Some(PLASMA_PLUGIN_ID));
        assert_eq!(find(&s, "hideClockWhenIdle"), Some("true"));
        assert_eq!(find(&s, "alwaysShowClock"), None, "6.6: false would mean no clock at all");
        let old = lock_settings(Timeouts::default(), &Doc::parse(""), Some((6, 5)));
        assert_eq!(find(&old, "alwaysShowClock"), Some("false"));
        assert_eq!(find(&old, "hideClockWhenIdle"), None);
        // Displays off 15 + 10 + 45 = 70 min after the last input, and
        // 55 min after the lock.
        assert_eq!(find(&s, "TurnOffDisplayIdleTimeoutSec"), Some("4200"));
        assert_eq!(find(&s, "TurnOffDisplayIdleTimeoutWhenLockedSec"), Some("3300"));
        assert_eq!(find(&s, "DimDisplayIdleTimeoutSec"), Some("4140"));
        // PowerDevil's default 15-minute suspend is pushed past the chain.
        assert_eq!(find(&s, "AutoSuspendIdleTimeoutSec"), Some("6000"));
    }

    #[test]
    fn later_suspend_is_kept_and_zero_disables_stages() {
        let power = Doc::parse("[AC][SuspendAndShutdown]\nAutoSuspendIdleTimeoutSec=7200\n");
        let s = lock_settings(Timeouts::default(), &power, Some((6, 6)));
        assert_eq!(find(&s, "AutoSuspendIdleTimeoutSec"), None);
        let s = lock_settings(Timeouts { lock: 0, saver: 10, off: 0 }, &power, Some((6, 6)));
        assert_eq!(find(&s, "Autolock"), Some("false"));
        assert_eq!(find(&s, "Timeout"), None);
        assert_eq!(find(&s, "TurnOffDisplayWhenIdle"), Some("false"));
        assert_eq!(find(&s, "DimDisplayWhenIdle"), Some("false"));
        assert_eq!(find(&s, "TurnOffDisplayIdleTimeoutSec"), None);
    }

    #[test]
    fn plasma_version_parses() {
        use crate::session::parse_major_minor;
        assert_eq!(parse_major_minor("plasmashell 6.6.2\n"), Some((6, 6)));
        assert_eq!(parse_major_minor("plasmashell 6.10.0"), Some((6, 10)));
        assert_eq!(parse_major_minor("plasmashell 7"), Some((7, 0)));
        assert_eq!(parse_major_minor(""), None);
    }

    #[test]
    fn minutes_are_validated() {
        assert_eq!(parse_minutes("--lock-after", "15"), Ok(15));
        assert_eq!(parse_minutes("--lock-after", "0"), Ok(0));
        assert!(parse_minutes("--lock-after", "1441").is_err());
        assert!(parse_minutes("--lock-after", "-1").is_err());
        assert!(parse_minutes("--lock-after", "2.5").is_err());
    }

    #[test]
    fn manifest_round_trips_and_rejects_foreign_files() {
        let m = Manifest {
            changes: vec![
                Change {
                    part: Part::Lock,
                    file: "kscreenlockerrc".into(),
                    group: vec!["Greeter".into(), "LnF".into(), "General".into()],
                    key: "alwaysShowClock".into(),
                    old: None,
                    new: Some("false".into()),
                },
                Change {
                    part: Part::Lock,
                    file: "powerdevilrc".into(),
                    group: vec!["AC".into(), "Display".into()],
                    key: "X".into(),
                    old: Some(" tab\there ".into()),
                    new: None,
                },
            ],
            desktops: vec![DesktopChange { id: 3, old: "org.kde.image".into() }],
            desktop_images: vec![(3, "file:///a b/it's \"x\"\tc.png".into()), (4, String::new())],
            extension: None,
            greeter: Some("plasmalogin".into()),
        };
        let back = Manifest::parse(&m.render(), &user_file_ok).unwrap();
        assert_eq!(back, m);
        // GNOME: dconf keys, only for the known schemas; the extension record.
        let g = Manifest {
            changes: vec![Change {
                part: Part::Lock,
                file: DCONF.into(),
                group: vec!["org.gnome.desktop.session".into()],
                key: "idle-delay".into(),
                old: None,
                new: Some("uint32 900".into()),
            }],
            extension: Some(false),
            ..Manifest::default()
        };
        let ok = |f: &str| f == DCONF;
        assert_eq!(Manifest::parse(&g.render(), &ok).unwrap(), g);
        let evil = g.render().replace("org.gnome.desktop.session", "org.gnome.desktop.lockdown");
        assert!(Manifest::parse(&evil, &ok).is_err(), "schemas outside the list are refused");
        assert!(g.has_part(Part::Desktop) && g.has_part(Part::Lock));
        let bad = m.render().replace("powerdevilrc", "../../.bashrc");
        assert!(Manifest::parse(&bad, &user_file_ok).is_err());
        assert!(Manifest::parse("desktop\t1\tevil\"); x(\n", &user_file_ok).is_err());
        assert!(Manifest::parse("nonsense\n", &user_file_ok).is_err());
    }

    #[test]
    fn manifest_from_0_2_6_still_parses() {
        let old = "# animated-space-background KDE manifest, format 1.\n\
                   key\tlock\tkscreenlockerrc\t[Daemon]\tTimeout\t=5\t=15\n\
                   desktop\t1\torg.kde.image\ngreeter\tsddm\n";
        let m = Manifest::parse(old, &user_file_ok).unwrap();
        assert_eq!(m.changes.len(), 1);
        assert!(m.desktop_images.is_empty() && m.extension.is_none());
    }

    #[test]
    fn plasma5_chain() {
        let img = Path::new("/h/.local/share/animated-space-background/lockscreen.png");
        let pm = Doc::parse("[AC][SuspendSession]\nidleTime=900000\nsuspendType=1\n");
        let s = lock_settings_plasma5(Timeouts::default(), Some(&pm), img);
        assert_eq!(find(&s, "WallpaperPlugin"), Some(IMAGE_PLUGIN));
        assert_eq!(find(&s, "Image"), Some("file:///h/.local/share/animated-space-background/lockscreen.png"));
        assert_eq!(find(&s, "alwaysShowClock"), Some("false"));
        assert_eq!(find(&s, "Timeout"), Some("15"));
        let dpms = s.iter().find(|x| x.1 == ["AC", "DPMSControl"]).unwrap();
        assert_eq!(dpms.3.as_deref(), Some("4200"), "seconds");
        let dim = s.iter().find(|x| x.1 == ["AC", "DimDisplay"]).unwrap();
        assert_eq!(dim.3.as_deref(), Some("4140000"), "milliseconds");
        let susp = s.iter().find(|x| x.1 == ["AC", "SuspendSession"]).unwrap();
        assert_eq!(susp.3.as_deref(), Some("6000000"), "raised to 30 min after the chain");
        // No profiles file yet: only the lock screen keys.
        assert!(lock_settings_plasma5(Timeouts::default(), None, img).iter().all(|x| x.0 == "kscreenlockerrc"));
        // Suspend not configured: left alone. Displays never off: keys removed.
        let s = lock_settings_plasma5(Timeouts { lock: 15, saver: 10, off: 0 }, Some(&Doc::parse("")), img);
        assert!(s.iter().all(|x| x.1 != ["AC", "SuspendSession"]));
        assert_eq!(s.iter().find(|x| x.1 == ["AC", "DPMSControl"]).unwrap().3, None);
    }

    #[test]
    fn plasma5_desktops_and_restore_script() {
        let ds = parse_desktops5(
            "1,org.kde.image,file%3A%2F%2F%2Fa%20b%2Fc.png;2,org.kde.color,;3,bad id,x;4,org.kde.image,%ZZ\n",
        );
        assert_eq!(
            ds,
            vec![(1, "org.kde.image".into(), "file:///a b/c.png".into()), (2, "org.kde.color".into(), String::new())]
        );
        let js = restore_script5(
            &[DesktopChange { id: 1, old: IMAGE_PLUGIN.into() }, DesktopChange { id: 2, old: "org.kde.color".into() }],
            &[(1, "file:///x \"q\"\\y.png".into())],
        );
        assert!(js.contains(r#""1": ["org.kde.image", "file:///x \"q\"\\y.png"]"#), "{js}");
        assert!(js.contains(r#""2": ["org.kde.color", null]"#), "{js}");
        assert!(js.contains(WALLPAPER_MARK));
        assert_eq!(js_string("a\nb\u{2028}"), "\"a\\u000ab\\u2028\"");
    }

    #[test]
    fn gdm_detection_and_dropin() {
        let r = tmpdir("gdm");
        std::fs::create_dir_all(r.join("etc/systemd/system")).unwrap();
        std::os::unix::fs::symlink(
            "/usr/lib/systemd/system/gdm3.service",
            r.join("etc/systemd/system/display-manager.service"),
        )
        .unwrap();
        assert_eq!(detect_dm(&r), Ok(Dm::Gdm));
        assert!(gdm_target(&r).is_err(), "no drop-in mechanism");
        // EL: system-db gdm.d + dconf update.
        std::fs::create_dir_all(r.join("etc/dconf/db/gdm.d")).unwrap();
        let (p, cmd) = gdm_target(&r).unwrap();
        assert_eq!(p, r.join("etc/dconf/db/gdm.d/95-animated-space-background"));
        assert_eq!(cmd, ["dconf", "update"]);
        // Debian/Ubuntu: generate-config wins.
        std::fs::create_dir_all(r.join("usr/share/gdm/dconf")).unwrap();
        std::fs::write(r.join("usr/share/gdm/generate-config"), "#!/bin/sh\n").unwrap();
        let (p, cmd) = gdm_target(&r).unwrap();
        assert_eq!(p, r.join("usr/share/gdm/dconf/95-animated-space-background"));
        assert!(cmd[0].ends_with("usr/share/gdm/generate-config"));
        // Other greeter extensions are kept.
        std::fs::write(r.join("usr/share/gdm/dconf/50-site"), "[org/gnome/shell]\nenabled-extensions=['a@x', 'b@y']\n")
            .unwrap();
        let others = gdm_other_extensions(&r.join("usr/share/gdm/dconf"));
        assert_eq!(others, ["a@x", "b@y"]);
        let t = gdm_dropin_text(&GdmStyle::Extension, &others);
        assert!(t.starts_with(DROPIN_MARK));
        assert!(
            t.contains("enabled-extensions=['animated-space-background@battlestarsc.github.io', 'a@x', 'b@y']"),
            "{t}"
        );
        // Which way: GNOME 47+ takes the extension, Ubuntu its own setting
        // (also on GNOME 46), EL9's GNOME 40 neither.
        assert_eq!(gdm_style(&r, Some(48)), Ok(GdmStyle::Extension));
        assert!(gdm_style(&r, Some(40)).unwrap_err().contains("GNOME 40"));
        assert!(gdm_style(&r, None).is_err());
        std::fs::create_dir_all(r.join("usr/share/glib-2.0/schemas")).unwrap();
        std::fs::write(r.join("usr/share/glib-2.0/schemas/com.ubuntu.login-screen.gschema.xml"), "").unwrap();
        assert_eq!(gdm_style(&r, Some(46)), Ok(GdmStyle::Ubuntu));
        assert_eq!(gdm_style(&r, Some(50)), Ok(GdmStyle::Ubuntu));
        let t = gdm_dropin_text(&GdmStyle::Ubuntu, &[]);
        let d = Doc::parse(&t);
        assert_eq!(
            d.get(&["com/ubuntu/login-screen"], "background-picture-uri").as_deref(),
            Some("'file:///var/lib/animated-space-background/greeter.png'")
        );
        assert!(!t.contains("enabled-extensions"));
        assert_eq!(gv_strings("@as []"), Vec::<String>::new());
        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn re_enable_keeps_the_first_before_value() {
        let c = |old: &str, new: &str| Change {
            part: Part::Lock,
            file: "kscreenlockerrc".into(),
            group: vec!["Daemon".into()],
            key: "Timeout".into(),
            old: Some(old.into()),
            new: Some(new.into()),
        };
        let mut m = Manifest::default();
        m.merge(vec![c("5", "15")]);
        // Second enable with another timeout reads 15 as "before".
        m.merge(vec![c("15", "20")]);
        assert_eq!(m.changes.len(), 1);
        assert_eq!(m.changes[0].old.as_deref(), Some("5"));
        assert_eq!(m.changes[0].new.as_deref(), Some("20"));
    }

    #[test]
    fn enable_then_disable_restores_and_keeps_user_changes() {
        let d = tmpdir("roundtrip");
        let lock = "[Daemon]\nAutolock=true\nTimeout=5\n\n[Greeter]\nWallpaperPlugin=org.kde.image\n";
        std::fs::write(d.join("kscreenlockerrc"), lock).unwrap();
        let path_of = |f: &str| d.join(f);
        let settings = owned_settings(lock_settings(Timeouts::default(), &Doc::parse(""), Some((6, 6))));
        let mut recorded = Vec::new();
        let changes = apply_settings(Part::Lock, &settings, &path_of, &mut |c| {
            recorded = c.to_vec();
            Ok(())
        })
        .unwrap();
        assert_eq!(recorded, changes, "recorded before writing");
        let now = std::fs::read_to_string(d.join("kscreenlockerrc")).unwrap();
        assert!(now.contains("Timeout=15") && now.contains(&format!("WallpaperPlugin={PLASMA_PLUGIN_ID}")));
        assert!(std::fs::read_to_string(d.join("powerdevilrc")).unwrap().contains("TurnOffDisplayIdleTimeoutSec=4200"));

        // The user changes the timeout in System Settings, and adds a key.
        let mut doc = Doc::parse(&now);
        doc.set(&["Daemon"], "Timeout", "30").unwrap();
        doc.set(&["Daemon"], "LockGrace", "10").unwrap();
        std::fs::write(d.join("kscreenlockerrc"), doc.render()).unwrap();

        let rs = restore_changes(&changes, &path_of).unwrap();
        let after = Doc::parse(&std::fs::read_to_string(d.join("kscreenlockerrc")).unwrap());
        assert_eq!(after.get(&["Daemon"], "Timeout").as_deref(), Some("30"), "user change kept");
        assert_eq!(after.get(&["Daemon"], "LockGrace").as_deref(), Some("10"), "unrelated key kept");
        assert_eq!(after.get(&["Greeter"], "WallpaperPlugin").as_deref(), Some("org.kde.image"), "restored");
        assert_eq!(after.get(&["Greeter", "LnF", "General"], "alwaysShowClock"), None, "absent again");
        assert!(rs.iter().any(|(c, r)| c.key == "Timeout" && *r == Restored::Kept(Some("30".into()))));
        // powerdevilrc did not exist before and held only our keys.
        assert!(!d.join("powerdevilrc").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn untouched_round_trip_is_byte_identical() {
        let d = tmpdir("identical");
        let lock = "# comment\n[Daemon]\nTimeout=5\n\n[Greeter]\nWallpaperPlugin=org.kde.image\nTheme=x\n";
        let power = "[AC][Display]\nTurnOffDisplayIdleTimeoutSec=600\n\n[Battery][Display]\nDimDisplayWhenIdle=false\n";
        std::fs::write(d.join("kscreenlockerrc"), lock).unwrap();
        std::fs::write(d.join("powerdevilrc"), power).unwrap();
        let path_of = |f: &str| d.join(f);
        let settings = owned_settings(lock_settings(Timeouts::default(), &Doc::parse(power), Some((6, 6))));
        let changes = apply_settings(Part::Lock, &settings, &path_of, &mut |_| Ok(())).unwrap();
        restore_changes(&changes, &path_of).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("kscreenlockerrc")).unwrap(), lock);
        assert_eq!(std::fs::read_to_string(d.join("powerdevilrc")).unwrap(), power);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn write_keep_follows_symlinks_and_keeps_mode() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmpdir("symlink");
        std::fs::write(d.join("real"), "a=1\n").unwrap();
        std::fs::set_permissions(d.join("real"), std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(d.join("real"), d.join("link")).unwrap();
        write_keep(&d.join("link"), "a=2\n").unwrap();
        assert!(std::fs::symlink_metadata(d.join("link")).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(d.join("real")).unwrap(), "a=2\n");
        assert_eq!(std::fs::metadata(d.join("real")).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn backup_is_taken_once() {
        let d = tmpdir("backup");
        std::fs::write(d.join("rc"), "v=1\n").unwrap();
        assert!(backup_once(&d, "rc", &d.join("rc")).unwrap().is_some());
        std::fs::write(d.join("rc"), "v=2\n").unwrap();
        assert!(backup_once(&d, "rc", &d.join("rc")).unwrap().is_none());
        assert_eq!(std::fs::read_to_string(d.join("rc.before-enable")).unwrap(), "v=1\n");
        assert!(backup_once(&d, "missing", &d.join("missing")).unwrap().is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn desktops_parse_and_restore_script_is_safe() {
        let reply = "method return time=1 sender=:1.5 -> destination=:1.9 serial=7 reply_serial=2\n   string \"1,org.kde.image;2,com.github.battlestarsc.animatedspacebackground;x,bad;3,evil\\\"\n\"\n";
        let s = reply_string(reply);
        assert_eq!(parse_desktops(&s), vec![(1, "org.kde.image".into()), (2, PLASMA_PLUGIN_ID.into())]);
        let js = restore_script(&[DesktopChange { id: 1, old: "org.kde.potd".into() }]);
        assert!(js.contains("\"1\": \"org.kde.potd\""));
        assert!(js.contains(IMAGE_PLUGIN));
    }

    #[test]
    fn display_manager_and_sddm_theme_detection() {
        let r = tmpdir("dm");
        std::fs::create_dir_all(r.join("etc/systemd/system")).unwrap();
        std::os::unix::fs::symlink(
            "/usr/lib/systemd/system/plasmalogin.service",
            r.join("etc/systemd/system/display-manager.service"),
        )
        .unwrap();
        assert_eq!(detect_dm(&r), Ok(Dm::PlasmaLogin));
        std::fs::remove_file(r.join("etc/systemd/system/display-manager.service")).unwrap();
        std::os::unix::fs::symlink(
            "/usr/lib/systemd/system/lightdm.service",
            r.join("etc/systemd/system/display-manager.service"),
        )
        .unwrap();
        assert!(detect_dm(&r).unwrap_err().contains("lightdm.service"));

        std::fs::create_dir_all(r.join("usr/lib/sddm/sddm.conf.d")).unwrap();
        std::fs::create_dir_all(r.join("etc/sddm.conf.d")).unwrap();
        std::fs::create_dir_all(r.join("usr/share/sddm/themes/breeze")).unwrap();
        std::fs::write(r.join("usr/lib/sddm/sddm.conf.d/default.conf"), "[Theme]\nCurrent=\n").unwrap();
        assert!(sddm_theme_dir(&r).is_err());
        std::fs::write(r.join("etc/sddm.conf.d/kde_settings.conf"), "[Theme]\nCurrent=breeze\n").unwrap();
        assert!(sddm_theme_dir(&r).unwrap_err().contains("no `background`"));
        std::fs::write(r.join("usr/share/sddm/themes/breeze/theme.conf"), "[General]\nbackground=x.png\ntype=image\n")
            .unwrap();
        assert_eq!(sddm_theme_dir(&r).unwrap(), r.join("usr/share/sddm/themes/breeze"));
        std::fs::write(r.join("etc/sddm.conf"), "[Theme]\nCurrent=../../etc\n").unwrap();
        assert!(sddm_theme_dir(&r).is_err(), "path traversal refused");
        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn plm_dropin_and_overrides() {
        let t = plm_dropin_text(Path::new("/var/lib/animated-space-background/greeter.png"));
        let d = Doc::parse(&t);
        assert!(t.starts_with(DROPIN_MARK));
        assert_eq!(d.get(&["Greeter"], "WallpaperPluginId").as_deref(), Some(IMAGE_PLUGIN));
        assert_eq!(
            d.get(&["Greeter", "Wallpaper", IMAGE_PLUGIN, "General"], "Image").as_deref(),
            Some("file:///var/lib/animated-space-background/greeter.png")
        );
        assert!(plm_overrides(&Doc::parse("[Greeter]\nShowClock=true\n")).is_empty());
        assert_eq!(plm_overrides(&Doc::parse("[Greeter]\nWallpaperPluginId=org.kde.potd\n")).len(), 1);
    }

    #[test]
    fn sudo_args() {
        let v = greeter_sudo_args(
            "/usr/bin/animated-space-background",
            "enable",
            (3840, 2160),
            crate::scene::Mode::Classic,
        );
        assert_eq!(
            v,
            [
                "sudo",
                "--",
                "/usr/bin/animated-space-background",
                "greeter",
                "enable",
                "--size",
                "3840x2160",
                "--mode",
                "classic"
            ]
        );
        assert_eq!(greeter_sudo_args("q", "disable", (1, 1), crate::scene::Mode::Real).len(), 5);
    }
}
