# animated-space-background

An animated ASCII-art wallpaper, lock-screen background and screensaver: a blue, Saturn-like ringed planet with moons, occasional comets and an optional 1952 von Braun ring station. Every frame is printable ASCII in the Quasar palette, drawn with the same text-conversion method as [`quasar-earth`](https://github.com/BattlestarSC/animated-ascii-earth-background), which it was forked from. Primary target: **Linux Mint, Cinnamon edition**.

![the planet scene with the station and an aurora](docs/images/planet-preview.png)

*A real frame (3840×2160, shown at half size): the planet with the optional station (lower right) and an aurora drawn for an X-class solar flare.*

## Install on Linux Mint

These steps assume Linux Mint with the Cinnamon desktop (the default edition) on a 64-bit PC. You need about five minutes, an internet connection and your login password. Nothing here changes your existing wallpaper settings, and section 6 undoes everything.

> **Status:** 0.1.0 is new. The package installs and runs on Linux Mint 22.3 in automated tests, but it has not yet been tried on a real Mint desktop. If something looks wrong, [section 7](#7-if-the-wallpaper-does-not-appear) helps narrow it down.

### 1. Find your Mint version

Open the menu (bottom-left), go to **System Settings → System Info**, and read the **Operating System** line. You need the number after "Linux Mint":

| Your Mint version | Download this file |
|---|---|
| **22, 22.1, 22.2 or 22.3** | `animated-space-background_0.1.0-1_ubuntu-24.04_amd64.deb` |
| **23** | `animated-space-background_0.1.0-1_ubuntu-26.04_amd64.deb` |

Mint is built on Ubuntu, which is why the files are named after Ubuntu releases. Mint 22.x is based on Ubuntu 24.04, and Mint 23 on Ubuntu 26.04.

### 2. Download the package

1. Open the [releases page](https://github.com/BattlestarSC/Caitlin-space-ascii-art-animated-desktop-background/releases) in your web browser. If the repository is private, you must be signed in to a GitHub account that has access, or the page shows "404".
2. Under the newest release (**v0.1.0**), open **Assets** and click the file from the table above. Your browser saves it in your **Downloads** folder.
3. Optional, to check the download is intact: also download `SHA256SUMS`, then run this in a terminal (step 3 explains how to open one):

   ```bash
   cd ~/Downloads
   sha256sum --ignore-missing -c SHA256SUMS
   ```

   It should print your file's name followed by `OK`.

### 3. Install it

**With the mouse:** open your **Downloads** folder and double-click the `.deb` file. Mint's package installer opens. Click its install button and type your password when asked.

**Or in a terminal:** open one with **Ctrl+Alt+T** (or Menu → Terminal), then type these lines, pressing Enter after each:

```bash
cd ~/Downloads
sudo apt install ./animated-space-background_0.1.0-1_ubuntu-24.04_amd64.deb
```

- On Mint 23, use the `ubuntu-26.04` file name instead.
- The `./` at the start matters: it tells `apt` to install this file rather than search the internet for a package with that name.
- `sudo` asks for your login password. Nothing appears on screen while you type it; that is normal. Press Enter when done.
- `apt` lists what it will install and may ask `Do you want to continue? [Y/n]`. Press Enter to accept.

Installing changes nothing yet: the wallpaper starts only after the next step.

### 4. Turn it on

In a terminal (**Ctrl+Alt+T**), as your normal user (not with `sudo`), run:

```bash
animated-space-background enable
```

It asks a few questions. In each one, the answer in capitals or marked "default" is what you get by just pressing Enter.

1. **Which sunlight?** Type `1` for **classic** (a slowly swinging sun, the default) or `2` for **real** (the sun's real direction right now). Either is fine; `1` is a good start.
2. **Show the 1952 von Braun ring station …? `[y/N]`** Type `y` for the ring station, a wheel-shaped space station that circles the planet, with a small ferry that docks with it one to three times a day. Press Enter for no. Your answer takes effect right away; see [step 5](#5-station).
3. **Show aurorae for real solar flares …? `[Y/n]`** Press Enter for yes. Once an hour the program downloads NASA's list of recent solar flares (a few kilobytes), and the planet then shows glowing aurorae for a while after each real flare. Type `n` if you would rather it never use the internet.
4. **Make Wayland Cinnamon your default session …?** This only appears if your desktop runs on X11, which is Mint's default.
   - **Mint 22.x:** type `n`. Cinnamon's Wayland mode is still experimental there, and the wallpaper works fully on X11.
   - **Mint 23:** either answer works. If you're unsure, `n` keeps everything as it is.
   - Choosing yes changes only which session the login screen starts. Your panels, applets, themes and shortcuts stay as they are, and `animated-space-background disable` switches back.

The wallpaper starts within a few seconds, and from then on at every login. It is drawn behind your desktop icons, which stay clickable. That is the design; it has not yet been confirmed on a real Mint desktop.

### 5. Station

`enable` asks about the station (question 2 in step 4) and switches it on or off at once. There is nothing else to run. To change your mind later, run `enable` again and give a different answer, or skip that question with an option:

```bash
animated-space-background enable --station        # turn the station on
animated-space-background enable --no-station     # turn it off
```

`enable` still asks its other questions; give the same answers as before. A running wallpaper follows the new choice within a moment.

`enable` saves the choice in `~/.config/animated-space-background/config.toml` as:

```toml
[scene]
station = true
```

You can also edit that file yourself, for example with Mint's text editor: `xed ~/.config/animated-space-background/config.toml`. After editing it by hand, tell the running wallpaper to re-read it:

```bash
pkill -HUP -f '^([^ ]*/)?animated-space-background run'
```

Logging out and back in also works. (This `pkill` command looks complicated because Linux shortens long program names; the shorter, usual form, `pkill animated-space-background`, finds nothing.)

**What to expect:** the station circles the planet below the rings every three hours, so part of the time it is hidden behind the planet. The ferry flies in from off screen, docks, waits and leaves, one to three times per day at random times. You may have to wait a while to see it.

### 6. Turn it off or uninstall

```bash
animated-space-background disable                  # stop it and undo what enable changed
sudo apt remove animated-space-background          # then, to uninstall the program
```

`disable` stops the wallpaper and its hourly flare download. If you let `enable` make Wayland your default session, it also switches the default back. Your normal Cinnamon background shows again.

**Updating to a newer version:** install the new `.deb` the same way (step 3), then log out and back in.

### 7. If the wallpaper does not appear

Run:

```bash
animated-space-background check
```

- The line **`run plan for this session:`** should say `X11` (on Mint's default X11 desktop) or `Layer` (on Wayland).
- If something is wrong, `check` says what, for example a typo in `config.toml` or a missing font.

More help is in the [Mint guide](docs/setup/cinnamon.md) and in [troubleshooting](docs/setup/troubleshooting.md). Not done yet: the **lock screen** still shows your normal background, not the animation.

### Other distributions

Ubuntu, Debian, Fedora-like EL 9/10, GNOME, KDE Plasma and Hyprland: see [docs/setup/install.md](docs/setup/install.md) and the [setup guides](docs/setup/README.md).

## Status

| Part | State |
|---|---|
| Code | Version 0.1.0, forked from `quasar-earth` 0.2.7 without Gentoo and renamed: binary, packages, paths and desktop IDs are all `animated-space-background`, so it installs next to upstream ([coming from quasar-earth](docs/setup/upgrading.md#coming-from-quasar-earth-upstream)). |
| Scene | **The blue ringed planet** (concept B plus the station) is the default: spinning planet with procedurally drifting gas bands and storms, rings, three moons, comets, the Earth version's camera motion and sun, and with `[scene] station = true` the von Braun wheel with a ferry that docks 1–3 times a day. The Earth scene stays available as `[scene] kind = "earth"`. |
| Solar flares | `animated-space-background fetch-flares` reads NASA DONKI; the planet shows an aurora for each recent Earth-facing flare (C class and up by default). Opt-in hourly timer: `systemctl --user enable --now animated-space-background-flares.timer`. |
| Linux Mint / Cinnamon | Built, **not yet run on Mint**: an X11 version (desktop windows behind the icons) and the layer-shell daemon on Wayland; `animated-space-background enable` asks about the station, the flare download and, on X11, whether to make Wayland Cinnamon the default session without touching your settings. Guide: [docs/setup/cinnamon.md](docs/setup/cinnamon.md). The lock screen still shows the normal background. |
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

To render a frame: `./target/release/animated-space-background render --output-dir output` (add `--config` with `[scene] station = true` for the station). To make the concept renders you need Python 3 and Pillow (13.0.0 with raqm for exact glyph placement):

```bash
python3 -I concept/concept.py --out output/concept
```

## Licence

[CC0 1.0](LICENSE): the code, documentation and derived data are dedicated to the public domain.

Third-party material keeps its own terms, listed in [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES):

- the Rust crates compiled into the binary (MIT, Apache-2.0, Zlib, Unicode-3.0);
- FreeType, bundled into the EL 9 build (FTL);
- the bundled Natural Earth data (public domain) and NASA imagery (NASA media guidelines).
