//! Every place that carries the release version must agree with Cargo.toml
//! (AGENTS.md §5). Otherwise the release builds packages under the wrong
//! name, or not at all; `tools/bump-version.sh` updates them together.

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn hint() -> String {
    format!("run `tools/bump-version.sh {VERSION} \"...\"` (Cargo.toml says {VERSION})")
}

#[test]
fn rpm_spec_matches() {
    let spec = include_str!("../packaging/rpm/animated-space-background.spec");
    let v = spec.lines().find_map(|l| l.strip_prefix("Version:")).map(str::trim);
    assert_eq!(v, Some(VERSION), "RPM spec Version: {}", hint());
    let top = spec.split("%changelog\n").nth(1).and_then(|c| c.lines().next()).unwrap_or("");
    assert!(top.ends_with(&format!(" - {VERSION}-1")), "RPM %changelog top entry {top:?}: {}", hint());
}

#[test]
fn debian_changelog_matches() {
    let top = include_str!("../packaging/debian/changelog").lines().next().unwrap_or("");
    assert!(
        top.starts_with(&format!("animated-space-background ({VERSION}-")),
        "debian/changelog top entry {top:?}: {}",
        hint()
    );
}

#[test]
fn plasma_metadata_matches() {
    let meta = include_str!("../integrations/plasma/com.github.battlestarsc.animatedspacebackground/metadata.json");
    assert!(meta.contains(&format!("\"Version\": \"{VERSION}\"")), "Plasma metadata.json Version: {}", hint());
}
