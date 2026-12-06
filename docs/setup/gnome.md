# GNOME setup

GNOME Shell does not let other programs draw the desktop background, so on GNOME **47–50** a Shell extension (`animated-space-background-gnome`) does it:

- It starts the animated-space-background renderer as a private client of GNOME Shell.
- It keeps the renderer's windows invisible: minimized, on every workspace, hidden from the overview and Alt+Tab.
- It paints a live copy of them as the background on the desktop, in the overview and behind the lock screen.

GNOME **46 and older** (EL9's GNOME 40, Ubuntu 24.04's GNOME 46) get a **still**: the current frame, re-rendered every 5 minutes and set as a normal wallpaper. `animated-space-background enable` sets up the idle chain, with backups, on every version.

> **Status.** The extension was syntax-checked but not run in GNOME Shell while writing this. It relies on GNOME Shell internals that change between releases (handled per version for 47, 48, 49 and 50). Please report results with your GNOME version ([TESTING.md](../TESTING.md)).

## 1. Requirements

```bash
gnome-shell --version        # GNOME Shell 47.x – 50.x for the live wallpaper
echo $XDG_SESSION_TYPE       # wayland
```

| Distribution | GNOME version | Desktop and lock screen | Login screen (`--greeter`) |
|---|---|---|---|
| EL 10 | 47 | live | extension in GDM |
| Fedora 41+ | 47+ | live | extension in GDM if `/etc/dconf/db/gdm.d` exists (not a target; untested) |
| Debian 13 | 48 | live | extension in GDM |
| Ubuntu 26.04 | 50 | live | Ubuntu's login-screen setting |
| EL 9 | 40 | still | not supported |
| Ubuntu 24.04 | 46 | still | Ubuntu's login-screen setting |

## 2. Install

Install `animated-space-background` (on EL also `animated-space-background-gnome`; [install.md](install.md)), then **log out and back in once**. GNOME Shell only discovers newly installed extensions at login. Then check:

```bash
gnome-extensions info animated-space-background@battlestarsc.github.io    # State: INACTIVE / DISABLED is fine at this point
animated-space-background check
```

## 3. Turn it on

Run this once, in a terminal inside your GNOME session:

```bash
animated-space-background enable
```

It sets up two parts, both by default:

| Part | GNOME 47–50 | GNOME 40–46 |
|---|---|---|
| Desktop (`--desktop`) | enables the extension: animated desktop, overview and lock screen | a still of the Earth as the background, re-rendered every `static_refresh` seconds; GNOME shows it, blurred, on the lock screen too |
| Lock screen and idle times (`--lock-screen`) | the idle chain below | the same |

