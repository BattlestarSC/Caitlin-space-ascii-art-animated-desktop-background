//! `animated-space-background check --hyprlock`: walks the chain hyprlock follows to show
//! our background and names the first broken link.
//!
//! hyprlock behaviour this mirrors (hyprlock 0.7 – 0.9, `main` as of
//! November 2026):
//! - A `background` widget is created for an output only if its `monitor` is
//!   empty, equals the output's port name (wl_output.name, e.g. `DP-1`), or
//!   is a prefix of its description (with or without `desc:`). An output with
//!   no matching background stays black.
//! - `path` goes through `absolutePath()` (`~` expanded). If it cannot be
//!   loaded, the widget draws `color` (ours: #0F0E14, which looks black).
//! - `reload_cmd` runs via `/bin/sh -c`; one trailing `\n` and a `file://`
//!   prefix are stripped; empty output keeps the old image.
//! - Widgets are sorted by `zindex` with an unstable sort.

use std::path::{Path, PathBuf};
use std::time::Instant;

/// First line of the stub `animated-space-background disable` leaves behind.
pub const STUB_MARKER: &str = "animated-space-background disabled";
/// Marker in the live-mode file.
pub const LIVE_MARKER: &str = "LIVE mode";
/// hyprlock gained `reload_cmd` and `crossfade_time` in 0.7.0.
const MIN_HYPRLOCK: (u32, u32) = (0, 7);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Source { line: usize, path: String },
    Block { line: usize, name: String, keys: Vec<(String, String)> },
}

impl Item {
    fn get(&self, key: &str) -> Option<&str> {
        match self {
            Item::Block { keys, .. } => keys.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str()),
            Item::Source { .. } => None,
        }
    }
}

/// Strip a hyprlang comment: `#` starts one, `##` is a literal `#`.
fn strip_comment(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '#' {
            if chars.peek() == Some(&'#') {
                chars.next();
                out.push('#');
                continue;
            }
            break;
        }
        out.push(c);
    }
    out
}

type OpenBlock = (String, usize, Vec<(String, String)>);

/// Parse the subset of hyprlang that hyprlock configs use: top-level
/// `source = path`, `name { key = value … }` blocks (nesting tolerated; inner
/// blocks are skipped), comments. Line numbers are 1-based.
pub fn parse(text: &str) -> Vec<Item> {
    let mut items = Vec::new();
    // (name, line, keys) per open block
    let mut stack: Vec<OpenBlock> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = strip_comment(raw);
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_suffix('{') {
            stack.push((name.trim().to_string(), i + 1, Vec::new()));
            continue;
        }
        if line.starts_with('}') {
            if let Some((name, l, keys)) = stack.pop() {
                if stack.is_empty() {
                    items.push(Item::Block { line: l, name, keys });
                }
            }
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let (k, v) = (k.trim().to_string(), v.trim().to_string());
            match stack.last_mut() {
                Some((_, _, keys)) => keys.push((k, v)),
                None if k == "source" => items.push(Item::Source { line: i + 1, path: v }),
                None => {}
            }
        }
    }
    items
}

/// Resolve a path as hyprlang `source` / hyprlock `absolutePath` do.
pub fn expand(raw: &str, home: &Path, base: &Path) -> PathBuf {
    let raw = raw.trim();
    let p = if raw == "~" {
        home.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home.join(rest)
    } else if let Some(rest) = raw.strip_prefix("$HOME/") {
        home.join(rest)
    } else {
        PathBuf::from(raw)
    };
    if p.is_relative() {
        base.join(p)
    } else {
        p
    }
}

/// hyprlock's `monitor` matching rule.
pub fn monitor_matches(monitor: &str, port: &str, desc: &str) -> bool {
    monitor.is_empty() || monitor == port || desc.starts_with(monitor) || format!("desc:{desc}").starts_with(monitor)
}

/// The path hyprlock takes from `reload_cmd` output.
pub fn path_from_stdout(out: &str) -> String {
    let mut s = out.strip_suffix('\0').unwrap_or(out);
    s = s.strip_suffix('\n').unwrap_or(s);
    s.strip_prefix("file://").unwrap_or(s).to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub level: Level,
    pub text: String,
    pub fix: Option<String>,
}

