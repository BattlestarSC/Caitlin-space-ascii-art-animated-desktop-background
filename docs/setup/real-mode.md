# Real mode

`mode = "real"` keeps the same ASCII look and palette, but drives the scene from the real world:

| Element | Classic (default) | Real |
|---|---|---|
| Sun, day/night | stylised: the terminator swings gently and the disk never goes fully dark | the real subsolar point for the current UTC time |
| Moon phase | follows the stylised sun | the real phase (waxing lit on the right, as seen from the northern hemisphere) |
| Night side | faint purple | real city lights in Quasar yellow/orange, plus faint real moonlight that scales with the Moon's phase |
| Clouds | procedural bands | real cloud cover from NOAA's hourly satellite mosaic, once `fetch-clouds` has run; synthetic clouds beyond about ±72° latitude, in data gaps, and when no recent map exists |
| Camera | stylised ISS-like orbit (92 min, 51.6°) | the same orbit |

The camera keeps the ISS-like orbit, so it passes over the night side about half of every 92 minutes, as the ISS does. The Moon stays on its artistic path around the Earth; only its lighting is real.

Real sun, Moon phase and night lights are computed offline. Only real cloud cover needs data from the internet.

## Turn it on

`animated-space-background enable` asks which version to set up when you run it in a terminal. Afterwards, switch at any time:

```bash
animated-space-background mode            # show the current version and the cloud status
animated-space-background mode real       # switch to real
animated-space-background mode classic    # switch back
animated-space-background mode toggle     # the other one
```

Switching takes effect immediately on every desktop (GNOME, Plasma, Hyprland, hyprlock, the screensaver), with no logout. It sets `mode` in `~/.config/animated-space-background/config.toml`, keeping your comments and other keys, and makes running wallpapers reload.

- Switching to real asks whether to turn on the hourly cloud download; `--fetch` / `--no-fetch` answer without asking.
- Switching to classic turns the download off.
- Without a terminal (scripts), nothing is asked: `enable` keeps the configured version, and `mode real` leaves the download as it is.

To try real mode for one command only:

```bash
animated-space-background term --mode real          # in a 24-bit colour terminal
animated-space-background render --mode real        # PNG/TXT/ANSI/HTML/JSON in ./output
animated-space-background run --mode real           # the wallpaper, this run only
```

## Real cloud cover

The wallpaper never uses the network. A separate, opt-in command downloads the cloud map:

```bash
animated-space-background fetch-clouds
```

It asks `curl` for NOAA's Global Mosaic of Geostationary Satellite Imagery (longwave infrared, hourly, about 0.6 MB), converts it to a cloud map and writes `~/.cache/animated-space-background/clouds.png` (about 130 KB). The wallpaper processes check that file every 30 seconds and switch to it when it changes. A map older than `cloud_max_age` (default 6 hours) is ignored, and synthetic clouds are used until a fresh one arrives.

`animated-space-background mode real --fetch`, or answering yes to its question, downloads one map right away and turns on the hourly download:

| Init system | What it does |
|---|---|
| systemd (EL, Ubuntu, Debian) | enables the packaged user timer `animated-space-background-clouds.timer`: 2 minutes after login, then hourly with up to 15 minutes of random delay |
| OpenRC / no user systemd | prints a crontab line with the path of your installed `animated-space-background`, to add with `crontab -e` |

`animated-space-background mode classic` turns the timer off again. Nothing is enabled by installing the package. `curl` must be installed. It's a recommended dependency of the RPM and deb packages.

### How infrared becomes clouds

Infrared shows cold cloud tops as bright. But cold ground (Siberia, Greenland, Antarctica in winter) is bright too, so each latitude row is compared with its own clear-sky level: the 20th-percentile brightness of that row. Only pixels clearly colder than that count as cloud.

Consequences:

- Thick and high cloud shows well.
- Thin, low, warm cloud (stratocumulus, fog) is weak in this channel, so real mode shows somewhat less cloud than a visible-light photo would.
- The mosaic covers about 72°S to 72°N. The poles always use synthetic clouds, blended in smoothly.

### Data sources and privacy

| Data | Source | Terms |
|---|---|---|
| Cloud cover (downloaded hourly, not bundled) | NOAA/NESDIS Global Mosaic of Geostationary Satellite Imagery (GMGSI), served by NOAA nowCOAST (`nowcoast.noaa.gov`) | US government data; nowCOAST lists no access constraints or fees. Credit: NOAA. |
| Night lights (bundled, `data/night_lights.png`) | NASA Black Marble (Suomi NPP VIIRS) via NASA GIBS, derived by `tools/derive_data.py --night-lights` | NASA data, no restrictions on use. Credit: NASA Earth Observatory / Black Marble; imagery from NASA's Global Imagery Browse Services (GIBS), part of NASA's Earth Science Data and Information System (ESDIS). |

`fetch-clouds` requests one global image. It sends no location, account or identifier, but NOAA's server sees your IP address and the time, as with any download.

## Check it

```bash
animated-space-background check --mode real
```

```
mode: real
  sun overhead at -21.7°, -61.8°; Moon 57 % lit, waning
  real clouds from /home/<user>/.cache/animated-space-background/clouds.png (0.4 h old)
  night lights: on
```

If the third line says `synthetic clouds: …`, it gives the reason: no map yet, or the map is too old. Run `animated-space-background fetch-clouds` and look at its message, or `systemctl --user status animated-space-background-clouds.timer`. The running daemon logs the same line whenever the cloud source changes.

## SELinux

The wallpaper processes behave exactly as in classic mode: no network, and they only read files under `~/.cache` and `~/.local/share`. `fetch-clouds` runs `curl` in your own SELinux domain to make an outgoing HTTPS connection. Confined user domains (`user_t`, `staff_t`) are normally allowed outgoing HTTPS. If your policy denies it, `fetch-clouds` reports curl's error and real mode keeps synthetic clouds.
