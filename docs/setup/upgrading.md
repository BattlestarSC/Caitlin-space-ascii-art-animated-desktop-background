# Upgrading

Install the new packages the same way you installed the old ones ([install.md](install.md)):

```bash
sudo dnf upgrade ./quasar-earth*.rpm          # EL
sudo apt install ./quasar-earth*.deb          # Debian / Ubuntu
```

A package upgrade never touches your settings (`~/.config/quasar-earth/`) or the snippet files that `enable` wrote. A running wallpaper, however, keeps running the **old** binary until it is restarted, so do the steps below.

## After every upgrade

1. **Restart the wallpaper** so it runs the new binary:

   | Desktop | How |
   |---|---|
   | Hyprland, other wlroots | `pkill -x quasar-earth; quasar-earth run >/dev/null 2>&1 & disown`, or the Super+Shift+W binding from [hyprland.md §9](hyprland.md#9-keybindings), or log out and in |
   | GNOME 47–50 | `pkill -x quasar-earth`: the extension starts the new binary within a few seconds. If the **extension** itself changed (the release notes say so), log out and back in, because GNOME Shell loads extension code only at login. |
   | KDE Plasma 6 | `pkill -x quasar-earth; quasar-earth run >/dev/null 2>&1 & disown`. If the **plugin** changed, also `systemctl --user restart plasma-plasmashell`, or log out and in. The lock screen loads the new plugin at the next lock. |
   | GNOME ≤ 46, Plasma 5 (refreshed still) | log out and in, or run the Hyprland command above |

   hyprlock needs no restart. It runs `quasar-earth frame` afresh for every new frame, so the next lock already uses the new binary.

2. **Check the setup:**

   ```bash
   quasar-earth --version
   quasar-earth check
   ```

   On Hyprland, `check` also runs the hyprlock checks. It says when the generated lock file is from an older version and needs regenerating, which is the most common upgrade step.

## Version-specific steps

Apply every section between your old version and the new one.

### From upstream quasar-earth 0.2.7 → this fork's 0.1.0

This fork restarts its version numbers at 0.1.0 but still uses the package name `quasar-earth` (the rename is pending).

- **apt and dnf see 0.1.0 as a downgrade** from upstream's 0.2.7. Install the file explicitly: `sudo apt install --allow-downgrades ./quasar-earth_0.1.0-*.deb` (EL: `sudo dnf downgrade ./quasar-earth*.rpm`).
- **Debian/Ubuntu/Mint: one package now.** It replaces `quasar-earth-gnome`, `-plasma` and `-hyprland`, which apt removes.
- **The default picture is now the blue ringed planet.** To keep the Earth: `[scene] kind = "earth"` in `~/.config/quasar-earth/config.toml`. Your other settings keep working.
- **Linux Mint / Cinnamon:** run `quasar-earth enable` once; see [cinnamon.md](cinnamon.md).

### 0.2.6 → 0.2.7: GNOME and Plasma 5 setup helpers

- **GNOME 47–50:** the extension's metadata changed (it may now run on the GDM login screen). Log out and back in once so GNOME Shell loads it.
- **GNOME and Plasma 5:** `quasar-earth enable` now also sets up the idle chain, with a backup record, like on Plasma 6 ([gnome.md §3](gnome.md#3-turn-it-on), [kde.md §11](kde.md#11-plasma-5-kubuntu-2404-and-older)). Nothing changes until you run it. If you never run it, `disable` behaves as in 0.2.6 (extension off, still stopped).
- **GNOME 46 and older:** 0.2.7 no longer sets `org.gnome.desktop.screensaver picture-uri`. GNOME has not used that key since 3.36; the lock screen shows the blurred desktop background. If you want the old value gone, run `gsettings reset org.gnome.desktop.screensaver picture-uri`.
- **The root command is now `quasar-earth greeter`.** `kde-greeter` still works, so scripts keep working.
- **Debian/Ubuntu/EL packages** now recommend `dconf` and the glib tools (`dconf-cli`, `libglib2.0-bin` / `dconf`, `glib2`, `dbus-tools`). Default GNOME and KDE installs already have them.

### 0.2.5 → 0.2.6: KDE setup helpers

An upgrade changes no settings. **KDE Plasma:** the wallpaper plugin changed, so after restarting the daemon also run `systemctl --user restart plasma-plasmashell` (or log out and in), as in the table above.

0.2.6 also fixes a frozen Plasma wallpaper after restarting the daemon within a session. With 0.2.5, `pkill -x quasar-earth; quasar-earth run` could leave the desktop and lock screen on an old frame until the next login. If that happens while you upgrade, log out and in once.

On KDE Plasma 6, `enable` now also sets the idle chain and the login screen, and records everything it changes ([kde.md §3](kde.md#3-turn-it-on)). If you ran `enable` with 0.2.5 or older, there is no record, so `disable` refuses and prints manual steps. To get the new setup with a record, run once:

```bash
quasar-earth enable
```

It treats a desktop already showing Quasar Earth as previously using the Image plugin, which is what `disable` then restores.

### 0.2.1 → 0.2.5

Nothing to do. 0.2.2, 0.2.3 and 0.2.4 were never released as packages, so 0.2.5 is the first release after 0.2.1. It brings the man pages described in the next section, and one new optional setting, `[scene] visitors` ([configuration.md](configuration.md#scene)).

### 0.2.1 → 0.2.2: man pages

Nothing to do. The main package now installs `quasar-earth(1)`, `quasar-earth-config(5)` and `quasar-earth-setup(7)`: run `man quasar-earth`.

### 0.2.0 → 0.2.1: adaptive lock-screen refresh

hyprlock can now show a new frame every second while the machine is on mains power and lightly loaded, and every 10 seconds otherwise (`[lock]` in [configuration.md](configuration.md#lock)). The generated lock file needs `reload_time = 1` for this:

```bash
quasar-earth hyprlock-config --write      # add --live if you use live mode
quasar-earth check --hyprlock
```

Until you do this, the lock keeps changing every 10 seconds, as before, and `check --hyprlock` warns that `reload_time` does not match `[lock]`.

### 0.1.x → 0.2.0: real mode

- Nothing is required: classic stays the default and looks exactly as before.
- To try real mode, run `quasar-earth mode real` ([real-mode.md](real-mode.md)).
- **Debian / Ubuntu only.** The 0.1.x debs enabled the packaged user unit `quasar-earth.service` for every user. 0.2.0 no longer does, but an upgrade does not undo the earlier enablement. Check:

  ```bash
  ls /etc/systemd/user/*/quasar-earth.service 2>/dev/null
  ```

  If that lists a file and you did not enable the unit on purpose, remove the global enablement:

  ```bash
  sudo systemctl --global disable quasar-earth.service
  ```

  Leaving it is mostly harmless, since only one wallpaper runs per Wayland display. It just starts the wallpaper twice where autostart already does.

### 0.1.0 → 0.1.1 or later: hyprlock on every monitor

0.1.0 wrote one hyprlock `background` block per monitor **name**. After docking, undocking or changing docks, a monitor with no block of its own showed a black lock screen. Since 0.1.1, a single block covers every monitor, whatever is attached. Regenerate once:

```bash
quasar-earth hyprlock-config --write
quasar-earth check --hyprlock
```

`check --hyprlock` fails on the old format if a connected monitor has no block, and warns otherwise.

## Downgrading

Install the older package (`sudo dnf downgrade ./…rpm`, or `sudo apt install ./…deb` with the older file). Then:

- Run that version's `quasar-earth hyprlock-config --write`.
- Remove config keys it does not know, such as `[lock]` (added in 0.2.1) or `mode` and `[real]` (added in 0.2.0). quasar-earth rejects unknown keys, so with such a key every command, the wallpaper included, stops with an error that names it. `quasar-earth check` shows the error.