fn ok(text: impl Into<String>) -> Finding {
    Finding { level: Level::Ok, text: text.into(), fix: None }
}
fn warn(text: impl Into<String>, fix: impl Into<String>) -> Finding {
    Finding { level: Level::Warn, text: text.into(), fix: Some(fix.into()) }
}
fn fail(text: impl Into<String>, fix: impl Into<String>) -> Finding {
    Finding { level: Level::Fail, text: text.into(), fix: Some(fix.into()) }
}

const REGEN: &str = "run `animated-space-background hyprlock-config --write`";

/// A background block from our generated file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bg {
    pub line: usize,
    pub monitor: String,
    pub path: String,
    pub reload_cmd: String,
    pub reload_time: String,
}

pub fn backgrounds(items: &[Item]) -> Vec<Bg> {
    items
        .iter()
        .filter_map(|it| match it {
            Item::Block { line, name, .. } if name == "background" => Some(Bg {
                line: *line,
                monitor: it.get("monitor").unwrap_or("").to_string(),
                path: it.get("path").unwrap_or("").to_string(),
                reload_cmd: it.get("reload_cmd").unwrap_or("").to_string(),
                reload_time: it.get("reload_time").unwrap_or("").to_string(),
            }),
            _ => None,
        })
        .collect()
}

/// Checks on hyprlock.conf itself. Returns the findings and the resolved
/// paths of every `source` line (ours included).
pub fn check_main(main_name: &str, text: &str, home: &Path, base: &Path, ours: &Path) -> (Vec<Finding>, Vec<PathBuf>) {
    let items = parse(text);
    let mut f = Vec::new();
    let mut sources = Vec::new();
    let mut found = false;
    for it in &items {
        if let Item::Source { line, path } = it {
            let p = expand(path, home, base);
            if same_file(&p, ours) {
                found = true;
                f.push(ok(format!("{main_name}:{line} sources {}", ours.display())));
            }
            sources.push(p);
        }
    }
    if !found {
        f.push(fail(
            format!("{main_name} has no top-level `source =` line for {}", ours.display()),
            format!("add `source = {}` to {main_name} (outside any {{ }} block)", tilde(ours, home)),
        ));
    }
    for b in backgrounds(&items) {
        f.push(fail(
            format!(
                "{main_name}:{} has its own `background` block; it competes with animated-space-background's",
                b.line
            ),
            format!("delete that block from {main_name}"),
        ));
    }
    (f, sources)
}

/// Background blocks in other files that hyprlock.conf sources.
pub fn check_other_source(name: &str, text: &str) -> Vec<Finding> {
    backgrounds(&parse(text))
        .into_iter()
        .map(|b| {
            fail(
                format!("{name}:{} (sourced by hyprlock.conf) has a `background` block", b.line),
                format!("delete it from {name}"),
            )
        })
        .collect()
}

/// Checks on our generated file against the current outputs
/// (`(port name, description)`).
pub fn check_generated(name: &str, text: &str, outputs: Option<&[(String, String)]>) -> (Vec<Finding>, Vec<Bg>) {
    let mut f = Vec::new();
    if text.contains(STUB_MARKER) {
        f.push(fail(
            format!("{name} is the stub left by `animated-space-background disable` (plain crust colour, no image)"),
            "run `animated-space-background enable` (or `animated-space-background hyprlock-config --write`)",
        ));
        return (f, Vec::new());
    }
    let live = text.contains(LIVE_MARKER);
    let bgs = backgrounds(&parse(text));
    if bgs.is_empty() {
        f.push(fail(format!("{name} has no `background` block"), REGEN));
        return (f, bgs);
    }
    if live {
        f.push(ok(format!("{name}: live mode (transparent lock; needs misc.session_lock_xray)")));
        return (f, bgs);
    }
    let every = bgs.iter().find(|b| b.monitor.is_empty());
    if let Some(b) = every {
        f.push(ok(format!("background on every monitor ({name}:{}), not tied to any display", b.line)));
    }
    for b in bgs.iter().filter(|b| !b.monitor.is_empty()) {
        f.push(warn(
            format!("{name}:{}: block tied to `monitor = {}` (older per-monitor format)", b.line, b.monitor),
            format!("{REGEN}: the current format covers every monitor"),
        ));
    }
    if every.is_some() {
        return (f, bgs);
    }
    let Some(outs) = outputs else {
        f.push(warn(
            "monitor names not checked: no Wayland session",
            "run `animated-space-background check --hyprlock` inside Hyprland",
        ));
        return (f, bgs);
    };
    for (port, desc) in outs {
        if !bgs.iter().any(|b| monitor_matches(&b.monitor, port, desc)) {
            f.push(fail(
                format!("{port}: no `background` block matches this monitor, so hyprlock draws nothing (black)"),
                format!("{REGEN}: the current format covers every monitor"),
            ));
        }
    }
    (f, bgs)
}

