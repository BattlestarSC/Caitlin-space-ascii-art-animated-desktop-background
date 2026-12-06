# Upgrading

Install the new packages the same way you installed the old ones ([install.md](install.md)):

```bash
sudo dnf upgrade ./animated-space-background*.rpm          # EL
sudo apt install ./animated-space-background*.deb          # Debian / Ubuntu
```

A package upgrade never touches your settings (`~/.config/animated-space-background/`) or the snippet files that `enable` wrote. A running wallpaper, however, keeps running the **old** binary until it is restarted, so do the steps below.

## After every upgrade

1. **Restart the wallpaper** so it runs the new binary:

   | Desktop | How |
   |---|---|
   | Hyprland, other wlroots | `pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'; animated-space-background run >/dev/null 2>&1 & disown`, or the Super+Shift+W binding from [hyprland.md §9](hyprland.md#9-keybindings), or log out and in |
   | GNOME 47–50 | `pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'`: the extension starts the new binary within a few seconds. If the **extension** itself changed (the release notes say so), log out and back in, because GNOME Shell loads extension code only at login. |
   | KDE Plasma 6 | `pkill -f '^([^ ]*/)?animated-space-background (run|screensaver)'; animated-space-background run >/dev/null 2>&1 & disown`. If the **plugin** changed, also `systemctl --user restart plasma-plasmashell`, or log out and in. The lock screen loads the new plugin at the next lock. |
   | GNOME ≤ 46, Plasma 5 (refreshed still) | log out and in, or run the Hyprland command above |

   hyprlock needs no restart. It runs `animated-space-background frame` afresh for every new frame, so the next lock already uses the new binary.

2. **Check the setup:**

   ```bash
   animated-space-background --version
   animated-space-background check
   ```

   On Hyprland, `check` also runs the hyprlock checks. It says when the generated lock file is from an older version and needs regenerating, which is the most common upgrade step.

## Version-specific steps

Apply every section between your old version and the new one.

### 0.1.0 → 0.1.1: restart Plasma once (plugin changed)

**KDE Plasma 6 only.** The wallpaper plugin changed: it no longer stays on the static picture when it starts before the daemon, which happened at most logins and right after `enable`. Plasma loads plugin code only when the shell starts, so after upgrading run once:

```bash
systemctl --user restart plasma-plasmashell
```

or log out and in. Everything else needs only the usual restart above.

Also new in 0.1.1, nothing to do:

- **Every desktop:** `enable` asks whether to show the ring station, and a running wallpaper follows the answer at once (before, a changed answer showed only after the next login).
- **Linux Mint / Cinnamon on X11:** the wallpaper follows monitor changes made after it started, such as the layout Cinnamon applies at login or a monitor plugged in later.
- Messages of the daemon that `enable` starts now go to `$XDG_RUNTIME_DIR/animated-space-background/daemon.log`.

### Coming from quasar-earth (upstream)

animated-space-background is a fork of [quasar-earth](https://github.com/BattlestarSC/animated-ascii-earth-background) 0.2.7 under a new name. Every name changed: package, binary, GNOME extension (`animated-space-background@battlestarsc.github.io`), Plasma plugin (`com.github.battlestarsc.animatedspacebackground`), systemd units and all paths (`~/.config/animated-space-background/`, `$XDG_RUNTIME_DIR/animated-space-background/`, `/var/lib/animated-space-background/`). The two packages can be installed side by side, but both would draw a wallpaper, so switch over:

1. **Turn quasar-earth off first**, while it is still installed, so its `disable` can restore what its `enable` changed:

   ```bash
   quasar-earth disable
   sudo quasar-earth greeter disable      # only if you set up the login screen
   ```

2. **Remove it:** `sudo apt remove 'quasar-earth*'` (Debian / Ubuntu / Mint) or `sudo dnf remove 'quasar-earth*'` (EL).
3. **Install this package** ([install.md](install.md)) and run `animated-space-background enable` in your desktop session.
4. **Settings are not copied.** To keep yours: `cp ~/.config/quasar-earth/config.toml ~/.config/animated-space-background/config.toml`. Every key keeps its meaning. The default picture is now the blue ringed planet; `[scene] kind = "earth"` brings the Earth back.
5. **Hyprland:** `enable` writes `~/.config/hypr/animated-space-background.lua` (or `.conf` before 0.55) and `animated-space-background-hyprlock.conf`. Replace the old `pcall(require, "quasar-earth")` / `source = …quasar-earth….conf` lines in `hyprland.lua`, `hyprland.conf` and `hyprlock.conf` with the new names; `enable` prints them. Then `animated-space-background check --hyprlock`.
6. **GNOME:** log out and back in once, because GNOME Shell discovers new extensions only at login.

## Downgrading

Install the older package (`sudo dnf downgrade ./…rpm`, or `sudo apt install ./…deb` with the older file). Then:

- Run that version's `animated-space-background hyprlock-config --write`.
- Remove config keys it does not know. animated-space-background rejects unknown keys, so with such a key every command, the wallpaper included, stops with an error that names it. `animated-space-background check` shows the error.
