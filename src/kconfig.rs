//! Minimal editor for KConfig INI files (`kscreenlockerrc`, `powerdevilrc`,
//! SDDM's `theme.conf.user`), used by `enable`/`disable` on KDE.
//!
//! It changes single keys and leaves every other byte of the file alone:
//! comments, blank lines, key order, other groups, localized keys. Values are
//! read and written with KConfig's escapes (`\s \t \n \r \\`). Groups are
//! addressed by path, `["AC", "Display"]` for `[AC][Display]`. Keys or groups
//! marked immutable (`[$i]`) are never changed.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    lines: Vec<String>,
    /// The file ended with a newline (kept as it was).
    trailing_newline: bool,
}

/// A parsed group header: its path, and whether it carries `[$i]`.
fn parse_header(line: &str) -> Option<(Vec<String>, bool)> {
    let t = line.trim();
    if !t.starts_with('[') || !t.ends_with(']') {
        return None;
    }
    let inner = &t[1..t.len() - 1];
    let mut parts: Vec<String> = inner.split("][").map(str::to_string).collect();
    let mut immutable = false;
    if parts.last().is_some_and(|p| p == "$i") {
        parts.pop();
        immutable = true;
    }
    if parts.is_empty() {
        // A bare `[$i]` line at the top marks the whole file immutable.
        return Some((Vec::new(), immutable));
    }
    Some((parts, immutable))
}

/// `Key[$i]=value` -> ("Key", flags "[$i]", "value"). Localized keys
/// (`Name[de]`) keep their locale in the flags and never match a plain key.
fn parse_entry(line: &str) -> Option<(&str, &str, &str)> {
    let t = line.trim_start();
    if t.is_empty() || t.starts_with('#') || t.starts_with('[') {
        return None;
    }
    let eq = t.find('=')?;
    let lhs = t[..eq].trim_end();
    let value = &t[eq + 1..];
    match lhs.find('[') {
        Some(b) => Some((&lhs[..b], &lhs[b..], value)),
        None => Some((lhs, "", value)),
    }
}

pub fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('s') => out.push(' '),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('x') => {
                let hex: String = it.by_ref().take(2).collect();
                match u8::from_str_radix(&hex, 16) {
                    Ok(b) => out.push(b as char),
                    Err(_) => {
                        out.push_str("\\x");
                        out.push_str(&hex);
                    }
                }
            }
            Some(o) => {
                out.push('\\');
                out.push(o);
            }
            None => out.push('\\'),
        }
    }
    out
}

pub fn escape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let n = v.chars().count();
    for (i, c) in v.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            ' ' if i == 0 || i + 1 == n => out.push_str("\\s"),
            c => out.push(c),
        }
    }
    out
}

/// `[A][B]` -> ["A", "B"] (the inverse of `header`; no `[$i]`).
pub fn parse_group(s: &str) -> Option<Vec<String>> {
    match parse_header(s)? {
        (path, false) if !path.is_empty() && path.iter().all(|p| !p.is_empty()) => Some(path),
        _ => None,
    }
}

pub fn header(group: &[&str]) -> String {
    group.iter().map(|g| format!("[{g}]")).collect()
}

impl Doc {
    pub fn parse(text: &str) -> Doc {
        let trailing_newline = text.is_empty() || text.ends_with('\n');
        let lines = if text.is_empty() { Vec::new() } else { text.lines().map(str::to_string).collect() };
        Doc { lines, trailing_newline }
    }

    pub fn render(&self) -> String {
        let mut s = self.lines.join("\n");
        if self.trailing_newline && !s.is_empty() {
            s.push('\n');
        }
        s
    }

    /// Line ranges `[start, end)` of each section with this path (the header
    /// line is `start - 1`; the top-level section has no header). A group may
    /// appear more than once; KConfig merges them, later ones winning.
    fn sections(&self, group: &[&str]) -> Vec<(usize, usize, bool)> {
        let mut out = Vec::new();
        let mut cur: Option<(usize, bool)> = if group.is_empty() { Some((0, false)) } else { None };
        for (i, l) in self.lines.iter().enumerate() {
            if let Some((path, imm)) = parse_header(l) {
                if let Some((s, im)) = cur.take() {
                    out.push((s, i, im));
                }
                if !path.is_empty() && path.iter().map(String::as_str).eq(group.iter().copied()) {
                    cur = Some((i + 1, imm));
                }
            }
        }
        if let Some((s, im)) = cur {
            out.push((s, self.lines.len(), im));
        }
        out
    }

