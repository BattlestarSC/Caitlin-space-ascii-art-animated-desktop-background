# Caitlin space: animated ASCII desktop background

An animated ASCII-art wallpaper, lock-screen background and screensaver: a blue, Saturn-like ringed planet with moons, occasional comets and an optional 1952 von Braun ring station. Every frame is printable ASCII in the Quasar palette, drawn with the same text-conversion method as [`quasar-earth`](https://github.com/BattlestarSC/animated-ascii-earth-background). Primary target: **Linux Mint, Cinnamon edition**.

![scene concepts](docs/concept/contact-sheet.png)

## Status: fork set up, scene in concept stage

| Part | State |
|---|---|
| Code | `quasar-earth` 0.2.7, forked without Gentoo. It still builds as `quasar-earth` and **still renders the Earth scene**. |
| New scene | Concept renders only: [docs/concept/](docs/concept/README.md). Not implemented. |
| Linux Mint / Cinnamon | Researched, not built: [docs/design/mint-cinnamon.md](docs/design/mint-cinnamon.md). The inherited code does not animate on Cinnamon's default X11 session. |
| GNOME 47–50, KDE Plasma 6, Hyprland | Inherited and unchanged ([docs/setup/](docs/setup/README.md)). Whether they stay is not decided. |

Project rules, invariants and open decisions are in [AGENTS.md](AGENTS.md).

## Build and test (inherited code)

```bash
cargo fmt --check
cargo clippy --release --all-targets --locked -- -D warnings
cargo test --release --locked
cargo build --release --locked
```

Requirements: Rust ≥ 1.80, FreeType ≥ 2.13, pkgconf, DejaVu Sans Mono. Details are in [docs/setup/install.md](docs/setup/install.md).

To make the concept renders you need Python 3 and Pillow (13.0.0 with raqm for exact glyph placement):

```bash
python3 -I concept/concept.py --out output/concept
```

## Licence

Not settled yet:

- `LICENSE` is CC0 1.0. It was created with the repository.
- The inherited code is MIT: see `LICENSE-quasar-earth`, which is kept because MIT requires its notice.
- Bundled third-party data keeps its own terms (listed in `LICENSE-quasar-earth`).
