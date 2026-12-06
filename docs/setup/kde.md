# KDE Plasma setup

On Plasma 6, Animated Space Background is a **wallpaper plugin**, the same kind of thing as Plasma's own "Image" or "Slideshow" wallpapers. It works on the desktop and on the lock screen. `animated-space-background enable` also sets up the idle chain (lock, screensaver, displays off) and the login screen, with backups that `animated-space-background disable` restores from.

Two pieces cooperate:

- **`animated-space-background` daemon.** It runs in your session (started automatically) and computes the animation as a tiny character grid, about 50 KB per update. A new file is published only when the picture changes.
- **Plugin (`animated-space-background-plasma`).** It runs inside Plasma (`plasmashell`, and the lock screen greeter) and expands that grid to full resolution on the GPU with a small shader. Its output is pixel-identical to animated-space-background's own renderer.

Plasma draws the wallpaper itself, so panels, desktop icons, activities and the lock screen all behave exactly as with any other wallpaper.

> **Status.** The plugin's QML and shader were verified headless with Qt 6 + Mesa: pixel-identical output and live updates. The Plasma desktop and lock screen themselves were not run while writing this; please report results ([TESTING.md](../TESTING.md)).

**Contents**

1. [Requirements](#1-requirements)
2. [Install](#2-install)
3. [Turn it on](#3-turn-it-on)
4. [Lock screen and idle chain](#4-lock-screen-and-idle-chain)
5. [Login screen](#5-login-screen)
6. [Backups and restore](#6-backups-and-restore)
7. [How it works](#7-how-it-works)
8. [Multiple monitors, scaling, HDR](#8-multiple-monitors-scaling-hdr)
9. [Tuning](#9-tuning)
10. [Troubleshooting](#10-troubleshooting)
11. [Plasma 5 (Kubuntu 24.04 and older)](#11-plasma-5-kubuntu-2404-and-older)
12. [Turn it off / uninstall](#12-turn-it-off--uninstall)

---

## 1. Requirements

**Plasma 6, Wayland session.** Check with:

```bash
plasmashell --version                  # plasmashell 6.x
echo $XDG_SESSION_TYPE                 # wayland
```

| Distribution | Plasma 6? |
|---|---|
| Fedora 40+ | yes |
| EL 9 / 10 | yes, from **EPEL** (KDE SIG) |
| Debian 13 | yes |
| Kubuntu 25.04+, including 26.04 | yes |
| Kubuntu 24.04 | no: Plasma 5.27, see [section 11](#11-plasma-5-kubuntu-2404-and-older) |

On a **Plasma X11 session** the plugin loads but the daemon cannot read monitor sizes (it needs Wayland), so you get the static Quasar artwork instead of the animation.

## 2. Install

Install `animated-space-background` (on EL also `animated-space-background-plasma`) as described in [install.md](install.md):

- **EL:** enable EPEL and CRB first.
- **Debian/Ubuntu:** the package pulls in the QML modules it needs (`qml6-module-qtquick`, `qml6-module-qtcore`, `qml6-module-qt-labs-folderlistmodel`).

Then check:

```bash
animated-space-background check                     # font found, "run plan for this session: Export"
ls /usr/share/plasma/wallpapers/com.github.battlestarsc.animatedspacebackground/
```

Plasma lists newly installed wallpaper plugins without a restart. If "Animated Space Background" does not appear in the list in the next step, log out and back in once.

## 3. Turn it on

### Fast path

In a terminal inside your Plasma session, as yourself (not with `sudo`):

```bash
animated-space-background enable
```

It sets up three parts. Pick some with `--desktop`, `--lock-screen`, `--greeter` (they combine); with none, all three:

| Part | What changes |
|---|---|
| **Desktop** | Every desktop (all screens, all activities) gets the Animated Space Background wallpaper, through Plasma's scripting interface. |
| **Lock screen** | The lock screen wallpaper, its clock, and the idle chain ([section 4](#4-lock-screen-and-idle-chain)). |
| **Login screen** | A still of the scene on SDDM or Plasma Login Manager ([section 5](#5-login-screen)). This needs root: `enable` runs `sudo animated-space-background greeter enable`, so it asks for your password. |

Then it starts the daemon; from the next login the autostart entry `/etc/xdg/autostart/animated-space-background.desktop` starts it.

**Before it changes anything**, it saves a copy of each file and records every key it sets ([section 6](#6-backups-and-restore)). It prints each change as `old -> new`.

Examples:

```bash
animated-space-background enable --lock-screen --lock-after 5 --off-after 20   # only the lock screen, shorter chain
animated-space-background enable --desktop                                      # only the wallpaper
animated-space-background enable --greeter                                      # only the login screen
```

Running `enable` again, for example with other timeouts, updates the settings and keeps the original values for `disable`.

### Manually, through System Settings

**Desktop:**

1. Right-click the desktop and choose **Desktop and Wallpaper…**.
2. **Wallpaper type:** choose **Animated Space Background**.
3. **Apply**. Repeat per screen if you use different wallpapers per screen.

**Lock screen:** System Settings → **Security & Privacy → Screen Locking** → **Appearance: Configure…** → **Wallpaper type: Animated Space Background** → OK → Apply. Menu names may differ slightly between Plasma 6 releases.

**Daemon:** it starts at login on its own (see [section 7](#7-how-it-works)). To start it now without logging out:

```bash
animated-space-background run >/dev/null 2>&1 & disown
```

Until the daemon has published its first frame (about a second), and whenever it isn't running, the plugin shows the original static Animated Space Background artwork. It never shows a blank screen.

## 4. Lock screen and idle chain

The KDE lock screen loads wallpaper plugins too, so the same plugin animates there; the daemon keeps running while the session is locked.

`enable` sets up this chain (minutes; each stage counts from the previous one):

| Stage | Default | Option | What happens |
|---|---|---|---|
| Lock | 15 min without input | `--lock-after` | The screen locks, showing the animated Earth with the clock and password field. |
| Screensaver | 10 min | `--saver-after` | Only the Earth: see below. |
| Displays off | 45 min | `--off-after` | Displays off, 70 minutes after the last input with the defaults. Dimming starts one minute earlier. |

`0` turns a stage off: `--lock-after 0` never locks by itself, `--off-after 0` never turns the displays off (and never dims).

**How the screensaver stage works on KDE, and its limit.** The Breeze lock screen hides its password field 10 seconds after the last key press or mouse movement; Plasma fixes those 10 seconds and offers no setting for them. `enable` makes the clock disappear with it, so from then on only the animated Earth is on screen. Any input brings the clock and password field back. So on KDE the "pure Earth" view starts 10 seconds after the last input on the lock screen, not after `--saver-after` minutes; `--saver-after` only shifts the time the displays turn off (lock + saver + off).

The keys it sets (shown with `-> value` when `enable` runs):

| File | Group | Key | Value |
|---|---|---|---|
| `kscreenlockerrc` | `[Greeter]` | `WallpaperPlugin` | `com.github.battlestarsc.animatedspacebackground` |
| | `[Greeter][LnF][General]` | `hideClockWhenIdle` (Plasma 6.6+) or `alwaysShowClock` (older) | `true` / `false` |
| | `[Daemon]` | `Autolock`, `Timeout` | `true`, lock minutes |
| `powerdevilrc` | `[AC][Display]` | `TurnOffDisplayWhenIdle`, `TurnOffDisplayIdleTimeoutSec` | `true`, (lock + saver + off) × 60 |
| | | `TurnOffDisplayIdleTimeoutWhenLockedSec` | (saver + off) × 60, counted from the lock |
| | | `DimDisplayIdleTimeoutSec` | 60 s before the displays go off |
| | `[AC][SuspendAndShutdown]` | `AutoSuspendIdleTimeoutSec` | only if it would suspend before the chain ends: raised to 30 min after it |

**Why PowerDevil changes too.** Plasma's defaults on mains power dim after 5 minutes, turn the displays off after 10 and suspend after 15. Left alone, they would blank the screen before the lock ever showed. Only the **On AC Power** profile changes; this is also the profile of desktops without a battery. The battery profiles keep Plasma's shorter timers, so on battery the displays may go off before the lock. Whether the machine suspends at all stays your choice; `enable` only moves the time later when needed.

`enable` reloads the screen locker and power management, so the chain applies at once. Test it:

```bash
loginctl lock-session
```

The lock screen's clock and password field are drawn by Plasma at their usual positions. animated-space-background keeps the column around 70 % of the screen width free of the Moon, which suits the Breeze lock screen layout.

## 5. Login screen

The login screen (greeter) runs before anyone logs in, as a system user that cannot read your files, so it gets a **still image** of the scene, not the animation.

`enable` (or `enable --greeter`) runs, through sudo:

```bash
sudo animated-space-background greeter enable --size <largest monitor> --mode <your mode>
```

It renders the current scene with the built-in settings to `/var/lib/animated-space-background/greeter.png` and reads nothing from your home directory. Then:

- **Plasma Login Manager** (`plasmalogin`): it writes the drop-in `/etc/plasmalogin.conf.d/90-animated-space-background.conf`, which selects the Image wallpaper with that file. Settings in `/etc/plasmalogin.conf` win over drop-ins. If that file already sets a login screen wallpaper (done through System Settings → Login Screen), `enable` names the lines that override it.
- **SDDM**: it sets `background` and `type` in the current theme's `theme.conf.user` (`/usr/share/sddm/themes/<theme>/`). This works for Breeze and themes like it. The old file is copied and the keys recorded in `/var/lib/animated-space-background/greeter-backup/`.

The display manager is the one `display-manager.service` points to; LightDM and others are refused with a message (GDM is covered in the [GNOME guide](gnome.md#4-login-screen-gdm-opt-in)). `kde-greeter`, the command's name in 0.2.6, still works. Without a terminal (scripts), `enable` skips this part and prints the command. Run `enable --greeter` again to refresh the still, for example after switching to real mode.

## 6. Backups and restore

Everything `enable` changes is recorded in `~/.local/share/animated-space-background/kde-backup/` **before** it is changed:

| File | Content |
|---|---|
| `kscreenlockerrc.before-enable` | Copy of `~/.config/kscreenlockerrc` before the first `enable` |
| `powerdevilrc.before-enable` | Copy of `~/.config/powerdevilrc` (if it existed) |
| `plasma-org.kde.plasma.desktop-appletsrc.before-enable` | Copy of the desktop layout, with each desktop's wallpaper settings |
| `manifest` | Every key with its value before the first `enable` and the value written; each desktop's earlier wallpaper plugin; the login screen's display manager |

The copies are taken once, so they always show the state before animated-space-background first changed anything. A later `enable` adds to the manifest and keeps the original "before" values.

`animated-space-background disable` restores from the manifest, not by copying the old files back: copying would undo everything else you changed since. For each key:

- **Still holds the value `enable` wrote:** it gets its old value back, or is removed if it was not set before.
- **Changed since** (in System Settings, by hand, by another tool): your value is kept, and `disable` reports it as `kept … (changed since enable)`.

Desktops still showing Animated Space Background get their earlier wallpaper plugin back; Plasma kept that plugin's settings (your image, slideshow folder), so they return as they were. Desktops added after `enable` (a new monitor or activity) get the Image plugin. Other keys in the same files are never touched. A file that `enable` created and that holds nothing else afterwards is deleted.

When every part is restored, the directory is renamed to `kde-backup.restored-<time>`, so the next `enable` starts from fresh copies. Restoring only some parts (`disable --lock-screen`) keeps the manifest for the others.

**Without a manifest**, `disable` changes nothing and exits with an error that says why and how to turn each part off by hand. This happens if `enable` was never run by this user, or the directory was deleted.

## 7. How it works

```
animated-space-background run  ─(only when the picture changes)─▶  $XDG_RUNTIME_DIR/animated-space-background/grid/
   (CPU, ~2 Hz)                                         atlas-3840x2160.png      glyph shapes + layout
                                                        grid-3840x2160-NNN.png   colours + glyph per cell
                                                               │  inotify (no polling)
                                                               ▼
                                     plasmashell / kscreenlocker_greet: Animated Space Background plugin
                                     (GPU shader expands the grid to native resolution)
```

- **Startup.** The XDG autostart entry runs `animated-space-background run --autostart` at login. On Plasma it chooses the **export** role.
- **Idle until selected.** If no desktop and no lock screen uses the Animated Space Background plugin, the daemon does no work, checking only every 30 s. Merely installing the package therefore changes nothing and costs nothing.
- **No polling in Plasma.** The plugin watches the grid directory and reloads only when a new grid appears. Plasma's renderer redraws the wallpaper only then.
- **Cost.** About 1 % of one core for a 4K screen at 2 Hz on the daemon side, plus Plasma compositing the changed wallpaper twice a second. Measure on your machine with `animated-space-background bench --size 3840x2160`.

## 8. Multiple monitors, scaling, HDR

**Multiple monitors (desktop and lock screen):**

- **Each screen gets a complete scene** at its own native resolution: the full Earth and Moon, about 426 × 127 characters, with the glyph size following the screen's height.
- **One grid per distinct pixel size.** The daemon watches every monitor (up to 16) and publishes one grid per distinct resolution. Each screen's plugin picks the grid that matches its own size in physical pixels.
- **Identical monitors share one grid.** Two 4K monitors cost one computation per update and show exactly the same moment, pixel for pixel.
- **Different sizes are computed separately**, all at the same scene time.
- **The lock screen works the same way.** It runs as your user, reads the same grids, and puts one wallpaper on each screen.
- **Fractional scaling** (e.g. 150 %) is handled. The plugin works in physical pixels, so glyphs stay crisp.
- **Rotated (portrait) monitors** get a portrait-sized grid.
- **Hot-plugging** a monitor publishes its size within a frame.
- **Per-monitor settings** (`[outputs."NAME"]`, [configuration.md](configuration.md#outputsname)):
  - Monitors of the **same size share one grid**, so the first of them by connector name decides `font_scale` and `reserve_controls`. The daemon logs when another monitor's overrides therefore do not apply.
  - `enabled = false` stops publishing for that size. That screen then shows the static artwork, unless another enabled monitor has the same size.
- **Login screen:** one still, rendered at the largest monitor. Every screen shows it scaled to cover; a screen with another aspect ratio is centre-cropped.

**HDR:**

- **What you will see.** With HDR on in *System Settings → Display & Monitor*, KWin composites the Plasma wallpaper as SDR content. It looks like the SDR version, at the brightness of Plasma's SDR brightness setting, with the palette unchanged. This applies to the desktop, the lock screen and the login screen.
- **Why there are no highlights.** The extra-bright highlights (star twinkle peaks, ocean glint, the lit atmosphere rim) need animated-space-background's own Wayland surface with `wp_color_management_v1`. That surface is used on Hyprland and other wlroots compositors and on GNOME 48+, not on Plasma.
  - The daemon does publish a per-cell HDR boost in each grid, but the plugin's shader ignores it, because a wallpaper plugin draws into plasmashell's SDR scene.
- **Not tested:** whether a newer Qt/Plasma lets wallpaper plugins output HDR.

## 9. Tuning

Settings live in `~/.config/animated-space-background/config.toml`; see [configuration.md](configuration.md). `animated-space-background mode real|classic` switches the version ([real-mode.md](real-mode.md)); the wallpaper and lock screen follow within a frame. For example:

```toml
fps = 2.0
battery_fps = 1.0

[scene]
milky_way = 1.0
twinkle = 1.0

[outputs."DP-1"]          # names: `animated-space-background outputs` or KScreen's connector names
font_scale = 1.25
```

Apply with:

```bash
pkill -HUP -f '^([^ ]*/)?animated-space-background run'
```

The plugin itself has no settings page; everything is in the daemon's config.

## 10. Troubleshooting

| Symptom | Check / fix |
|---|---|
| Static artwork although new grid files keep appearing (`ls -l $XDG_RUNTIME_DIR/animated-space-background/grid/` shows new `grid-…png` files every few seconds) | 0.1.0 and older: the plugin started before the daemon had created that folder and never noticed it. Run `systemctl --user restart plasma-plasmashell` (or log out and in). Fixed in 0.1.1: the plugin looks again every 3 s until the animation is live. |
| Static artwork, never animates after an upgrade | Restart the daemon and plasmashell ([upgrading](upgrading.md#after-every-upgrade)). |
| Static artwork, never animates | Is the daemon running? `pgrep -af animated-space-background`. Are grids published? `ls $XDG_RUNTIME_DIR/animated-space-background/grid/`. Start it by hand to see its log: `animated-space-background run`. A message about the Plasma plugin not being selected means it isn't selected for any desktop or the lock screen yet (re-checked every 30 s). |
| "Animated Space Background" missing from Wallpaper type | `ls /usr/share/plasma/wallpapers/com.github.battlestarsc.animatedspacebackground`; log out and in. |
| Plasma errors | `journalctl --user -b -u plasma-plasmashell \| grep -i -A3 -E 'animated-?space-?background'`. Restart the shell without logging out: `systemctl --user restart plasma-plasmashell`. |
| Black wallpaper | Usually a QML/shader error, reported in the journal as above. Missing QML modules on Debian/Ubuntu: `sudo apt install qml6-module-qtcore qml6-module-qt-labs-folderlistmodel`. |
| Lock screen shows the static artwork | The daemon wasn't running when you locked, or the lock screen uses another plugin; check `kreadconfig6 --file kscreenlockerrc --group Greeter --key WallpaperPlugin`. |
| X11 session | Only the static artwork is available (section 1). |
| One monitor ignores its `[outputs."NAME"]` settings | It has the same size as another monitor, and the first by connector name decides. The daemon log names it. |
| Screen goes off before it locks | You are on battery (battery profiles are not changed), or the chain was not applied: `kreadconfig6 --file powerdevilrc --group AC --group Display --key TurnOffDisplayIdleTimeoutSec`. |
| `disable`: "no record of `animated-space-background enable`" | Nothing was changed. Follow the printed steps, or run `enable` (it records the current state) and then `disable`. |
| `disable`: "kept … (changed since enable)" | Intended: that setting was changed after `enable`, so your value stays. Change it in System Settings if you want the old one. |
| Login screen unchanged | Plasma Login Manager: does `/etc/plasmalogin.conf` set a wallpaper (`enable` warns)? SDDM: is the theme Breeze? `sudo animated-space-background greeter enable` shows the reason. The login screen updates only when it next appears (log out). |
| CPU use | `animated-space-background bench`; lower `fps` / `battery_fps`. |

Daemon logs go to stderr. Started by autostart, they reach the journal: `journalctl --user -b | grep animated-space-background`. The copy that `animated-space-background enable` starts writes to `$XDG_RUNTIME_DIR/animated-space-background/daemon.log` instead. If that reports "No journal files were found", see [troubleshooting §2](troubleshooting.md#2-where-the-logs-are).

## 11. Plasma 5 (Kubuntu 24.04 and older)

The plugin requires Plasma 6, so Plasma 5.27 gets **still images**, re-rendered every `static_refresh` seconds (default 300). `animated-space-background enable` sets up the same three parts, with the same backups and restore ([section 6](#6-backups-and-restore)):

| Part | Plasma 5 |
|---|---|
| Desktop | Each desktop's wallpaper plugin and image are recorded. The wallpaper then sets the still on every desktop with `plasma-apply-wallpaperimage` (`~/.local/share/animated-space-background/wallpaper-{a,b}.png`). It runs from the autostart entry at each login. |
| Lock screen | `kscreenlockerrc`: the Image wallpaper with `~/.local/share/animated-space-background/lockscreen.png` (refreshed with the desktop), `alwaysShowClock=false` (the clock fades with the password field), `[Daemon] Autolock` and `Timeout` |
| Idle chain | PowerDevil 5's `powermanagementprofilesrc`, **AC profile only**: `[AC][DPMSControl] idleTime` (seconds) = lock + saver + off; `[AC][DimDisplay] idleTime` (ms) one minute earlier; `[AC][SuspendSession] idleTime` (ms) raised to 30 min after the chain if suspend is on and would come sooner |
| Login screen | SDDM, as on Plasma 6 ([section 5](#5-login-screen)) |

Differences from Plasma 6:

- PowerDevil 5 has no separate "turn off when locked" time. The displays turn off at the same total idle time (70 min with the defaults), counted from the last input.
- PowerDevil writes `powermanagementprofilesrc` at your first login. If it is missing, `enable` says so and leaves the idle chain out; log in once more (or open *System Settings → Power Management*) and run `enable --lock-screen` again.
- `disable` puts back each desktop's earlier image, but only on desktops that still show an animated-space-background still. It stops the wallpaper first, so the refresh cannot put the still back.
- Set up by 0.2.6 or older (no record): `disable` stops the wallpaper as 0.2.6 did. Pick a new wallpaper (right-click the desktop → *Configure Desktop and Wallpaper*).

Upgrading to Plasma 6, for example Kubuntu 26.04, gives you the live plugin. Run `animated-space-background enable` again after the upgrade.

## 12. Turn it off / uninstall

```bash
animated-space-background disable                    # everything enable set up
animated-space-background disable --lock-screen      # one part: --desktop, --lock-screen, --greeter
```

This restores the recorded settings as described in [section 6](#6-backups-and-restore), asks for sudo for the login screen, and stops the daemon once neither the desktop nor the lock screen uses it.

Then remove the packages ([install.md](install.md)). `~/.config/animated-space-background/` holds your settings, `~/.local/share/animated-space-background/kde-backup.restored-*` the old copies; `$XDG_RUNTIME_DIR/animated-space-background/` is cleared at logout anyway.
