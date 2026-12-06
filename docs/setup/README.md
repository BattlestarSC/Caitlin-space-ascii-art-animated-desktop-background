# quasar-earth documentation

> **Fork status (0.1.0).** The default picture is the blue ringed planet; Linux Mint has its own guide ([cinnamon.md](cinnamon.md)). The GNOME, KDE and Hyprland guides come from upstream quasar-earth and still describe the Earth where they show pictures; the setup steps are the same. See the repository [README](../../README.md) and [AGENTS.md](../../AGENTS.md) §0.

Start with **Install**, then the guide for your desktop. Everything else is reference.

## Getting started

1. [Install](install.md): release packages for EL 9/10, Ubuntu 24.04/26.04 and Debian 13; building from source.
2. Run `quasar-earth enable` once per user, in a terminal inside your desktop session. It asks: classic or real.
3. Follow your desktop's guide:

   | Desktop | Guide |
   |---|---|
   | Hyprland (≥ 0.55 Lua config, or older hyprlang) | [hyprland.md](hyprland.md) |
   | **Linux Mint, Cinnamon** (X11 or Wayland) | [cinnamon.md](cinnamon.md) |
   | GNOME 47–50 (and GNOME 40–46) | [gnome.md](gnome.md) |
   | KDE Plasma 6 (and Plasma 5.27) | [kde.md](kde.md) |
   | sway, river, niri, labwc, Wayfire | [other-wlroots.md](other-wlroots.md) |

## Reference

| Page | Contents |
|---|---|
| [Real mode](real-mode.md) | real sun, Moon phase, night lights and cloud cover; turning the hourly cloud download on and off; data sources and privacy |
| [Configuration](configuration.md) | every `config.toml` key, every command and option, file locations |
| [Man pages](../man/) | `quasar-earth(1)`: commands and options, exit status, signals, files. `quasar-earth-config(5)`: every key with its default and range. `quasar-earth-setup(7)`: desktop setup overview. Installed with the main package: `man quasar-earth`. |
| [Upgrading](upgrading.md) | what to re-run after installing a new version, version by version |
| [Troubleshooting](troubleshooting.md) | `quasar-earth check`, where the logs are on each desktop, common problems, reporting a bug |
| [Testing](../TESTING.md) | what CI verifies, measuring resource use, the manual checklist for real hardware, security notes |
| [config.example.toml](../config.example.toml) | a commented configuration file with every default |

Installed packages put these pages in `/usr/share/doc/quasar-earth/setup/` and the example configuration in `/usr/share/doc/quasar-earth/config.example.toml`. The Hyprland examples are in `/usr/share/quasar-earth/hyprland/`.

## Where things live

| Path | Contents |
|---|---|
| `~/.config/quasar-earth/config.toml` | your settings (optional) |
| `~/.config/hypr/quasar-earth.lua`, `quasar-earth-hyprlock.conf` | Hyprland snippets written by `enable` |
| `~/.local/share/quasar-earth/` | first lock-screen frame, static fallback images |
| `~/.local/share/quasar-earth/kde-backup/` | KDE: copies of the files `enable` changed and the record `disable` restores from |
| `~/.local/share/quasar-earth/gnome-backup/` | GNOME: the record of the settings `enable` changed, which `disable` restores from |
| `/var/lib/quasar-earth/` | Login screen: the still image (and the SDDM backup) |
| `~/.cache/quasar-earth/clouds.png` | real mode: the latest downloaded cloud map |
| `$XDG_RUNTIME_DIR/quasar-earth/` | pid files, lock-screen frames, `frame.log`, Plasma grids (in RAM; cleared at logout) |

The full list is in [configuration.md](configuration.md#files).
