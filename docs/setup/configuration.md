# Configuration and command reference

The same reference is installed as man pages: `man animated-space-background-config` for the configuration file, with every key's default and allowed range, and `man animated-space-background` for the commands.

## Configuration file

`~/.config/animated-space-background/config.toml` (precisely `$XDG_CONFIG_HOME/animated-space-background/config.toml`). It is optional; every key has a default. A commented copy of every key is installed as `/usr/share/doc/animated-space-background/config.example.toml`. Start from it:

```bash
mkdir -p ~/.config/animated-space-background
cp /usr/share/doc/animated-space-background/config.example.toml ~/.config/animated-space-background/config.toml
```

- **Unknown keys and out-of-range values are rejected** with a message naming the key, so typos don't silently do nothing. Validate with `animated-space-background check`.
- **Applying changes.** A running wallpaper re-reads the file on `SIGHUP`:

  ```bash
  pkill -HUP -f '^([^ ]*/)?animated-space-background run'
  ```

  If the new file is invalid, the daemon keeps its previous settings and logs why.

### Top level

| Key | Default | Range | Effect |
|---|---|---|---|
| `mode` | `"classic"` | `classic`, `real` | `classic`: the original stylised scene. `real`: real sun and day/night, real Moon phase, city lights, real cloud cover. See [Real mode](real-mode.md). `--mode` overrides it per command. |
| `fps` | `2.0` | 0.2 – 10 | Updates per second on mains power. The scene moves slowly; 1–2 is smooth for ASCII. Unchanged updates cost almost nothing. |
| `battery_fps` | `1.0` | 0.05 – 10 | Updates per second on battery (detected from `/sys/class/power_supply`). |
| `font` | DejaVu Sans Mono Bold | path | Monospaced TTF/OTF used for the glyphs. |
| `font_scale` | `1.0` | 0.5 – 4 | Glyph size multiplier. 1.0 keeps the original ~426×127 grid at any resolution; larger means bigger glyphs and a coarser picture. |
| `max_buffer_pixels` | `33177600` (8K) | | Outputs with more pixels are rendered smaller and scaled up by the compositor (16K native needs ~530 MB per buffer). |
| `low_priority` | `true` | | Run at nice 10 so the wallpaper always yields CPU to real work. |
| `static_refresh` | `300` | 30 – 86400 | GNOME ≤ 46 / Plasma 5 fallback: seconds between re-rendered images. |

### `[lock]`

