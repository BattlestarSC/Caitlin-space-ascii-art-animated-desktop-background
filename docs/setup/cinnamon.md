# Linux Mint (Cinnamon)

Status: **new and not yet run on a Mint machine.** Everything below has been tested only in containers: the package installs on a Linux Mint 22.3 image and the X11 version draws there under Xvfb (CI checks this on every change; a Mint 23 image passed the same test once, before its pre-release repository was withdrawn), and the setup flow ran with a stand-in session. Cinnamon itself (its window manager, the desktop icons, the lock screen) has not run with it yet. Please report what you see.

## 1. Install

Mint is Ubuntu-based, so the Ubuntu package fits: the 24.04 build for Mint 22.x, the 26.04 build for Mint 23. The [README](../../README.md#install-on-linux-mint) walks through download, install and setup step by step for new Linux users; [install.md](install.md) has the reference details.

## 2. Turn it on

In a terminal inside your Cinnamon session (not as root):

```bash
animated-space-background enable
```

It asks:

1. **Which sunlight**: classic (a slowly swinging sun) or real (the real sun's direction).
2. **The ring station**: show the 1952 von Braun wheel, with a ferry that docks one to three times a day.
3. **Solar flares**: download NASA's flare list every hour (a few kB) so the planet shows aurorae after Earth-facing flares.
4. **On an X11 session only: the default session.** Keep X11, or make **Wayland Cinnamon** your default from the next login.

To answer without questions: `animated-space-background enable --mode classic --station --flares --x11`. The options are `--station`/`--no-station`, `--flares`/`--no-flares` and `--wayland`/`--x11`.

The wallpaper then starts at every login (XDG autostart) and right away.

### The station later

Run `enable` again and answer the station question differently, or pass `--station` / `--no-station`. It writes `[scene] station` in `~/.config/animated-space-background/config.toml` and makes a running wallpaper re-read it at once (since 0.1.1). After editing the file by hand, reload with

```bash
pkill -HUP -f '^([^ ]*/)?animated-space-background run'
```

or log out and in. The long pattern is needed because the kernel shortens process names to 15 characters, so `pkill animated-space-background` matches nothing.

The station circles the planet below the rings every 3 hours and is hidden behind it for part of each orbit; the ferry docks 1–3 times per UTC day at random times.

## 3. X11 or Wayland

| Session | How it animates | Notes |
|---|---|---|
| X11 (Mint's default up to 22.x) | The X11 version: a desktop window behind your icons on each monitor | Clicks pass through to the desktop. Keeps drawing behind full-screen windows (cheap), stops while the screens are off. |
| Wayland (Cinnamon 6.8, Mint 23) | The layer-shell daemon, as on Hyprland | Cinnamon 6.6 (Mint 22.x) marks Wayland as experimental, and its compositor may lack the layer-shell protocol. |

**Switching the default session** (question 4, or `sudo animated-space-background session wayland`) changes only which session the login screen starts:

- your remembered session (AccountsService), and
- LightDM's default for users who never logged in (`/etc/lightdm/lightdm.conf.d/90-animated-space-background.conf`).

It does **not** change your desktop settings: Cinnamon's X11 and Wayland sessions share them (panels, applets, themes, keyboard shortcuts). The login screen's session menu still offers X11. Both values are recorded first, in `/var/lib/animated-space-background/session-backup/manifest`.

## 4. Turn it off

```bash
animated-space-background disable
```

It stops the wallpaper, turns the flare download off and, if you switched the default session, puts the previous one back (`sudo animated-space-background session restore`). If you have chosen another session yourself since then, yours is kept.

## 5. Not done yet

- **Lock screen**: cinnamon-screensaver shows your normal desktop background, not the animation.
- **Not verified on real hardware**: stacking under Muffin together with nemo-desktop's icons, multi-monitor layouts, and the session switch with Mint's real LightDM and AccountsService.

If the desktop stays plain, run `animated-space-background check`; "run plan for this session" should say `X11` (X11) or `Layer` (Wayland). See [troubleshooting.md](troubleshooting.md).
