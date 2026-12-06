//! Keeps the man pages (docs/man/) in step with the program: every command
//! and option in `--help`, and every config.toml key, must be documented,
//! and each page's `.TH` line must carry the crate version.

const MAN1: &str = include_str!("../docs/man/animated-space-background.1");
const MAN5: &str = include_str!("../docs/man/animated-space-background-config.5");
const MAN7: &str = include_str!("../docs/man/animated-space-background-setup.7");
const MAIN_RS: &str = include_str!("main.rs");
const CONFIG_RS: &str = include_str!("config.rs");

/// Undo the roff escapes used in the pages, so `\-\-mode` reads `--mode`.
fn plain(roff: &str) -> String {
    roff.replace("\\-", "-").replace("\\(dq", "\"")
}

/// Subcommand names from the COMMANDS section of the usage text.
fn commands() -> Vec<String> {
    let usage = super::USAGE;
    let start = usage.find("COMMANDS:\n").expect("COMMANDS section") + "COMMANDS:\n".len();
    let section = &usage[start..usage[start..].find("\n\n").map_or(usage.len(), |e| start + e)];
    section
        .lines()
        .filter(|l| l.starts_with("    ") && !l.starts_with("     "))
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

/// Long options the parser accepts (`Long("name")` in main.rs).
fn long_options() -> Vec<String> {
    MAIN_RS
        .split("Long(\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .filter(|name| !matches!(*name, "help" | "version"))
        .map(|name| format!("--{name}"))
        .collect()
}

/// `pub field:` names of a struct in config.rs.
fn fields(strukt: &str) -> Vec<String> {
    let start = CONFIG_RS.find(&format!("pub struct {strukt} {{")).unwrap_or_else(|| panic!("struct {strukt}"));
    let body = &CONFIG_RS[start..start + CONFIG_RS[start..].find("\n}").expect("struct end")];
    body.lines()
        .filter_map(|l| l.trim().strip_prefix("pub "))
        .filter_map(|l| l.split(':').next())
        .filter(|f| !f.contains(' '))
        .map(str::to_string)
        .collect()
}

/// The `.SH` section of a page that starts with `heading`, up to the next `.SH`.
fn section<'a>(page: &'a str, heading: &str) -> &'a str {
    let start = page.find(&format!("\n.SH {heading}\n")).unwrap_or_else(|| panic!("section {heading}"));
    let rest = &page[start + 1..];
    &rest[..rest[1..].find("\n.SH ").map_or(rest.len(), |e| e + 1)]
}

#[test]
fn every_command_is_documented() {
    let cmds = commands();
    assert!(cmds.len() >= 13, "parsed commands: {cmds:?}");
    let doc = plain(section(MAN1, "COMMANDS"));
    for c in cmds {
        assert!(
            doc.contains(&format!(".TP\n.B {c}")),
            "animated-space-background.1 COMMANDS lacks a `.TP` entry for `{c}`"
        );
    }
}

#[test]
fn every_option_is_documented() {
    let opts = long_options();
    assert!(opts.len() >= 20, "parsed options: {opts:?}");
    let doc = plain(section(MAN1, "OPTIONS"));
    for o in opts {
        assert!(doc.contains(&o), "animated-space-background.1 OPTIONS lacks `{o}`");
    }
}

#[test]
fn every_config_key_is_documented() {
    let man = plain(MAN5);
    for (strukt, heading) in [
        ("Config", "TOP-LEVEL KEYS"),
        ("SceneConfig", "[scene]"),
        ("RealConfig", "[real]"),
        ("FlaresConfig", "[flares]"),
        ("LockConfig", "[lock]"),
        ("HdrConfig", "[hdr]"),
        ("OutputOverride", "[outputs.\"NAME\"]"),
    ] {
        let keys = fields(strukt);
        assert!(!keys.is_empty(), "no fields parsed for {strukt}");
        let doc = section(&man, heading);
        for k in keys {
            // Tables are documented in their own sections.
            if strukt == "Config" && matches!(k.as_str(), "scene" | "real" | "flares" | "lock" | "hdr" | "outputs") {
                assert!(man.contains(&format!(".SH [{k}")), "animated-space-background-config.5 lacks section [{k}]");
                continue;
            }
            let documented =
                doc.lines().filter(|l| l.starts_with(".BR ")).any(|l| l.split([' ', '"', ',']).any(|t| t == k));
            assert!(documented, "animated-space-background-config.5 {heading} lacks a `.BR` entry for key `{k}`");
        }
    }
}

#[test]
fn pages_carry_the_crate_version() {
    let want = format!("\"animated-space-background {}\"", env!("CARGO_PKG_VERSION"));
    for (name, page) in [
        ("animated-space-background.1", MAN1),
        ("animated-space-background-config.5", MAN5),
        ("animated-space-background-setup.7", MAN7),
    ] {
        let th = page.lines().find(|l| l.starts_with(".TH ")).unwrap_or_else(|| panic!("{name}: no .TH"));
        assert!(th.contains(&want), "{name}: .TH must name {want}: {th}");
    }
}