How often the hyprlock background changes (Hyprland; see [Hyprland §7](hyprland.md#7-lock-screen-hyprlock)).

| Key | Default | Range | Effect |
|---|---|---|---|
| `adaptive` | `true` | | Refresh at `fps` while on mains power (or a desktop) and the 1-minute load is below `load_factor` × CPU cores; otherwise every `slow_interval`. `false`: always `slow_interval`. |
| `fps` | `1.0` | 0.1 – 1 | Frames per second in the fast case. hyprlock reloads at most once per second. |
| `load_factor` | `0.25` | 0.01 – 8 | Load threshold as a fraction of the CPU count. |
| `slow_interval` | `10.0` | 1 – 3600 | Seconds between frames otherwise. |

Changing `adaptive` needs `animated-space-background hyprlock-config --write` (it sets `reload_time`); the other keys apply on the next reload.

### `[real]`

Only used with `mode = "real"`.

| Key | Default | Range | Effect |
|---|---|---|---|
| `night_lights` | `1.0` | 0 – 2 | City-light intensity on the night side; 0 turns it off. |
| `cloud_max_age` | `6.0` | 1 – 72 | Hours after which a downloaded cloud map is ignored (synthetic clouds are used instead). |

### `[scene]`

| Key | Default | Effect |
|---|---|---|
| `seed` | `20261111` | Random seed for clouds, stars and texture (the original artwork's seed). |
| `cloud_amount` | `0.8` | 0 = no clouds, 1 = most. |
| `longitude`, `latitude` | `-30`, `20` | View centre (°E, °N) at `epoch`; the orbit starts here. |
| `orbit_minutes` | `92` | Time for one orbit (ISS ≈ 92). Larger is slower. |
| `inclination` | `51.6` | Orbit inclination: how far north/south the view wanders. |
| `sun_swing` | `45` | How far the sun swings either way (°). Up to 45 never leaves the visible disk less than half lit. |
| `moon_period_factor` | `1.37` | Moon loop period relative to the orbit; not a whole number, so Earth/Moon arrangements don't repeat each orbit. |
| `cloud_drift` | `1.0` | Cloud drift, ° of longitude per hour. |
| `epoch` | `1794355200` | Unix time at which the view equals the original static artwork. |
| `star_density` | `1.0` | 0 = no stars. |
| `twinkle` | `1.0` | 0 = steady stars. |
| `milky_way` | `1.0` | 0 = no Milky Way band. |
| `reserve_controls` | `true` | Keep the column around 70 % width clear for lock-screen controls. |
| `sky_fov` | `50` | Field of view of the star field (°). |
| `earth_step` | `2.0` | Seconds between re-shading Earth and Moon. Stars update every tick. |
| `visitors` | `true` | Very rarely, a small piece of space history crosses the sky (Earth scene). `false`: never. |
| `kind` | `"planet"` | `"planet"`: the blue ringed planet. `"earth"`: the Earth scene inherited from quasar-earth. |
| `station` | `false` | Planet scene: the 1952 von Braun ring station; a ferry docks with it 1–3 times per UTC day. |
| `comets` | `true` | Planet scene: a comet crosses the sky every few hours, for 4–6 minutes. |
| `spin_minutes` | `80` | Planet scene: rotation period. |

### `[flares]`

Aurorae on the planet for solar flares, from the file `animated-space-background fetch-flares` writes (NASA DONKI, the last 7 days). No file: no aurorae. Each flare is drawn from when it becomes known (the later of its peak and its DONKI entry) for 3 h (C class), 8 h (M) or 16 h (X), then fades; X-class flares add pink and purple.

| Key | Default | Meaning |
|---|---|---|
| `enabled` | `true` | Draw aurorae. |
| `min_class` | `"C1.0"` | Weakest flare drawn. With `"C1.0"`, 55 days of real data (Oct–Dec 2026) gave an aurora about 16 % of the time; with `"M1.0"`, about 2 %. |
| `max_longitude` | `90` | Only flares whose source is within this many degrees of the Sun's central meridian (the Earth-facing disk). Flares without a location count. |

### `[hdr]`

| Key | Default | Effect |
|---|---|---|
| `mode` | `"auto"` | `auto`: HDR highlights when the compositor reports an HDR output and supports `wp_color_management_v1` with 10-bit buffers. `off`: always SDR. `force`: request HDR even on SDR outputs (testing). |
| `highlight_nits` | `400` | Peak brightness (cd/m²) of star twinkles, sun glint and the lit atmosphere rim; capped at the display's maximum. The palette itself stays at SDR white. |

### `[outputs."NAME"]`

Per-monitor overrides. `NAME` is the connector name shown by `animated-space-background outputs` (also by `hyprctl monitors` / KScreen).

On KDE Plasma, monitors of the same pixel size share one grid. The first of them by connector name decides `font_scale` and `reserve_controls`, and `enabled = false` makes that screen show the static artwork, unless another enabled monitor has the same size ([kde.md §8](kde.md#8-multiple-monitors-scaling-hdr)).

| Key | Effect |
|---|---|
| `enabled = false` | No wallpaper on this output. |
| `font_scale = 1.25` | Glyph size for this output only. |
| `reserve_controls = false` | The Moon may use the whole sky here. |

### Example

```toml
fps = 2.0
battery_fps = 0.5

[scene]
orbit_minutes = 120.0      # a little slower
milky_way = 0.6

[hdr]
highlight_nits = 300.0

[outputs."DP-2"]
reserve_controls = false   # second monitor: no lock-screen column needed
```

## Commands

| Command | What it does |
|---|---|
| `animated-space-background run` | The wallpaper. Picks its mode from the session: layer shell (Hyprland/wlroots), Plasma grid export, GNOME window (started by the extension), static fallback. `--role auto\|layer\|window\|export\|static\|static-plasma5` forces a mode. `--autostart` (used by the XDG autostart entry) only starts where the user opted in. |
| `animated-space-background enable` | Per-user activation for the current desktop. Run in a terminal, it asks which version to set up (classic or real); `--mode classic\|real` answers without asking, and without a terminal the configured version is kept. Hyprland: `--hypr-lua` / `--hypr-conf` force the config flavour. KDE Plasma (6 and 5) and GNOME: desktop, lock screen with idle chain, and login screen, with backups; on GNOME the login screen only with `--greeter`. `--desktop` / `--lock-screen` / `--greeter` pick parts, `--lock-after` / `--saver-after` / `--off-after MIN` set the chain (defaults 15 / 10 / 45; GNOME has no screensaver stage, so there the last two only delay suspend). See [kde.md §3](kde.md#3-turn-it-on), [gnome.md §3](gnome.md#3-turn-it-on). |
| `animated-space-background mode [classic\|real\|toggle]` | Without an argument: show the current version and, in real mode, the cloud status. With one: switch. It sets `mode` in config.toml (comments and other keys are kept) and reloads running wallpapers. Switching to real asks about the hourly cloud download (`--fetch` / `--no-fetch` answer without asking); switching to classic turns it off. |
| `animated-space-background fetch-clouds` | Real mode: download the current cloud cover (NOAA infrared mosaic, via `curl`) into `~/.cache/animated-space-background/clouds.png`. Run hourly by `animated-space-background-clouds.timer`. `--url URL` for another source or `file:///path`. |
| `animated-space-background fetch-flares` | Download the last 7 days of solar flares (NASA DONKI, via `curl`) into `~/.cache/animated-space-background/flares.tsv`; the planet draws them as aurorae. Run hourly by `animated-space-background-flares.timer` (opt-in: `systemctl --user enable --now animated-space-background-flares.timer`). `--url URL` for another source or `file:///path`. |
| `animated-space-background disable` | Undo `enable` and stop the wallpaper. KDE Plasma and GNOME: restore from the backup record, keeping settings changed since `enable`; `--desktop` / `--lock-screen` / `--greeter` restore single parts ([kde.md §6](kde.md#6-backups-and-restore), [gnome.md §8](gnome.md#8-turn-it-off--uninstall)). |
| `animated-space-background greeter enable\|disable` | Login screen (SDDM, Plasma Login Manager, GDM), as root; `enable` / `disable` run it through sudo. `--size WxH`, `--mode`. `kde-greeter`, the 0.2.6 name, still works. |
| `animated-space-background screensaver` | Full-screen animation on every output until input (for hypridle / swayidle). |
| `animated-space-background hyprlock-config` | Print the hyprlock `background` block: one block for every monitor, never tied to a display name. Its `reload_time` follows `[lock] adaptive`. `--write` saves it to `~/.config/hypr/animated-space-background-hyprlock.conf`; `--live` gives the transparent block for xray mode; `--mode` is passed on to its `reload_cmd`. |
| `animated-space-background frame --size WxH\|auto` | Render one PNG of the current frame and print its path (hyprlock `reload_cmd`). `auto` uses the largest connected monitor. Without `--out` and `--time` (the hyprlock case), it follows the `[lock]` policy: while a frame of that size is newer than the current interval, it prints that frame's path without rendering. A failed render prints the last good frame instead and appends the error to `$XDG_RUNTIME_DIR/animated-space-background/frame.log`. `--out PATH` and `--time UNIX` always render. |
| `animated-space-background outputs` | List monitors: connector, pixel size, scale. |
| `animated-space-background render` | Write PNG/TXT/ANSI/HTML/JSON of one frame into `./output`. `--static` reproduces the original Earth artwork exactly (the parity reference; it ignores the config). Also `--width N --height N` (default 3840×2160), `--time UNIX`, `--output-dir DIR`, `--force` (overwrite), `--font PATH`, `--font-size PX`. |
| `animated-space-background term` | The animation in a 24-bit colour terminal (`--once` prints one frame). |
| `animated-space-background check` | Validate config and font, show which mode `run` would use here, self-test render. In real mode (`--mode real`), it also reports the sun, Moon phase and cloud source. If `~/.config/hypr/hyprlock.conf` exists, it also runs the hyprlock checks and exits non-zero if one fails. `--hyprlock`: only the hyprlock checks (see [Hyprland §7](hyprland.md#7-lock-screen-hyprlock)). Output explained in [troubleshooting](troubleshooting.md#1-start-with-animated-space-background-check). |
| `animated-space-background bench --size WxH` | Measure the per-update cost on this machine. |

Every command also takes `--config PATH` (another config file) and `--mode classic|real` (overrides `mode` for this command). One-shot commands (`render`, `frame`, `term`) take `--clouds FILE` to use a specific `fetch-clouds` map in real mode. `animated-space-background --help` prints the full option list.

## Files

| Path | Contents |
|---|---|
| `~/.config/animated-space-background/config.toml` | your settings |
| `~/.config/animated-space-background/enabled` | opt-in marker written by `enable` |
| `~/.config/hypr/animated-space-background.lua`, `animated-space-background-hyprlock.conf` | Hyprland snippets written by `enable` / `hyprlock-config` |
| `~/.local/share/animated-space-background/` | first lock-screen frame (`lock.png`), static fallback images |
| `~/.local/share/animated-space-background/kde-backup/` | KDE: `*.before-enable` copies and the `manifest` that `disable` restores from |
| `~/.local/share/animated-space-background/gnome-backup/manifest` | GNOME: the dconf keys `enable` changed, with their old values |
| `~/.local/share/animated-space-background/lockscreen.png` | Plasma 5: the lock-screen still |
| `/var/lib/animated-space-background/`, `/etc/plasmalogin.conf.d/90-animated-space-background.conf` | Login screen: the still image, SDDM backup; Plasma Login Manager drop-in |
| `/usr/share/gdm/dconf/95-animated-space-background` (Debian, Ubuntu), `/etc/dconf/db/gdm.d/95-animated-space-background` (EL) | GDM keyfile written by `greeter enable` |
| `~/.cache/animated-space-background/clouds.png` | real mode: the latest cloud map from `fetch-clouds` |
| `~/.cache/animated-space-background/flares.tsv` | planet scene: the recent solar flares from `fetch-flares` |
| `$XDG_RUNTIME_DIR/animated-space-background/` | pid files, hyprlock frames, `frame.log`, `daemon.log` (the daemon started by `enable`), Plasma grids (in RAM, cleared at logout) |
