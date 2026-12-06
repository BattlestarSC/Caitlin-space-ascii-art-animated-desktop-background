# Caitlin space: animated ASCII desktop background

An animated ASCII-art wallpaper, lock-screen background and screensaver: a blue, Saturn-like ringed planet with moons, occasional comets and an optional 1952 von Braun ring station. Every frame is printable ASCII in the Quasar palette, drawn with the same text-conversion method as [`quasar-earth`](https://github.com/BattlestarSC/animated-ascii-earth-background). Primary target: **Linux Mint, Cinnamon edition**.

![the planet scene with the station and an aurora](docs/images/planet-preview.png)

*A real frame (3840×2160, shown at half size): the planet with the optional station (lower right) and an aurora drawn for an X-class solar flare.*

## Status

| Part | State |
|---|---|
| Code | Version 0.1.0, forked from `quasar-earth` 0.2.7 without Gentoo. It still builds and installs as `quasar-earth` (the rename is pending). |
| Scene | **The blue ringed planet** (concept B plus the station) is the default: spinning planet with procedurally drifting gas bands and storms, rings, three moons, comets, the Earth version's camera motion and sun, and with `[scene] station = true` the von Braun wheel with a ferry that docks 1–3 times a day. The Earth scene stays available as `[scene] kind = "earth"`. |
| Solar flares | `quasar-earth fetch-flares` reads NASA DONKI; the planet shows an aurora for each recent Earth-facing flare (C class and up by default). Opt-in hourly timer: `systemctl --user enable --now quasar-earth-flares.timer`. |
| Linux Mint / Cinnamon | Built, **not yet run on Mint**: an X11 version (desktop windows behind the icons) and the layer-shell daemon on Wayland; `quasar-earth enable` asks about the station, the flare download and, on X11, whether to make Wayland Cinnamon the default session without touching your settings. Guide: [docs/setup/cinnamon.md](docs/setup/cinnamon.md). The lock screen still shows the normal background. |
| GNOME 47–50, KDE Plasma 6, Hyprland | Inherited and unchanged ([docs/setup/](docs/setup/README.md)). Whether they stay is not decided. |

Project rules, invariants and open decisions are in [AGENTS.md](AGENTS.md).

Earlier concept renders are in [docs/concept/](docs/concept/README.md).

## Build and test

```bash
cargo fmt --check
cargo clippy --release --all-targets --locked -- -D warnings
cargo test --release --locked
cargo build --release --locked
```

Requirements: Rust ≥ 1.80, FreeType ≥ 2.13, pkgconf, DejaVu Sans Mono. Details are in [docs/setup/install.md](docs/setup/install.md).

To render a frame: `./target/release/quasar-earth render --output-dir output` (add `--config` with `[scene] station = true` for the station). To make the concept renders you need Python 3 and Pillow (13.0.0 with raqm for exact glyph placement):

```bash
python3 -I concept/concept.py --out output/concept
```

## Licence

Not settled yet:

- `LICENSE` is CC0 1.0. It was created with the repository.
- The inherited code is MIT: see `LICENSE-quasar-earth`, which is kept because MIT requires its notice.
- Bundled third-party data keeps its own terms (listed in `LICENSE-quasar-earth`).