The **login screen** (GDM) is left alone unless you ask for it: `animated-space-background enable --greeter` ([§4](#4-login-screen-gdm-opt-in)).

Within a few seconds every monitor shows its own animated scene. The extension starts and stops the renderer itself; the XDG autostart entry deliberately does nothing on GNOME 47+.

- **Overview:** workspace thumbnails and the overview background show the animation too.
- **Lock screen:** the extension stays active while locked, so the lock screen background is animated. GNOME applies its own blur and dimming to the lock screen background; that is GNOME's design and is not changed.
- **HDR (GNOME 48+):** with HDR switched on in *Settings → Displays*, animated-space-background renders 10-bit PQ with bright star and glint highlights (see `[hdr]` in [configuration.md](configuration.md)).
- **Multiple monitors and scaling:** handled per monitor, including fractional scaling.

### Idle chain

`enable` writes these GNOME settings, the same ones *Settings → Privacy & Security → Screen Lock* and *Settings → Power* change:

| Setting | Value (defaults) |
|---|---|
| `org.gnome.desktop.session idle-delay` | `--lock-after` minutes (15) |
| `org.gnome.desktop.screensaver lock-enabled`, `lock-delay` | `true`, 0: lock as soon as the screen blanks |
| `org.gnome.settings-daemon.plugins.power sleep-inactive-ac-timeout` | raised to 30 min after the whole chain (lock + saver + off + 30 = 100 min) if it would come sooner; "never suspend" and longer times are kept |

**GNOME has no screensaver stage.** When GNOME locks it always fades the screen to black, and GNOME Settings Daemon turns the displays off 30 seconds later (both are fixed in GNOME's code). The animated lock screen shows whenever you wake the screen. So on GNOME, `--saver-after` and `--off-after` only delay automatic suspend. With `--lock-after 0` GNOME never locks by itself and blanks after `--saver-after` + `--off-after` minutes instead. Battery settings are not changed.

### Backups and undo

Before changing anything, `enable` records every setting with its old and new value in `~/.local/share/animated-space-background/gnome-backup/manifest`. It also records whether the extension was already enabled. Running `enable` again (say with other times) keeps the original values. `disable` reads that record ([§8](#8-turn-it-off--uninstall)).

`enable --desktop` or `enable --lock-screen` sets up one part. The parts combine.

## 4. Login screen (GDM, opt-in)

```bash
animated-space-background enable --greeter
```

This asks for your sudo password and runs `sudo animated-space-background greeter enable`. That renders a still of the Earth to `/var/lib/animated-space-background/greeter.png` (with built-in settings; it reads nothing from your home directory) and puts it behind GDM's login dialog:

| System | How | Written |
|---|---|---|
| Ubuntu 24.04, 26.04 | Ubuntu's own login-screen background setting (`com.ubuntu.login-screen background-picture-uri`) | `/usr/share/gdm/dconf/95-animated-space-background`, then `/usr/share/gdm/generate-config` |
| Debian 13 | the Animated Space Background extension, enabled for GDM's session | `/usr/share/gdm/dconf/95-animated-space-background`, then `/usr/share/gdm/generate-config` |
| EL 10 | the same extension | `/etc/dconf/db/gdm.d/95-animated-space-background`, then `dconf update` |
| EL 9 (GNOME 40) | not supported (no extension support in GDM before 47 and no Ubuntu setting); left unchanged | – |

- GDM picks the change up at its next start, so **reboot** to see it.
- The picture is a still: GDM runs as its own user and cannot see your session's frames. Run `animated-space-background enable --greeter` again to refresh it.
- Extensions another file already enables for GDM stay enabled.
- `animated-space-background disable --greeter` (or `disable` with no options) removes the file and compiles GDM's settings again.
- On Debian 13 and EL 10 the login screen needs `animated-space-background-gnome` from this version (its metadata allows GDM's session).

## 5. Tuning

Settings live in `~/.config/animated-space-background/config.toml` ([configuration.md](configuration.md)). `animated-space-background mode real|classic` switches the version and applies it at once ([real-mode.md](real-mode.md)). The renderer re-reads the file when the extension restarts it. To apply any other change immediately:

```bash
pkill -HUP -f '^([^ ]*/)?animated-space-background run'
```

## 6. Troubleshooting

| Symptom | Check / fix |
|---|---|
| `Extension "animated-space-background@…" does not exist` | Log out and in once after installing. |
| Extension enabled, normal wallpaper still shows | `journalctl --user -b \| grep -i animated-space-background` shows extension messages (`[animated-space-background] …`) and renderer messages. If it reports "No journal files were found", see [troubleshooting §2](troubleshooting.md#2-where-the-logs-are). Is the renderer running? `pgrep -af animated-space-background`. |
| Still the old behaviour after an upgrade | `pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'` (the extension restarts the new binary); if the extension itself changed, log out and in ([upgrading](upgrading.md#after-every-upgrade)). |
| Extension shows an error in the Extensions app | Click it for the error text; report it with `gnome-shell --version`. |
| A "animated-space-background" window appears in Alt+Tab or the overview | The window-hiding overrides didn't apply on this GNOME version; please report it. Disable the extension meanwhile. |
| Wallpaper freezes for ~10 s at a time | GNOME stopped sending frame callbacks to the hidden renderer window. The renderer's watchdog refreshes every 10 s; please report your GNOME version. |

To restart everything without logging out:

```bash
gnome-extensions disable animated-space-background@battlestarsc.github.io
gnome-extensions enable animated-space-background@battlestarsc.github.io
```

## 7. GNOME 46 and older

`animated-space-background enable` works the same way. The desktop part:

- marks your account as opted in and starts animated-space-background; the autostart entry then starts it at each login;
- renders the current frame every `static_refresh` seconds (default 300) to `~/.local/share/animated-space-background/wallpaper-{a,b}.png`;
- sets it as `org.gnome.desktop.background picture-uri` (and `picture-uri-dark` on GNOME 42+), with `picture-options` `zoom`.

GNOME's lock screen shows the desktop background, blurred, so it shows the still too. There is no extension on these versions; the image is a normal GNOME wallpaper. The idle chain is the same as on 47–50.

## 8. Turn it off / uninstall

```bash
animated-space-background disable
```

- **Extension:** disabled, unless it was already enabled before `enable`.
- **GNOME 46 and older:** the wallpaper stops and your earlier background comes back.
- **Settings:** each one goes back to its old value, but only while it still holds the value `enable` wrote. A setting you changed since, in GNOME Settings or with `gsettings`, is **kept**, and `disable` says so.
- **Login screen:** if you set it up, `disable` runs `sudo animated-space-background greeter disable`.
- When everything is restored, the record is moved to `gnome-backup.restored-<time>`.

`--desktop`, `--lock-screen` and `--greeter` restore single parts.

**Set up by 0.2.6 or older** (no record): `disable` does what 0.2.6 did. It disables the extension or stops the still, and changes no other setting; those versions changed none. On GNOME 46 and older, pick a new background in *Settings → Appearance*.

Then remove the packages ([install.md](install.md)).