    fn file_immutable(&self) -> bool {
        self.lines
            .iter()
            .take_while(|l| parse_header(l).map_or(true, |(p, _)| p.is_empty()))
            .any(|l| parse_header(l).is_some_and(|(p, imm)| p.is_empty() && imm))
    }

    /// Indices of the plain (non-localized) entries for `key`.
    fn entries(&self, group: &[&str], key: &str) -> Vec<(usize, bool)> {
        let mut out = Vec::new();
        for (s, e, _) in self.sections(group) {
            for (i, line) in self.lines.iter().enumerate().take(e).skip(s) {
                if let Some((k, flags, _)) = parse_entry(line) {
                    // `[de]` is a locale, `[$i]`/`[$e]` are flags.
                    let localized = flags.split(']').any(|p| p.starts_with('[') && !p.starts_with("[$"));
                    if k == key && !localized {
                        out.push((i, flags.contains("$i")));
                    }
                }
            }
        }
        out
    }

    /// The value KConfig would read (the last occurrence wins), unescaped.
    pub fn get(&self, group: &[&str], key: &str) -> Option<String> {
        let (i, _) = *self.entries(group, key).last()?;
        parse_entry(&self.lines[i]).map(|(_, _, v)| unescape(v))
    }

    fn check_mutable(&self, group: &[&str], key: &str) -> Result<(), String> {
        if self.file_immutable() {
            return Err("the file is marked immutable ([$i])".into());
        }
        if self.sections(group).iter().any(|&(_, _, imm)| imm) {
            return Err(format!("group {} is marked immutable ([$i])", header(group)));
        }
        if self.entries(group, key).iter().any(|&(_, imm)| imm) {
            return Err(format!("{} {key} is marked immutable ([$i])", header(group)));
        }
        Ok(())
    }

    /// Set `key` in `group`, creating the group at the end if needed.
    /// Duplicate entries of the key are collapsed into one.
    pub fn set(&mut self, group: &[&str], key: &str, value: &str) -> Result<(), String> {
        self.check_mutable(group, key)?;
        let line = format!("{key}={}", escape(value));
        let found = self.entries(group, key);
        if let Some(&(first, _)) = found.first() {
            self.lines[first] = line;
            for &(i, _) in found.iter().skip(1).rev() {
                self.lines.remove(i);
            }
            return Ok(());
        }
        if let Some(&(s, e, _)) = self.sections(group).last() {
            // After the section's last non-blank line.
            let mut at = e;
            while at > s && self.lines[at - 1].trim().is_empty() {
                at -= 1;
            }
            self.lines.insert(at, line);
            return Ok(());
        }
        if group.is_empty() {
            // Top level: before the first group header.
            let at = self.lines.iter().position(|l| parse_header(l).is_some_and(|(p, _)| !p.is_empty()));
            self.lines.insert(at.unwrap_or(self.lines.len()), line);
            return Ok(());
        }
        if self.lines.last().is_some_and(|l| !l.trim().is_empty()) {
            self.lines.push(String::new());
        }
        self.lines.push(header(group));
        self.lines.push(line);
        self.trailing_newline = true;
        Ok(())
    }

    /// Remove `key` from `group`; a group left without entries is removed
    /// too (with one blank line before it), so set-then-delete restores the
    /// original text.
    pub fn delete(&mut self, group: &[&str], key: &str) -> Result<(), String> {
        let found = self.entries(group, key);
        if found.is_empty() {
            return Ok(());
        }
        self.check_mutable(group, key)?;
        for &(i, _) in found.iter().rev() {
            self.lines.remove(i);
        }
        if group.is_empty() {
            return Ok(());
        }
        for (s, e, _) in self.sections(group).into_iter().rev() {
            if !self.lines[s..e].iter().all(|l| l.trim().is_empty()) {
                continue;
            }
            // Drop the header and its blank lines; at the end of the file
            // also the blank line that separated it from the group before.
            let at_end = e == self.lines.len();
            self.lines.drain(s - 1..e);
            if at_end {
                while self.lines.last().is_some_and(|l| l.trim().is_empty()) {
                    self.lines.pop();
                }
            }
        }
        Ok(())
    }