/// How the shared frame lands on each output: hyprlock scales it to cover
/// the output, so a different aspect ratio is cropped from the centre.
/// `outs` are `(name, width, height)`; the frame is `pick_size` of them.
pub fn aspect_notes(outs: &[(String, u32, u32)]) -> Vec<String> {
    let sizes: Vec<(u32, u32)> = outs.iter().map(|o| (o.1, o.2)).collect();
    let Some((fw, fh)) = crate::frame::pick_size(&sizes) else { return Vec::new() };
    if outs.len() < 2 {
        return Vec::new();
    }
    let fa = fw as f64 / fh as f64;
    outs.iter()
        .map(|(n, w, h)| {
            let oa = *w as f64 / *h as f64;
            let crop = (1.0 - (oa / fa).min(fa / oa)) * 50.0;
            let side = if oa < fa { "left and right" } else { "top and bottom" };
            if (*w, *h) == (fw, fh) {
                format!("{n} {w}x{h}: pixel-exact (the shared frame is {fw}x{fh})")
            } else if crop < 0.5 {
                format!("{n} {w}x{h}: scaled from {fw}x{fh}, same shape")
            } else {
                format!("{n} {w}x{h}: scaled from {fw}x{fh}, {crop:.0} % cropped at {side}")
            }
        })
        .collect()
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

fn tilde(p: &Path, home: &Path) -> String {
    match p.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => p.display().to_string(),
    }
}

/// The `[lock]` refresh: the generated `reload_time` must match it, and
/// report what the policy picks right now.
pub fn lock_rate_findings(bgs: &[Bg], lock: &crate::config::LockConfig, now: &crate::frame::LockRate) -> Vec<Finding> {
    let mut f = Vec::new();
    let (want, _) = crate::setup::lock_reload(lock);
    for b in bgs.iter().filter(|b| !b.reload_cmd.is_empty()) {
        if b.reload_time.trim() != want.to_string() {
            f.push(warn(
                format!("line {}: reload_time = {} but the [lock] settings need {want}", b.line, b.reload_time.trim()),
                REGEN,
            ));
        }
    }
    let rate = if now.interval <= 1.0 {
        format!("{:.1} FPS", 1.0 / now.interval)
    } else {
        format!("a new frame every {:.0} s", now.interval)
    };
    f.push(ok(format!("lock refresh now: {rate} ({})", now.reason)));
    f
}

fn check_lock_rate(bgs: &[Bg]) -> Vec<Finding> {
    match crate::config::Config::load(None) {
        Ok(c) => lock_rate_findings(bgs, &c.lock, &crate::frame::current_lock_rate(&c.lock)),
        Err(e) => vec![fail(format!("config: {e}"), "fix config.toml")],
    }
}

/// `(width, height)` of a PNG, or why it cannot be read.
pub fn png_size(path: &Path) -> Result<(u32, u32), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut r = png::Decoder::new(std::io::BufReader::new(file)).read_info().map_err(|e| e.to_string())?;
    let (w, h) = (r.info().width, r.info().height);
    let mut buf = vec![0; r.output_buffer_size()];
    r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    Ok((w, h))
}

