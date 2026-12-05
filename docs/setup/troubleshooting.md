# Troubleshooting

This page covers problems common to every desktop. Each desktop guide also has its own table: [Hyprland §12](hyprland.md#12-troubleshooting), [KDE §10](kde.md#10-troubleshooting), [GNOME §6](gnome.md#6-troubleshooting).

## 1. Start with `quasar-earth check`

Run it in a terminal **inside the desktop session**, not over SSH or on a text console:

```bash
quasar-earth check
```

| Line | What it tells you |
|---|---|
| `config: … (not present, using defaults)` | No config file: fine. A config error is printed here with the offending key. |
| `font: …` | The glyph font was found. If it wasn't, install DejaVu (`dejavu-sans-mono-fonts` on EL, `fonts-dejavu-mono` or `fonts-dejavu-core` on Debian/Ubuntu). |
| `runtime dir: …` | `$XDG_RUNTIME_DIR` is set and usable. Without it, nothing works; that means you are not in a normal login session. |
| `mode: classic` / `real` | The version in use. In real mode, the following lines report the sun, Moon phase and cloud source. |
| `run plan for this session: …` | What `quasar-earth run` would do here: `Layer` (Hyprland and other wlroots compositors), `Export` (Plasma 6), `StaticRefresh` (GNOME ≤ 46, Plasma 5), or `Exit(...)` with the reason, for example GNOME 47+ where the extension starts it. |
| `session: XDG_CURRENT_DESKTOP=… WAYLAND_DISPLAY=…` | What the session looks like to quasar-earth. An empty `WAYLAND_DISPLAY` means no Wayland session is reachable from this terminal. |
| `self-test: rendered … ok` | The renderer works. |
| hyprlock lines | Only when `~/.config/hypr/hyprlock.conf` exists. They check the lock setup step by step and name the fix; see [Hyprland §7](hyprland.md#7-lock-screen-hyprlock). |

`check` exits non-zero if a hyprlock check fails. `quasar-earth outputs` lists the monitors as quasar-earth sees them.

## 2. Where the logs are

quasar-earth writes its messages to stderr, prefixed `quasar-earth:`. Where they end up depends on what started it.

| Started by | Read the log with |
|---|---|
| you, in a terminal | the terminal. This is the quickest way to see what is wrong: stop the running copy with `pkill -x quasar-earth` and run `quasar-earth run`. On GNOME 47+ this does not work, because the extension owns the renderer. |
| GNOME extension | `journalctl -b --user \| grep -i quasar-earth`. This shows the extension's `[quasar-earth] …` lines and the renderer's messages. |
| Plasma, GNOME ≤ 46 (XDG autostart) | `journalctl -b --user \| grep quasar-earth` |
| GDM login screen (extension, Debian 13 / EL 10) | `journalctl -b _UID=$(id -u gdm) \| grep -i quasar` (needs root or the `adm`/`systemd-journal` group; on Debian the user is `Debian-gdm`) |
| Hyprland `hl.exec_cmd` / `exec-once` | wherever Hyprland's own stderr goes. Under uwsm or a systemd-managed session that is the journal; otherwise it is usually not kept. Run it in a terminal instead. |
| `quasar-earth.service` (user unit) | `journalctl --user -b -u quasar-earth` |
| hyprlock's `reload_cmd` (`frame`) | `$XDG_RUNTIME_DIR/quasar-earth/frame.log`. hyprlock shows nothing of the command's stderr, so `frame` appends its errors to this file. `check --hyprlock` shows the latest ones. |
| the cloud download (real mode) | `systemctl --user status quasar-earth-clouds.service` and `journalctl --user -u quasar-earth-clouds` |

**`journalctl --user` says "No journal files were found".** Your journal is not stored per user. That is the case with volatile storage (`Storage=volatile`, or no `/var/log/journal`), where journald keeps a single journal for everyone. Read your own messages from the system journal instead:

```bash
journalctl -b _UID=$(id -u) | grep -i quasar-earth
```

This needs read access to the system journal: membership in `systemd-journal` (or `wheel`/`adm` on many distributions), or `sudo`. To keep per-user journals across reboots, create the persistent directory and restart journald:

```bash
sudo mkdir -p /var/log/journal
sudo systemctl restart systemd-journald
```

## 3. Common problems

| Symptom | Likely cause and fix |
|---|---|
| `quasar-earth enable` did nothing visible | On GNOME, the extension is discovered only at login, so log out and in once after installing, then run `enable` again. Elsewhere, read what `enable` printed: on Hyprland you still have to add the `pcall(require, "quasar-earth")` and hyprlock `source` lines. |
| `enable` on GNOME: `dconf: No such file or directory` | Install dconf (`sudo apt install dconf-cli`, `sudo dnf install dconf`) and run it again. Nothing was changed. |
| `disable`: "no record of `quasar-earth enable`" | `enable` never ran for this account with a version that keeps a record (KDE Plasma 6: 0.2.6+, GNOME and Plasma 5: 0.2.7+), or the record under `~/.local/share/quasar-earth/` was deleted. GNOME and Plasma 5 then do what 0.2.6 did; Plasma 6 prints the manual steps. |
| Login screen unchanged after `enable --greeter` | GDM reads it at its next start: reboot. Then `sudo quasar-earth greeter enable` again shows any error. On SDDM / Plasma Login Manager, see [kde.md §10](kde.md#10-troubleshooting). |
| Static artwork only, never animates | An X11 session (`echo $XDG_SESSION_TYPE` prints `x11`), GNOME ≤ 46, or Plasma 5. Animation needs Wayland and GNOME 47+, Plasma 6 or a wlroots compositor. Otherwise the daemon is not running: `pgrep -a quasar-earth`. |
| Wallpaper missing after login, works when started by hand | Autostart is not wired up. Hyprland: the `pcall(require, …)` line or the `hyprland.start` block is missing ([Hyprland §3](hyprland.md#3-replace-your-static-wallpaper-in-hyprlandlua)). Other wlroots compositors: add the autostart line ([other-wlroots.md](other-wlroots.md)). |
| `already running for this Wayland display; exiting` | Only one wallpaper runs per Wayland display. A second start is harmless. To restart, run `pkill -x quasar-earth` first. |
| Everything stopped after editing `config.toml` | The file has an unknown key or an out-of-range value. A running wallpaper keeps its previous settings when the new file is invalid. A fresh start, `frame` and `check` refuse it and name the key. Fix it, then `pkill -HUP -x quasar-earth`. |
| Still the old behaviour after upgrading | The running process is the old binary. See [Upgrading](upgrading.md#after-every-upgrade). |
| Black or plain lock screen on Hyprland | `quasar-earth check --hyprlock` names the cause. The usual ones are a lock file from an old version, a missing `source` line, or another `background` block ([Hyprland §12](hyprland.md#12-troubleshooting)). |
| `mode real` shows synthetic clouds | No cloud map yet, or the map is older than `cloud_max_age`. Run `quasar-earth check --mode real` to see the reason, then `quasar-earth fetch-clouds` to see curl's error, if any ([real-mode.md](real-mode.md#check-it)). |
| CPU use higher than expected | `quasar-earth bench --size WxH` measures one update. Lower `fps` and `battery_fps`. A fullscreen window, an output that is off, or a lock screen should stop wallpaper work entirely; if they don't, report it with your compositor version. |
| Glyphs blurry on a scaled monitor | The compositor did not offer `wp_viewporter` / fractional scaling to the client. Start `quasar-earth run` in a terminal: on such outputs it logs the buffer size it uses. |
| Moon covers the lock-screen clock | The Moon avoids the column around 70 % of the width (x 58–84 %, y 33–72 %), where the Quasar hyprlock layout and Breeze put their controls. If your lock screen puts its controls elsewhere, set `reserve_controls = false` to let the Moon use the whole sky. |

## 4. Reporting a problem

Open an issue at <https://github.com/BattlestarSC/Caitlin-space-ascii-art-animated-desktop-background/issues> and include:

```bash
quasar-earth --version
quasar-earth check
quasar-earth outputs
echo "$XDG_SESSION_TYPE $XDG_CURRENT_DESKTOP"
```

Also include:

- the desktop and its version: `gnome-shell --version`, `plasmashell --version`, or `hyprctl version`;
- your distribution;
- the relevant log lines (section 2).

`check` prints full paths, which contain your user name. Replace it, for example with `~`, before posting.
