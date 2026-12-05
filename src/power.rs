//! Mains/battery detection from sysfs (no D-Bus, no UPower dependency).
//!
//! On battery when at least one `Battery` supply exists, no `Mains`/`USB`
//! supply reports `online=1`, and some battery reports `Discharging`.
//! Desktops without batteries are always "on mains".

use std::path::Path;

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

/// 1-minute load average from /proc/loadavg.
pub fn load_1m() -> Option<f64> {
    std::fs::read_to_string("/proc/loadavg").ok()?.split_whitespace().next()?.parse().ok()
}

/// CPUs this process may run on (respects affinity and cgroup limits).
pub fn cpu_count() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

pub fn on_battery() -> bool {
    on_battery_at(Path::new("/sys/class/power_supply"))
}

pub fn on_battery_at(root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(root) else { return false };
    let mut any_battery_discharging = false;
    let mut mains_online = false;
    for e in entries.flatten() {
        let p = e.path();
        let kind = read(&p.join("type")).unwrap_or_default();
        match kind.as_str() {
            "Battery" => {
                // Peripheral batteries (mice, headsets) report scope=Device.
                if read(&p.join("scope")).as_deref() == Some("Device") {
                    continue;
                }
                if read(&p.join("status")).as_deref() == Some("Discharging") {
                    any_battery_discharging = true;
                }
            }
            "Mains" | "USB" | "USB_C" | "USB_PD" if read(&p.join("online")).as_deref() == Some("1") => {
                mains_online = true;
            }
            _ => {}
        }
    }
    any_battery_discharging && !mains_online
}

#[cfg(test)]
mod tests {
    use super::*;

    fn supply(root: &Path, name: &str, files: &[(&str, &str)]) {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        for (f, v) in files {
            std::fs::write(d.join(f), format!("{v}\n")).unwrap();
        }
    }

    #[test]
    fn detection() {
        let root = std::env::temp_dir().join(format!("qe-power-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        assert!(!on_battery_at(&root), "desktop: no supplies");
        supply(&root, "BAT0", &[("type", "Battery"), ("status", "Discharging")]);
        supply(&root, "AC", &[("type", "Mains"), ("online", "0")]);
        assert!(on_battery_at(&root));
        supply(&root, "AC", &[("type", "Mains"), ("online", "1")]);
        assert!(!on_battery_at(&root));
        supply(&root, "AC", &[("type", "Mains"), ("online", "0")]);
        supply(&root, "BAT0", &[("type", "Battery"), ("status", "Charging")]);
        assert!(!on_battery_at(&root));
        supply(&root, "hidpp_battery_0", &[("type", "Battery"), ("scope", "Device"), ("status", "Discharging")]);
        assert!(!on_battery_at(&root), "mouse battery ignored");
        let _ = std::fs::remove_dir_all(&root);
    }
}