fn check_image(what: &str, path: &Path) -> Finding {
    match png_size(path) {
        Ok((w, h)) => ok(format!("{what}: {} ({w}x{h})", path.display())),
        Err(e) => fail(
            format!(
                "{what}: {} cannot be loaded ({e}); hyprlock draws `color` instead (#0F0E14, looks black)",
                path.display()
            ),
            REGEN,
        ),
    }
}

fn check_files(bgs: &[Bg], home: &Path) -> Vec<Finding> {
    let mut f = Vec::new();
    for b in bgs.iter().filter(|b| !b.path.is_empty()) {
        f.push(check_image(&format!("first frame (line {})", b.line), &expand(&b.path, home, Path::new("/"))));
    }
    let mut seen: Vec<&str> = Vec::new();
    for b in bgs.iter().filter(|b| !b.reload_cmd.is_empty()) {
        if seen.contains(&b.reload_cmd.as_str()) {
            continue;
        }
        seen.push(&b.reload_cmd);
        let t0 = Instant::now();
        let out = std::process::Command::new("/bin/sh").arg("-c").arg(&b.reload_cmd).output();
        let ms = t0.elapsed().as_millis();
        match out {
            Err(e) => f.push(fail(format!("reload_cmd `{}` could not run: {e}", b.reload_cmd), REGEN)),
            Ok(o) => {
                let path = path_from_stdout(&String::from_utf8_lossy(&o.stdout));
                let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
                if path.is_empty() {
                    f.push(fail(
                        format!("reload_cmd `{}` printed no path (exit {}): {stderr}", b.reload_cmd, o.status),
                        "fix the error above; hyprlock keeps the old image when the command prints nothing",
                    ));
                } else {
                    let mut x = check_image(&format!("reload_cmd output ({ms} ms)"), Path::new(&path));
                    if !stderr.is_empty() && x.level == Level::Ok {
                        x = warn(format!("{} (stderr: {stderr})", x.text), "see the stderr text");
                    }
                    f.push(x);
                }
            }
        }
    }
    f
}

fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let v = s.split_whitespace().find_map(|w| w.strip_prefix('v').or(Some(w)).filter(|w| w.contains('.')))?;
    let mut it = v.split('.').map(|p| p.trim_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().ok());
    Some((it.next()??, it.next()??, it.next().flatten().unwrap_or(0)))
}

fn check_hyprlock_binary() -> Finding {
    match std::process::Command::new("hyprlock").arg("--version").output() {
        Err(_) => warn("hyprlock is not in PATH", "install hyprlock (0.7 or newer)"),
        Ok(o) => {
            let s = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
            match parse_version(&s) {
                Some((a, b, c)) if (a, b) < MIN_HYPRLOCK => fail(
                    format!("hyprlock {a}.{b}.{c} is older than 0.7: it rejects `reload_cmd` and `crossfade_time`"),
                    "update hyprlock to 0.7 or newer",
                ),
                Some((a, b, c)) => ok(format!("hyprlock {a}.{b}.{c}")),
                None => warn(format!("hyprlock version not recognised: {}", s.trim()), "check `hyprlock --version`"),
            }
        }
    }
}

fn check_xray() -> Finding {
    let o = std::process::Command::new("hyprctl").args(["-j", "getoption", "misc:session_lock_xray"]).output();
    match o {
        Ok(o) if o.status.success() => {
            let s = String::from_utf8_lossy(&o.stdout);
            if s.contains("\"int\": 1") || s.contains("\"bool\": true") || s.contains("\"int\":1") {
                ok("misc.session_lock_xray is on")
            } else {
                fail(
                    "live mode, but misc.session_lock_xray is off: the transparent lock shows black",
                    "add hl.config({ misc = { session_lock_xray = true } }) to hyprland.lua, or use frames mode",
                )
            }
        }
        _ => warn("could not query misc.session_lock_xray with hyprctl", "check it in hyprland.lua"),
    }
}

