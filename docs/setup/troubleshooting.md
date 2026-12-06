# Troubleshooting

This page covers problems common to every desktop. Each desktop guide also has its own table: [Hyprland §12](hyprland.md#12-troubleshooting), [KDE §10](kde.md#10-troubleshooting), [GNOME §6](gnome.md#6-troubleshooting).

## 1. Start with `animated-space-background check`

Run it in a terminal **inside the desktop session**, not over SSH or on a text console:

```bash
animated-space-background check
```

| Line | What it tells you |
|---|---|
| `config: … (not present, using defaults)` | No config file: fine. A config error is printed here with the offending key. |
| `font: …` | The glyph font was found. If it wasn't, install DejaVu (`dejavu-sans-mono-fonts` on EL, `fonts-dejavu-mono` or `fonts-dejavu-core` on Debian/Ubuntu). |
| `runtime dir: …` | `$XDG_RUNTIME_DIR` is set and usable. Without it, nothing works; that means you are not in a normal login session. |
| `mode: classic` / `real` | The version in use. In real mode, the following lines report the sun, Moon phase and cloud source. |
| `run plan for this session: …` | What `animated-space-background run` would do here: `Layer` (Hyprland and other wlroots compositors), `Export` (Plasma 6), `StaticRefresh` (GNOME ≤ 46, Plasma 5), or `Exit(...)` with the reason, for example GNOME 47+ where the extension starts it. |
| `session: XDG_CURRENT_DESKTOP=… WAYLAND_DISPLAY=…` | What the session looks like to animated-space-background. An empty `WAYLAND_DISPLAY` means no Wayland session is reachable from this terminal. |
| `self-test: rendered … ok` | The renderer works. |
| hyprlock lines | Only when `~/.config/hypr/hyprlock.conf` exists. They check the lock setup step by step and name the fix; see [Hyprland §7](hyprland.md#7-lock-screen-hyprlock). |

`check` exits non-zero if a hyprlock check fails. `animated-space-background outputs` lists the monitors as animated-space-background sees them.

## 2. Where the logs are

animated-space-background writes its messages to stderr, prefixed `animated-space-background:`. Where they end up depends on what started it.

| Started by | Read the log with |
|---|---|
| you, in a terminal | the terminal. This is the quickest way to see what is wrong: stop the running copy with `pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'` and run `animated-space-background run`. On GNOME 47+ this does not work, because the extension owns the renderer. |
| GNOME extension | `journalctl -b --user \| grep -i animated-space-background`. This shows the extension's `[animated-space-background] …` lines and the renderer's messages. |
| Plasma, GNOME ≤ 46 (XDG autostart) | `journalctl -b --user \| grep animated-space-background` |
| GDM login screen (extension, Debian 13 / EL 10) | `journalctl -b _UID=$(id -u gdm) \| grep -i animated-space-background` (needs root or the `adm`/`systemd-journal` group; on Debian the user is `Debian-gdm`) |
| Hyprland `hl.exec_cmd` / `exec-once` | wherever Hyprland's own stderr goes. Under uwsm or a systemd-managed session that is the journal; otherwise it is usually not kept. Run it in a terminal instead. |
| `animated-space-background.service` (user unit) | `journalctl --user -b -u animated-space-background` |
| `animated-space-background enable` (the copy it starts right away; later logins start it through autostart, see the rows above) | `$XDG_RUNTIME_DIR/animated-space-background/daemon.log`, replaced each time `enable` starts the daemon |
| hyprlock's `reload_cmd` (`frame`) | `$XDG_RUNTIME_DIR/animated-space-background/frame.log`. hyprlock shows nothing of the command's stderr, so `frame` appends its errors to this file. `check --hyprlock` shows the latest ones. |
| the cloud download (real mode) | `systemctl --user status animated-space-background-clouds.service` and `journalctl --user -u animated-space-background-clouds` |

**`journalctl --user` says "No journal files were found".** Your journal is not stored per user. That is the case with volatile storage (`Storage=volatile`, or no `/var/log/journal`), where journald keeps a single journal for everyone. Read your own messages from the system journal instead:

```bash
journalctl -b _UID=$(id -u) | grep -i animated-space-background
```

This needs read access to the system journal: membership in `systemd-journal` (or `wheel`/`adm` on many distributions), or `sudo`. To keep per-user journals across reboots, create the persistent directory and restart journald:

```bash
sudo mkdir -p /var/log/journal
sudo systemctl restart systemd-journald
```

## 3. Common problems

| Symptom | Likely cause and fix |
|---|---|
| `animated-space-background enable` did nothing visible | On GNOME, the extension is discovered only at login, so log out and in once after installing, then run `enable` again. Elsewhere, read what `enable` printed: on Hyprland you still have to add the `pcall(require, "animated-space-background")` and hyprlock `source` lines. |
| `enable` on GNOME: `dconf: No such file or directory` | Install dconf (`sudo apt install dconf-cli`, `sudo dnf install dconf`) and run it again. Nothing was changed. |
| `disable`: "no record of `animated-space-background enable`" | `enable` never ran for this account, or the record under `~/.local/share/animated-space-background/` was deleted. GNOME and Plasma 5 then only disable the extension or stop the still; Plasma 6 prints the manual steps. |
| Login screen unchanged after `enable --greeter` | GDM reads it at its next start: reboot. Then `sudo animated-space-background greeter enable` again shows any error. On SDDM / Plasma Login Manager, see [kde.md §10](kde.md#10-troubleshooting). |
| Static artwork only, never animates | An X11 session (`echo $XDG_SESSION_TYPE` prints `x11`), GNOME ≤ 46, or Plasma 5. Animation needs Wayland and GNOME 47+, Plasma 6 or a wlroots compositor. Otherwise the daemon is not running: `pgrep -af animated-space-background`. |
| Wallpaper missing after login, works when started by hand | Autostart is not wired up. Hyprland: the `pcall(require, …)` line or the `hyprland.start` block is missing ([Hyprland §3](hyprland.md#3-replace-your-static-wallpaper-in-hyprlandlua)). Other wlroots compositors: add the autostart line ([other-wlroots.md](other-wlroots.md)). |
| `already running for this Wayland display; exiting` | Only one wallpaper runs per Wayland display. A second start is harmless. To restart, run `pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'` first. |
| Everything stopped after editing `config.toml` | The file has an unknown key or an out-of-range value. A running wallpaper keeps its previous settings when the new file is invalid. A fresh start, `frame` and `check` refuse it and name the key. Fix it, then `pkill -HUP -f '^([^ ]*/)?animated-space-background run'`. |
| Still the old behaviour after upgrading | The running process is the old binary. See [Upgrading](upgrading.md#after-every-upgrade). |
| Black or plain lock screen on Hyprland | `animated-space-background check --hyprlock` names the cause. The usual ones are a lock file from an old version, a missing `source` line, or another `background` block ([Hyprland §12](hyprland.md#12-troubleshooting)). |
| `mode real` shows synthetic clouds | No cloud map yet, or the map is older than `cloud_max_age`. Run `animated-space-background check --mode real` to see the reason, then `animated-space-background fetch-clouds` to see curl's error, if any ([real-mode.md](real-mode.md#check-it)). |
| CPU use higher than expected | `animated-space-background bench --size WxH` measures one update. Lower `fps` and `battery_fps`. A fullscreen window, an output that is off, or a lock screen should stop wallpaper work entirely; if they don't, report it with your compositor version. |
| Glyphs blurry on a scaled monitor | The compositor did not offer `wp_viewporter` / fractional scaling to the client. Start `animated-space-background run` in a terminal: on such outputs it logs the buffer size it uses. |
| Moon covers the lock-screen clock | The Moon avoids the column around 70 % of the width (x 58–84 %, y 33–72 %), where the Quasar hyprlock layout and Breeze put their controls. If your lock screen puts its controls elsewhere, set `reserve_controls = false` to let the Moon use the whole sky. |

## 4. Reporting a problem

Open an issue at <https://github.com/BattlestarSC/Caitlin-space-ascii-art-animated-desktop-background/issues> and include:

```bash
animated-space-background --version
animated-space-background check
animated-space-background outputs
echo "$XDG_SESSION_TYPE $XDG_CURRENT_DESKTOP"
```

Also include:

- the desktop and its version: `gnome-shell --version`, `plasmashell --version`, or `hyprctl version`;
- your distribution;
- the relevant log lines (section 2).

`check` prints full paths, which contain your user name. Replace it, for example with `~`, before posting.