    /// Set, or delete when `value` is None.
    pub fn put(&mut self, group: &[&str], key: &str, value: Option<&str>) -> Result<(), String> {
        match value {
            Some(v) => self.set(group, key, v),
            None => self.delete(group, key),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RC: &str = "\
[$Version]
update_info=kscreenlocker.upd:0.1

[Daemon]
Autolock=false
Timeout=5

[Greeter]
WallpaperPlugin=org.kde.image

[Greeter][Wallpaper][org.kde.image][General]
Image=file:///usr/share/wallpapers/Next/
Name[de]=Bild
";

    #[test]
    fn reads_values_and_groups() {
        let d = Doc::parse(RC);
        assert_eq!(d.get(&["Daemon"], "Timeout").as_deref(), Some("5"));
        assert_eq!(d.get(&["Greeter"], "WallpaperPlugin").as_deref(), Some("org.kde.image"));
        assert_eq!(d.get(&["Greeter", "Wallpaper", "org.kde.image", "General"], "Name"), None);
        assert_eq!(d.get(&["Greeter", "LnF", "General"], "alwaysShowClock"), None);
        assert_eq!(d.render(), RC, "parse/render is lossless");
    }

    #[test]
    fn set_replaces_in_place_and_creates_groups() {
        let mut d = Doc::parse(RC);
        d.set(&["Daemon"], "Timeout", "15").unwrap();
        d.set(&["Daemon"], "Autolock", "true").unwrap();
        d.set(&["Greeter", "LnF", "General"], "alwaysShowClock", "false").unwrap();
        let out = d.render();
        assert!(out.contains("[Daemon]\nAutolock=true\nTimeout=15\n"));
        assert!(out.ends_with("Name[de]=Bild\n\n[Greeter][LnF][General]\nalwaysShowClock=false\n"));
        // New key in an existing group goes after its last entry.
        let mut d = Doc::parse(RC);
        d.set(&["Daemon"], "LockGrace", "5").unwrap();
        assert!(d.render().contains("Timeout=5\nLockGrace=5\n\n[Greeter]"));
    }

    #[test]
    fn set_then_delete_restores_original_text() {
        for (g, k) in [
            (&["Greeter", "LnF", "General"][..], "alwaysShowClock"),
            (&["Daemon"][..], "LockGrace"),
            (&["AC", "Display"][..], "TurnOffDisplayIdleTimeoutSec"),
        ] {
            let mut d = Doc::parse(RC);
            d.set(g, k, "1").unwrap();
            d.delete(g, k).unwrap();
            assert_eq!(d.render(), RC, "{g:?} {k}");
        }
        let mut d = Doc::parse("");
        d.set(&["AC", "Display"], "X", "1").unwrap();
        assert_eq!(d.render(), "[AC][Display]\nX=1\n");
        d.delete(&["AC", "Display"], "X").unwrap();
        assert_eq!(d.render(), "");
    }

    #[test]
    fn last_duplicate_wins_and_set_collapses() {
        let mut d = Doc::parse("[A]\nk=1\n[B]\nk=x\n[A]\nk=2\n");
        assert_eq!(d.get(&["A"], "k").as_deref(), Some("2"));
        d.set(&["A"], "k", "3").unwrap();
        assert_eq!(d.render(), "[A]\nk=3\n[B]\nk=x\n[A]\n");
        assert_eq!(d.get(&["A"], "k").as_deref(), Some("3"));
    }

    #[test]
    fn immutable_is_respected() {
        let mut d = Doc::parse("[Daemon][$i]\nTimeout=5\n");
        assert!(d.set(&["Daemon"], "Timeout", "15").is_err());
        let mut d = Doc::parse("[Daemon]\nTimeout[$i]=5\n");
        assert_eq!(d.get(&["Daemon"], "Timeout").as_deref(), Some("5"));
        assert!(d.set(&["Daemon"], "Timeout", "15").is_err());
        let mut d = Doc::parse("[$i]\n[Daemon]\nTimeout=5\n");
        assert!(d.set(&["Daemon"], "Timeout", "15").is_err());
        assert!(Doc::parse(RC).clone().set(&["Daemon"], "Timeout", "1").is_ok());
    }

    #[test]
    fn escapes_round_trip() {
        for v in ["plain", " lead", "trail ", "a\\b", "tab\there", "new\nline", "file:///a b/c.png"] {
            assert_eq!(unescape(&escape(v)), v);
        }
        assert_eq!(unescape("\\x41\\sB"), "A B");
        let mut d = Doc::parse("");
        d.set(&["G"], "k", " x ").unwrap();
        assert_eq!(d.render(), "[G]\nk=\\sx\\s\n");
        assert_eq!(d.get(&["G"], "k").as_deref(), Some(" x "));
    }

    #[test]
    fn top_level_keys() {
        let mut d = Doc::parse("[General]\nbackground=a.png\n");
        assert_eq!(d.get(&[], "background"), None);
        d.set(&[], "x", "1").unwrap();
        assert_eq!(d.render(), "x=1\n[General]\nbackground=a.png\n");
        assert_eq!(d.get(&[], "x").as_deref(), Some("1"));
    }
}