fn frame_log_tail() -> Option<Finding> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")?;
    let p = PathBuf::from(dir).join("animated-space-background").join("frame.log");
    let text = std::fs::read_to_string(&p).ok()?;
    let tail: Vec<&str> = text.lines().rev().take(3).collect();
    if tail.is_empty() {
        return None;
    }
    Some(warn(
        format!("{} has errors from hyprlock's reload_cmd; latest: {}", p.display(), tail[0]),
        "see the log; the last good frame was shown instead",
    ))
}

fn selinux_note() -> Option<String> {
    let e = std::fs::read_to_string("/sys/fs/selinux/enforce").ok()?;
    (e.trim() == "1").then(|| {
        "SELinux is enforcing; if a check above fails with a permission error, look for denials with\n    \
         sudo ausearch -m AVC,USER_AVC -ts boot | grep -Ei 'animated-space|hyprlock'"
            .to_string()
    })
}

/// Run every check, print the report, and return whether nothing failed.
pub fn run_and_print(config_dir: &Path) -> bool {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"));
    let main = config_dir.join("hyprlock.conf");
    let ours = config_dir.join("animated-space-background-hyprlock.conf");
    let mut all: Vec<Finding> = vec![check_hyprlock_binary()];

    match std::fs::read_to_string(&main) {
        Err(e) => all.push(fail(
            format!("{}: {e}", main.display()),
            format!(
                "create it with `source = {}` (example: /usr/share/animated-space-background/hyprland/hyprlock.conf.example)",
                tilde(&ours, &home)
            ),
        )),
        Ok(text) => {
            let (f, sources) = check_main("hyprlock.conf", &text, &home, config_dir, &ours);
            all.extend(f);
            for s in sources.iter().filter(|s| !same_file(s, &ours)) {
                if let Ok(t) = std::fs::read_to_string(s) {
                    all.extend(check_other_source(&tilde(s, &home), &t));
                }
            }
        }
    }

    match std::fs::read_to_string(&ours) {
        Err(e) => all.push(fail(format!("{}: {e}", ours.display()), REGEN)),
        Ok(text) => {
            let outs = crate::wayland::list_outputs().ok().filter(|o| !o.is_empty());
            if let Some(o) = &outs {
                let sized: Vec<(String, u32, u32)> = o.iter().map(|o| (o.name.clone(), o.width, o.height)).collect();
                all.extend(aspect_notes(&sized).into_iter().map(ok));
            }
            let pairs: Option<Vec<(String, String)>> =
                outs.map(|o| o.into_iter().map(|o| (o.name, o.description)).collect());
            let (f, bgs) = check_generated("animated-space-background-hyprlock.conf", &text, pairs.as_deref());
            all.extend(f);
            if text.contains(LIVE_MARKER) {
                all.push(check_xray());
            }
            all.extend(check_lock_rate(&bgs));
            all.extend(check_files(&bgs, &home));
        }
    }
    all.extend(frame_log_tail());

    println!("hyprlock:");
    for f in &all {
        let tag = match f.level {
            Level::Ok => "  OK  ",
            Level::Warn => "  WARN",
            Level::Fail => "  FAIL",
        };
        println!("{tag} {}", f.text);
    }
    if let Some(n) = selinux_note() {
        println!("  note {n}");
    }
    match all.iter().find(|f| f.level == Level::Fail).or_else(|| all.iter().find(|f| f.level == Level::Warn)) {
        Some(f) => {
            let kind = if f.level == Level::Fail { "problem" } else { "warning" };
            println!("hyprlock: first {kind}: {}\n  fix: {}", f.text, f.fix.as_deref().unwrap_or("-"));
        }
        None => println!("hyprlock: all checks passed"),
    }
    all.iter().all(|f| f.level != Level::Fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: &str = "\
# my lock
source = ~/.config/hypr/animated-space-background-hyprlock.conf   # earth
general {
    hide_cursor = true
}
label {
    monitor =
    text = cmd[update:1000] echo ##1
}
";

    #[test]
    fn parses_sources_blocks_and_comments() {
        let items = parse(MAIN);
        assert_eq!(
            items[0],
            Item::Source { line: 2, path: "~/.config/hypr/animated-space-background-hyprlock.conf".into() }
        );
        match &items[2] {
            Item::Block { name, keys, line } => {
                assert_eq!((name.as_str(), *line), ("label", 6));
                assert_eq!(keys[1], ("text".into(), "cmd[update:1000] echo #1".into()));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(items.len(), 3);
    }

    #[test]
    fn nested_blocks_do_not_leak_keys() {
        let items = parse("source = a\ninput-field {\n  inner {\n    source = b\n  }\n  size = 1\n}\n");
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].get("size"), Some("1"));
        assert_eq!(items[1].get("source"), None);
    }

    #[test]
    fn expands_like_hyprlock() {
        let h = Path::new("/hm/u");
        assert_eq!(expand("~/.config/x", h, Path::new("/etc")), PathBuf::from("/hm/u/.config/x"));
        assert_eq!(expand("$HOME/x", h, Path::new("/etc")), PathBuf::from("/hm/u/x"));
        assert_eq!(expand("x.conf", h, Path::new("/hm/u/.config/hypr")), PathBuf::from("/hm/u/.config/hypr/x.conf"));
        assert_eq!(expand("/abs", h, Path::new("/etc")), PathBuf::from("/abs"));
    }

    #[test]
    fn monitor_rule_matches_hyprlock() {
        assert!(monitor_matches("", "DP-1", "Dell U2720Q"));
        assert!(monitor_matches("DP-1", "DP-1", "x"));
        assert!(!monitor_matches("DP-2", "DP-1", "x"));
        assert!(monitor_matches("desc:Dell", "DP-1", "Dell U2720Q"));
        assert!(monitor_matches("Dell U27", "DP-1", "Dell U2720Q"));
    }

    #[test]
    fn stdout_path_like_hyprlock() {
        assert_eq!(path_from_stdout("/run/x.png\n"), "/run/x.png");
        assert_eq!(path_from_stdout("file:///run/x.png\n"), "/run/x.png");
        assert_eq!(path_from_stdout(""), "");
    }

    #[test]
    fn main_conf_checks() {
        let home = Path::new("/hm/u");
        let dir = Path::new("/hm/u/.config/hypr");
        let ours = dir.join("animated-space-background-hyprlock.conf");
        let (f, s) = check_main("hyprlock.conf", MAIN, home, dir, &ours);
        assert!(f.iter().all(|f| f.level == Level::Ok), "{f:?}");
        assert_eq!(s, vec![ours.clone()]);

        let (f, _) = check_main("hyprlock.conf", "general {\n}\n", home, dir, &ours);
        assert_eq!(f[0].level, Level::Fail);
        assert!(f[0]
            .fix
            .as_deref()
            .unwrap()
            .contains("source = ~/.config/hypr/animated-space-background-hyprlock.conf"));

        let extra = format!("{MAIN}background {{\n    monitor =\n    path = /x.png\n}}\n");
        let (f, _) = check_main("hyprlock.conf", &extra, home, dir, &ours);
        assert!(f.iter().any(|f| f.level == Level::Fail && f.text.contains("own `background`")), "{f:?}");
    }

    fn gen(blocks: &[(&str, &str)]) -> String {
        blocks
            .iter()
            .map(|(m, extra)| format!("background {{\n    monitor = {m}\n    path = /p.png\n{extra}}}\n"))
            .collect()
    }

    #[test]
    fn generated_conf_checks() {
        let laptop = [("eDP-1".to_string(), "LG Display".to_string())];
        let docked = [("eDP-1".to_string(), "LG Display".to_string()), ("DVI-I-1".to_string(), "Dell".to_string())];
        // current format: one block for every monitor -> OK whatever is attached, even with no session
        let text = gen(&[("", "    reload_cmd = x frame --size auto\n")]);
        for outs in [Some(&laptop[..]), Some(&docked[..]), None] {
            let (f, bgs) = check_generated("g", &text, outs);
            assert!(f.iter().all(|f| f.level == Level::Ok), "{f:?}");
            assert_eq!(bgs[0].reload_cmd, "x frame --size auto");
        }

        // the reported case: generated while docked, now undocked -> black
        let old = gen(&[("DVI-I-1", "")]);
        let (f, _) = check_generated("g", &old, Some(&laptop));
        assert!(f.iter().any(|f| f.level == Level::Fail && f.text.starts_with("eDP-1:")), "{f:?}");
        assert!(f.iter().any(|f| f.level == Level::Warn && f.text.contains("older per-monitor format")), "{f:?}");
        // the same old file while docked: works, but warns that it is tied to a display
        let (f, _) = check_generated("g", &old, Some(&docked[1..]));
        assert!(f.iter().all(|f| f.level != Level::Fail), "{f:?}");
        assert!(f.iter().any(|f| f.level == Level::Warn));

        // the disable stub
        let stub =
            "# animated-space-background disabled: plain Quasar crust lock background.\nbackground {\n    path =\n}\n";
        let (f, _) = check_generated("g", stub, Some(&laptop));
        assert_eq!(f[0].level, Level::Fail);
        assert!(f[0].text.contains("stub"));

        // old named file and no session: cannot tell, warn
        let (f, _) = check_generated("g", &old, None);
        assert!(f.iter().any(|f| f.level == Level::Warn && f.text.contains("not checked")));
    }

    #[test]
    fn aspect_notes_describe_cover_scaling() {
        let one = vec![("eDP-1".to_string(), 1920, 1200)];
        assert!(aspect_notes(&one).is_empty());
        let docked = vec![("eDP-1".to_string(), 1920, 1200), ("DVI-I-1".to_string(), 3840, 2160)];
        let n = aspect_notes(&docked);
        assert_eq!(n[1], "DVI-I-1 3840x2160: pixel-exact (the shared frame is 3840x2160)");
        // 16:10 panel showing a 16:9 frame: 10 % of the width cut, 5 % per side
        assert_eq!(n[0], "eDP-1 1920x1200: scaled from 3840x2160, 5 % cropped at left and right");
        let same_shape = vec![("A".to_string(), 1920, 1080), ("B".to_string(), 3840, 2160)];
        assert_eq!(aspect_notes(&same_shape)[0], "A 1920x1080: scaled from 3840x2160, same shape");
    }

    #[test]
    fn lock_rate_vs_generated_reload_time() {
        use crate::config::LockConfig;
        use crate::frame::LockRate;
        let bg = |rt: &str| Bg {
            line: 3,
            monitor: String::new(),
            path: "/p".into(),
            reload_cmd: "q frame".into(),
            reload_time: rt.into(),
        };
        let fast = LockRate { interval: 1.0, reason: "on mains power".into() };
        // a 0.1.x file (reload_time = 10) with adaptive on: regenerate
        let f = lock_rate_findings(&[bg("10")], &LockConfig::default(), &fast);
        assert!(f.iter().any(|f| f.level == Level::Warn && f.text.contains("reload_time = 10")), "{f:?}");
        assert!(f.iter().any(|f| f.text == "lock refresh now: 1.0 FPS (on mains power)"), "{f:?}");
        // matching file: only the OK line
        let f = lock_rate_findings(&[bg("1")], &LockConfig::default(), &fast);
        assert!(f.iter().all(|f| f.level == Level::Ok));
        let off = LockConfig { adaptive: false, ..LockConfig::default() };
        let slow = LockRate { interval: 10.0, reason: "adaptive refresh is off".into() };
        let f = lock_rate_findings(&[bg("10")], &off, &slow);
        assert!(f.iter().all(|f| f.level == Level::Ok) && f[0].text.contains("every 10 s"), "{f:?}");
    }

    #[test]
    fn versions() {
        assert_eq!(parse_version("Hyprlock version v0.9.2"), Some((0, 9, 2)));
        assert_eq!(parse_version("Hyprlock version v0.10.0-1"), Some((0, 10, 0)));
        assert_eq!(parse_version("hyprlock 0.6.0"), Some((0, 6, 0)));
        assert!((0, 6) < MIN_HYPRLOCK && (0, 9) >= MIN_HYPRLOCK && (1, 0) >= MIN_HYPRLOCK);
    }
}
